use crate::{
    audio::{self, Options},
    core::{
        error::{AppError, Result},
        state::AppState,
    },
    history::Recording,
    qwen::{fail, Config},
    subtitles::{Segment, Transcript},
};
use serde::Serialize;
use std::{collections::BTreeMap, sync::Mutex, time::Instant};
use tauri::{AppHandle, Manager};
use tokio::sync::{mpsc, watch};

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub phase: String,
    pub level: f32,
    pub seconds: u64,
    pub error: String,
    pub segments: Vec<Segment>,
    pub frozen: bool,
    pub connected: bool,
    pub microphone: bool,
    pub muted: bool,
    pub usage: Option<crate::session::Usage>,
    pub connections: u64,
    pub status: String,
}
#[derive(Default)]
struct Session {
    control: Option<watch::Sender<String>>,
    mute: Option<watch::Sender<u64>>,
    display: View,
    text: Transcript,
    exit: bool,
}
#[derive(Default)]
pub struct Live(Mutex<Session>);
pub fn suspend(app: &AppHandle) {
    publish(app, |s| {
        if let Some(control) = &s.control {
            control.send_replace("pause".into());
            s.display.phase = "stopping".into();
            s.display.status = "Windows 已休眠或唤醒，请手动继续翻译".into();
        }
    });
}
fn publish(app: &AppHandle, change: impl FnOnce(&mut Session)) {
    let live = app.state::<Live>();
    let mut s = live.0.lock().unwrap();
    let was_connected = s.display.connected;
    change(&mut s);
    let connected = s.display.connected;
    let state = app.state::<AppState>();
    state.snapshot.lock().unwrap().live = s.display.clone();
    drop(s);
    if connected != was_connected {
        if let Some(tray) = app.tray_by_id("main-tray") {
            let _ = tray.set_tooltip(Some(if connected {
                "LinguaDesk · 实时翻译已连接"
            } else {
                "LinguaDesk · 未连接"
            }));
        }
    }
    crate::broadcast(app);
}
fn apply_event(
    app: &AppHandle,
    v: &serde_json::Value,
    recording: &mut Option<Recording>,
    generation: u64,
) {
    let archived = if let Some(recording) = recording {
        let state = app.state::<AppState>();
        state
            .db
            .lock()
            .map_err(|_| AppError::State)
            .and_then(|mut db| recording.observe(&mut db, v))
    } else {
        Ok(())
    };
    if archived.is_err() {
        *recording = None;
    }
    publish(app, |s| {
        let mut display_event = v.clone();
        for pointer in ["/event_id", "/item_id", "/item/id", "/previous_item_id"] {
            if let Some(id) = display_event.pointer_mut(pointer) {
                if let Some(text) = id.as_str() {
                    *id = serde_json::json!(format!("{generation}:{text}"));
                }
            }
        }
        if s.text.apply(&display_event).is_some() && !s.display.frozen {
            s.display.segments = s.text.rows();
        }
        if archived.is_err() {
            s.display.error = "字幕历史保存失败，本次连接已停止保存".into();
        }
    });
}
struct CloudSession {
    config: Config,
    phrases: BTreeMap<String, String>,
    recording_epoch: Option<u64>,
}
#[tauri::command]
pub async fn playback_devices(source: Option<audio::Source>) -> Result<Vec<audio::Endpoint>> {
    tauri::async_runtime::spawn_blocking(move || audio::endpoints(source.unwrap_or_default()))
        .await
        .map_err(|_| AppError::State)?
}
#[tauri::command]
pub fn mute_microphone(app: AppHandle, muted: bool) -> Result<()> {
    publish(&app, |s| {
        if let Some(control) = s.mute.as_ref().filter(|_| s.display.microphone) {
            if s.display.muted != muted {
                control.send_modify(|epoch| *epoch += 1);
                s.display.muted = muted;
                s.display.level = 0.;
            }
        }
    });
    Ok(())
}
#[tauri::command]
pub fn audio_options(state: tauri::State<AppState>) -> Result<Options> {
    Ok(state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .get("audio_options")?
        .unwrap_or_default())
}
#[tauri::command]
pub fn consent_status(state: tauri::State<AppState>, source: audio::Source) -> Result<bool> {
    let db = state.db.lock().map_err(|_| AppError::State)?;
    let config = db.get::<Config>("qwen_config")?.unwrap_or_default();
    db.get::<bool>(&format!("consent_v4_{}_{}", source.label(), config.host))
        .map(|value| value.unwrap_or(false))
}
#[tauri::command]
pub fn save_audio(state: tauri::State<AppState>, options: Options) -> Result<()> {
    options.validate()?;
    state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .set("audio_options", &options)
}
#[tauri::command]
pub fn display_action(app: AppHandle, action: String) -> Result<()> {
    if !["clear", "freeze"].contains(&action.as_str()) {
        return Err(fail("字幕操作无效"));
    }
    publish(&app, |s| {
        if action == "clear" {
            s.text = Transcript::default();
            s.display.segments.clear();
        } else {
            s.display.frozen = !s.display.frozen;
            if !s.display.frozen {
                s.display.segments = s.text.rows();
            }
        }
    });
    Ok(())
}
#[tauri::command]
pub fn live_action(app: AppHandle, action: String, consent: bool) -> Result<()> {
    act(&app, &action, consent)
}
pub fn act(app: &AppHandle, action: &str, consent: bool) -> Result<()> {
    let live = app.state::<Live>();
    let mut s = live.0.lock().map_err(|_| AppError::State)?;
    let action = match action {
        "toggle" if s.control.is_some() || s.display.phase == "paused" => "stop",
        "toggle" => "start",
        "pause_resume" if s.display.phase == "paused" => "start",
        "pause_resume" | "pause"
            if s.control.is_none()
                || matches!(s.display.phase.as_str(), "monitor" | "stopping") =>
        {
            return Ok(())
        }
        "pause_resume" => "pause",
        other => other,
    };
    if matches!(action, "stop" | "pause" | "exit") {
        if action == "exit" {
            s.exit = true;
        }
        if let Some(tx) = &s.control {
            tx.send_replace(action.to_owned());
            s.display.phase = "stopping".into();
            drop(s);
            publish(app, |_| {});
            return Ok(());
        }
        if action == "exit" {
            drop(s);
            app.exit(0);
            return Ok(());
        }
        s.display.phase = "idle".into();
        drop(s);
        publish(app, |_| {});
        return Ok(());
    }
    if !["start", "monitor"].contains(&action) || s.control.is_some() {
        return Err(fail("已有会话正在运行或收尾"));
    }
    let local = action == "monitor";
    let state = app.state::<AppState>();
    let db = state.db.lock().map_err(|_| AppError::State)?;
    let options = db.get::<Options>("audio_options")?.unwrap_or_default();
    options.validate()?;
    let cloud = if local {
        None
    } else {
        let config = db.get::<Config>("qwen_config")?.unwrap_or_default();
        config.validate()?;
        crate::security::read_key()?;
        let consent_key = format!("consent_v4_{}_{}", options.source.label(), config.host);
        if !db.get::<bool>(&consent_key)?.unwrap_or(false) {
            if !consent {
                return Err(fail("请在实时字幕页确认音频发送说明后开始"));
            }
            db.set(&consent_key, &true)?;
        }
        Some(CloudSession {
            phrases: db.phrases(&config.target_language)?,
            recording_epoch: db.recording_epoch()?,
            config,
        })
    };
    drop(db);
    if s.display.phase != "paused" && !local {
        s.text = Transcript::default();
        s.display = View::default();
    }
    let (tx, rx) = watch::channel(String::new());
    let (mute, muted) = watch::channel(u64::from(
        s.display.phase == "paused"
            && s.display.muted
            && options.source == audio::Source::Microphone,
    ));
    s.control = Some(tx);
    s.mute = Some(mute);
    s.display.microphone = options.source == audio::Source::Microphone;
    s.display.muted &= s.display.microphone;
    s.display.phase = if local { "monitor" } else { "connecting" }.into();
    s.display.error.clear();
    s.display.status.clear();
    s.display.usage = None;
    drop(s);
    publish(app, |_| {});
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = stream(&app, cloud, options, rx.clone(), muted).await;
        let mut quit = false;
        publish(&app, |s| {
            s.display.phase = if rx.borrow().as_str() == "pause" {
                "paused"
            } else {
                "idle"
            }
            .into();
            s.display.level = 0.;
            s.display.connected = false;
            if let Err(e) = result {
                s.display.error = e.to_string();
            }
            s.control = None;
            s.mute = None;
            if s.display.phase != "paused" {
                s.display.muted = false;
            }
            quit = s.exit;
        });
        if quit {
            app.exit(0);
        }
    });
    Ok(())
}
async fn stream(
    app: &AppHandle,
    cloud: Option<CloudSession>,
    options: Options,
    mut stop: watch::Receiver<String>,
    mute: watch::Receiver<u64>,
) -> Result<()> {
    let (tx, mut rx) = mpsc::channel(10);
    let source = options.source;
    let capture = tokio::spawn(audio::supervise(options, stop.clone(), mute.clone(), tx));
    let offset = app.state::<Live>().0.lock().unwrap().display.seconds;
    let started = Instant::now();
    let result = if let Some(cloud) = cloud {
        let mut records = BTreeMap::<u64, Option<Recording>>::new();
        let base_generation = app.state::<Live>().0.lock().unwrap().display.connections;
        let result = crate::session::run(
            cloud.config.clone(),
            cloud.phrases,
            rx,
            stop,
            mute,
            |event| {
                use crate::session::Event;
                match event {
                    Event::Connected(generation) => {
                        // At most the current and retiring connection can still supply events.
                        while records.len() >= 2 {
                            if let Some((_, Some(record))) = records.pop_first() {
                                if let Ok(db) = app.state::<AppState>().db.lock() {
                                    let _ = record.finish(&db);
                                }
                            }
                        }
                        records.insert(
                            generation,
                            cloud
                                .recording_epoch
                                .map(|epoch| Recording::new(epoch, source, cloud.config.clone())),
                        );
                        publish(app, |s| {
                            s.display.connected = true;
                            s.display.connections = base_generation + generation;
                            s.display.phase = "waiting".into();
                            if generation > 1 {
                                s.display.status = "已切换至新会话".into();
                            }
                        });
                    }
                    Event::Server(generation, value) => {
                        if let Some(record) = records.get_mut(&generation) {
                            apply_event(app, &value, record, base_generation + generation);
                        }
                    }
                    Event::Closed(generation) => {
                        if let Some(Some(record)) = records.remove(&generation) {
                            let result = app
                                .state::<AppState>()
                                .db
                                .lock()
                                .map_err(|_| AppError::State)
                                .and_then(|db| record.finish(&db));
                            if result.is_err() {
                                publish(app, |s| s.display.error = "会话历史收尾失败".into());
                            }
                        }
                    }
                    Event::Status(phase, message) => publish(app, |s| {
                        s.display.phase = phase.into();
                        s.display.status = message.into();
                        s.display.connected = false;
                    }),
                    Event::Usage(usage) => publish(app, |s| s.display.usage = Some(usage)),
                    Event::Level(level, active) => publish(app, |s| {
                        s.display.level = level;
                        s.display.seconds = offset + started.elapsed().as_secs();
                        if s.display.connected {
                            s.display.phase = if active { "streaming" } else { "waiting" }.into();
                        }
                    }),
                }
            },
        )
        .await;
        for (_, record) in records {
            if let Some(record) = record {
                if let Ok(db) = app.state::<AppState>().db.lock() {
                    let _ = record.finish(&db);
                }
            }
        }
        result
    } else {
        let result = loop {
            tokio::select! {
                biased;
                _ = stop.changed() => break Ok(()),
                chunk = rx.recv() => match chunk {
                    Some(Ok(chunk)) => publish(app, |s| {
                        s.display.level = if s.display.muted { 0. } else { chunk.level };
                        s.display.seconds = offset + started.elapsed().as_secs();
                    }),
                    Some(Err(error)) => break Err(error),
                    None => break Ok(()),
                },
            }
        };
        drop(rx);
        result
    };
    capture.await.map_err(|_| AppError::State)?;
    result
}
