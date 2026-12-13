use crate::{
    audio::{self, Options},
    core::{
        error::{AppError, Result},
        state::AppState,
    },
    database::Database,
    history::Recording,
    qwen::{fail, Config},
    session::Usage,
    subtitles::{Segment, Transcript},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use tokio::sync::{mpsc, watch};

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;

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
    pub active_input: Option<ActiveInput>,
    pub muted: bool,
    pub usage: Option<Usage>,
    pub budget_notice: String,
    pub connections: u64,
    pub status: String,
}
#[derive(Clone, Serialize)]
pub struct ActiveInput {
    source: audio::Source,
    device: audio::Endpoint,
}

#[derive(Default)]
struct Session {
    control: Option<watch::Sender<String>>,
    mute: Option<watch::Sender<u64>>,
    display: View,
    text: Transcript,
    exit: bool,
    monitoring: bool,
    limits: Limits,
    elapsed: Duration,
    started: Option<Instant>,
    limit_reached: bool,
}
#[derive(Default)]
pub struct Live(Mutex<Session>);
pub fn suspend(app: &AppHandle) {
    publish(app, Session::suspend);
}
fn publish(app: &AppHandle, change: impl FnOnce(&mut Session)) {
    let live = app.state::<Live>();
    let mut s = live.0.lock().unwrap();
    let was_connected = s.display.connected;
    let old_notice = s.display.budget_notice.clone();
    change(&mut s);
    let connected = s.display.connected;
    let notice = s.display.budget_notice.clone();
    let state = app.state::<AppState>();
    state.snapshot.lock().unwrap().live = s.display.clone();
    drop(s);
    if connected != was_connected || notice != old_notice {
        if let Some(tray) = app.tray_by_id("main-tray") {
            let _ = tray.set_tooltip(Some(if !notice.is_empty() {
                notice.as_str()
            } else if connected {
                "LinguaDesk · 实时翻译已连接"
            } else {
                "LinguaDesk · 未连接"
            }));
        }
    }
    if !notice.is_empty() && notice != old_notice {
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.request_user_attention(Some(tauri::UserAttentionType::Informational));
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
    limits: Limits,
}

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    max_minutes: u32,
    max_tokens: u64,
}

impl Limits {
    fn read(db: &Database) -> Result<Self> {
        let limits: Self = db.get("session_limits")?.unwrap_or_default();
        limits.validate()?;
        Ok(limits)
    }

    fn validate(self) -> Result<()> {
        if self.max_minutes > 1440 || self.max_tokens > 1_000_000_000 {
            return Err(fail(
                "时长上限须为 0 至 1440 分钟，Token 上限须为 0 至 10 亿",
            ));
        }
        Ok(())
    }

    fn duration(self) -> Option<Duration> {
        (self.max_minutes > 0).then(|| Duration::from_secs(u64::from(self.max_minutes) * 60))
    }
}

#[tauri::command]
pub fn session_limits(state: tauri::State<AppState>) -> Result<Limits> {
    let db = state.db.lock().map_err(|_| AppError::State)?;
    Limits::read(&db)
}

#[tauri::command]
pub fn save_session_limits(app: AppHandle, limits: Limits) -> Result<()> {
    limits.validate()?;
    let live = app.state::<Live>();
    let session = live.0.lock().map_err(|_| AppError::State)?;
    if session.control.is_some() || session.display.phase == "paused" {
        return Err(fail("请先结束本场会话，再修改用量上限"));
    }
    let state = app.state::<AppState>();
    let db = state.db.lock().map_err(|_| AppError::State)?;
    db.set("session_limits", &limits)
}

struct StartRequest {
    options: Options,
    cloud: Option<CloudSession>,
}

#[derive(Default, Deserialize, Serialize)]
pub struct AudioSettings {
    #[serde(flatten)]
    options: Options,
    #[serde(default)]
    editing: bool,
}
impl AudioSettings {
    fn read(db: &Database) -> Result<Self> {
        Ok(db.get("audio_options")?.unwrap_or_default())
    }

    fn confirmed(db: &Database) -> Result<Options> {
        let settings = Self::read(db)?;
        if settings.editing {
            return Err(fail("音频设置尚未确认，请在实时字幕页保存或放弃修改"));
        }
        settings.options.validate()?;
        Ok(settings.options)
    }
}

fn set_audio_editing(db: &Database, editing: bool) -> Result<AudioSettings> {
    let mut settings = AudioSettings::read(db)?;
    settings.editing = editing;
    db.set("audio_options", &settings)?;
    Ok(settings)
}

fn save_audio_settings(db: &Database, options: Options) -> Result<()> {
    if !AudioSettings::read(db)?.editing {
        return Err(fail("请先选择更改音频设置"));
    }
    options.validate()?;
    db.set(
        "audio_options",
        &AudioSettings {
            options,
            editing: false,
        },
    )
}

#[derive(Deserialize, PartialEq, Serialize)]
pub struct Consent {
    source: audio::Source,
    host: String,
    application: Option<audio::Endpoint>,
}
impl Consent {
    fn for_input(options: &Options, host: String) -> Result<Self> {
        Ok(Self {
            source: options.source,
            host,
            application: options.application()?,
        })
    }

    fn key(&self) -> String {
        format!("consent_v4_{}_{}", self.source.label(), self.host)
    }

    fn granted(&self, db: &Database) -> Result<bool> {
        let key = self.key();
        match &self.application {
            Some(app) => Ok(db.get::<String>(&key)?.as_ref() == Some(&app.id)),
            None => Ok(db.get::<bool>(&key)?.unwrap_or(false)),
        }
    }

    fn grant(&self, db: &Database) -> Result<()> {
        let key = self.key();
        match &self.application {
            Some(app) => db.set(&key, &app.id),
            None => db.set(&key, &true),
        }
    }
}

#[derive(Serialize)]
pub struct ConsentStatus {
    scope: Consent,
    required: bool,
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
pub fn audio_options(state: tauri::State<AppState>) -> Result<AudioSettings> {
    let db = state.db.lock().map_err(|_| AppError::State)?;
    AudioSettings::read(&db)
}
#[tauri::command]
pub fn consent_status(state: tauri::State<AppState>) -> Result<ConsentStatus> {
    let db = state.db.lock().map_err(|_| AppError::State)?;
    let options = AudioSettings::confirmed(&db)?;
    let config: Config = db.get("qwen_config")?.unwrap_or_default();
    config.validate()?;
    let scope = Consent::for_input(&options, config.host)?;
    let required = !scope.granted(&db)?;
    Ok(ConsentStatus { scope, required })
}
#[tauri::command]
pub fn edit_audio(app: AppHandle, editing: bool) -> Result<AudioSettings> {
    let live = app.state::<Live>();
    let session = live.0.lock().map_err(|_| AppError::State)?;
    if session.control.is_some() {
        return Err(fail("请先停止当前音频会话"));
    }
    let state = app.state::<AppState>();
    let db = state.db.lock().map_err(|_| AppError::State)?;
    set_audio_editing(&db, editing)
}
#[tauri::command]
pub fn save_audio(app: AppHandle, options: Options) -> Result<()> {
    let live = app.state::<Live>();
    let session = live.0.lock().map_err(|_| AppError::State)?;
    if session.control.is_some() {
        return Err(fail("请先停止当前音频会话"));
    }
    let state = app.state::<AppState>();
    let db = state.db.lock().map_err(|_| AppError::State)?;
    save_audio_settings(&db, options)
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
pub fn live_action(app: AppHandle, action: String, consent: Option<Consent>) -> Result<()> {
    act(&app, &action, consent.as_ref())
}
impl Session {
    fn stop_clock(&mut self) {
        if let Some(started) = self.started.take() {
            self.elapsed += started.elapsed();
            if let Some(limit) = self.limits.duration() {
                self.elapsed = self.elapsed.min(limit);
            }
            self.display.seconds = self.elapsed.as_secs();
        }
    }

    fn deadline(&self) -> Option<Instant> {
        Some(self.started? + self.limits.duration()?.saturating_sub(self.elapsed))
    }

    fn reach_limit(&mut self, message: &str) {
        if self.limit_reached {
            return;
        }
        self.limit_reached = true;
        self.stop_clock();
        if let Some(control) = &self.control {
            if control.borrow().is_empty() {
                control.send_replace("stop".into());
            }
        }
        self.display.phase = "stopping".into();
        self.display.budget_notice = message.into();
    }

    fn observe_usage(&mut self, prior: &Usage, current: &Usage) {
        let mut usage = prior.clone();
        usage.add(current);
        let total = usage.total_tokens;
        self.display.usage = Some(usage);
        let limit = self.limits.max_tokens;
        if limit == 0 {
            return;
        }
        if total >= limit {
            self.reach_limit("已达到 Token 上限，本场翻译结束");
        } else if total >= (limit * 4).div_ceil(5) && self.display.budget_notice.is_empty() {
            self.display.budget_notice = "本场翻译已用去至少 80% 的 Token 额度".into();
        }
    }

    fn resolve<'a>(&self, action: &'a str) -> &'a str {
        match action {
            "toggle" if self.control.is_some() || self.display.phase == "paused" => "stop",
            "toggle" => "start",
            "pause_resume" if self.display.phase == "paused" => "start",
            "pause_resume" | "pause"
                if self.control.is_none()
                    || self.monitoring
                    || self.display.phase == "stopping" =>
            {
                ""
            }
            "pause_resume" => "pause",
            other => other,
        }
    }

    fn suspend(&mut self) {
        if let Some(control) = &self.control {
            if !control.borrow().is_empty() {
                return;
            }
            let (action, status) = if self.monitoring {
                ("stop", "Windows 休眠或唤醒，已结束本地电平测试")
            } else {
                ("pause", "Windows 已休眠或唤醒，请手动继续翻译")
            };
            control.send_replace(action.into());
            self.stop_clock();
            self.display.phase = "stopping".into();
            self.display.status = status.into();
        }
    }

    fn prepare_start(
        &self,
        db: &Database,
        action: &str,
        consent: Option<&Consent>,
        check_key: impl FnOnce() -> Result<()>,
    ) -> Result<StartRequest> {
        if !["start", "monitor"].contains(&action) || self.control.is_some() {
            return Err(fail("已有会话正在运行或收尾"));
        }
        if action == "monitor" && self.display.phase == "paused" {
            return Err(fail("请先结束暂停的翻译，再测试电平"));
        }
        let options = AudioSettings::confirmed(db)?;
        let cloud = if action == "monitor" {
            None
        } else {
            let config: Config = db.get("qwen_config")?.unwrap_or_default();
            config.validate()?;
            check_key()?;
            let scope = Consent::for_input(&options, config.host.clone())?;
            if consent.is_some_and(|confirmed| confirmed != &scope) {
                return Err(fail("音源或工作空间已更改，请重新确认后开始"));
            }
            if !scope.granted(db)? {
                if consent.is_none() {
                    return Err(fail(
                        "请在实时字幕页确认当前音源和工作空间的音频发送说明后开始",
                    ));
                }
                scope.grant(db)?;
            }
            Some(CloudSession {
                phrases: db.phrases(&config.target_language)?,
                recording_epoch: db.recording_epoch()?,
                config,
                limits: if self.display.phase == "paused" {
                    self.limits
                } else {
                    Limits::read(db)?
                },
            })
        };
        Ok(StartRequest { options, cloud })
    }

    fn begin(&mut self, request: &StartRequest) -> (watch::Receiver<String>, watch::Receiver<u64>) {
        self.monitoring = request.cloud.is_none();
        let paused = self.display.phase == "paused";
        if !paused && !self.monitoring {
            self.text = Transcript::default();
            self.display = View::default();
            self.elapsed = Duration::ZERO;
            self.limit_reached = false;
        }
        if let Some(cloud) = &request.cloud {
            self.limits = cloud.limits;
            self.started = Some(Instant::now());
        } else {
            self.display.seconds = 0;
        }
        let microphone = request.options.source == audio::Source::Microphone;
        let muted = paused && self.display.muted && microphone;
        let (tx, rx) = watch::channel(String::new());
        let (mute_tx, mute_rx) = watch::channel(u64::from(muted));
        self.control = Some(tx);
        self.mute = Some(mute_tx);
        self.display.microphone = microphone;
        self.display.muted = muted;
        self.display.phase = if self.monitoring {
            "monitor"
        } else {
            "connecting"
        }
        .into();
        self.display.error.clear();
        self.display.status.clear();
        (rx, mute_rx)
    }

    fn finish(&mut self, action: &str, result: Result<()>) {
        self.stop_clock();
        if self.monitoring {
            self.display.seconds = self.elapsed.as_secs();
        } else if self
            .limits
            .duration()
            .is_some_and(|limit| self.elapsed >= limit)
        {
            self.reach_limit("已达到会话时长上限，本场翻译结束");
        }
        let paused = !self.monitoring && !self.limit_reached && action == "pause";
        self.display.phase = if paused { "paused" } else { "idle" }.into();
        self.display.level = 0.;
        self.display.connected = false;
        self.display.active_input = None;
        if let Err(e) = result {
            self.display.error = e.to_string();
        }
        self.control = None;
        self.mute = None;
        self.monitoring = false;
        if !paused {
            self.display.muted = false;
        }
    }
}

pub fn act(app: &AppHandle, action: &str, consent: Option<&Consent>) -> Result<()> {
    let live = app.state::<Live>();
    let mut s = live.0.lock().map_err(|_| AppError::State)?;
    let action = s.resolve(action);
    if action.is_empty() {
        return Ok(());
    }
    if matches!(action, "stop" | "pause" | "exit") {
        if action == "exit" {
            s.exit = true;
        }
        if let Some(tx) = &s.control {
            tx.send_replace(action.to_owned());
            s.stop_clock();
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
    let state = app.state::<AppState>();
    let db = state.db.lock().map_err(|_| AppError::State)?;
    let request = s.prepare_start(&db, action, consent, || {
        crate::security::read_key().map(|_| ())
    })?;
    drop(db);
    let (stop, mute) = s.begin(&request);
    drop(s);
    publish(app, |_| {});
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result = stream(&app, request, stop.clone(), mute).await;
        let mut quit = false;
        publish(&app, |s| {
            s.finish(&stop.borrow(), result);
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
    request: StartRequest,
    stop: watch::Receiver<String>,
    mute: watch::Receiver<u64>,
) -> Result<()> {
    let source = request.options.source;
    let started = Instant::now();
    let (opened, mut ready) = watch::channel(false);
    run_input(
        request,
        stop,
        mute,
        move |options, stop, mute, output| {
            let app = app.clone();
            tokio::spawn(audio::supervise(
                options,
                stop,
                mute,
                output,
                move |device| {
                    if device.is_some() {
                        opened.send_replace(true);
                    }
                    publish(&app, |s| {
                        s.display.active_input =
                            device.map(|device| ActiveInput { source, device });
                    });
                },
            ))
        },
        |cloud, mut rx, mut stop, mute| async move {
            if source == audio::Source::Application {
                // Activation may fail even if the selected process was alive at confirmation.
                let started = tokio::select! {
                    biased;
                    _ = stop.changed() => return Ok(()),
                    result = ready.wait_for(|opened| *opened) => result.is_ok(),
                };
                if !started {
                    return match rx.recv().await {
                        Some(Err(error)) => Err(error),
                        _ => Err(fail("无法启动指定应用的声音采集，请重新选择")),
                    };
                }
            }
            translate(app, source, cloud, rx, stop, mute).await
        },
        |chunk| {
            publish(app, |s| {
                s.display.level = if s.display.muted { 0. } else { chunk.level };
                s.display.seconds = started.elapsed().as_secs();
            })
        },
    )
    .await
}

type Stop = watch::Receiver<String>;
type Mute = watch::Receiver<u64>;
type AudioQueue = mpsc::Receiver<Result<audio::Chunk>>;

async fn translate(
    app: &AppHandle,
    source: audio::Source,
    cloud: CloudSession,
    rx: AudioQueue,
    stop: Stop,
    mute: Mute,
) -> Result<()> {
    let mut records = BTreeMap::<u64, Option<Recording>>::new();
    let (base_generation, prior_usage, deadline) = {
        let live = app.state::<Live>();
        let s = live.0.lock().map_err(|_| AppError::State)?;
        (
            s.display.connections,
            s.display.usage.clone().unwrap_or_default(),
            s.deadline(),
        )
    };
    let result = crate::session::run(
        cloud.config.clone(),
        cloud.phrases,
        rx,
        stop,
        mute,
        deadline,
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
                        s.display.connections = base_generation + generation;
                        if s.started.is_some() {
                            s.display.connected = true;
                            s.display.phase = "waiting".into();
                            if generation > 1 {
                                s.display.status = "已切换至新会话".into();
                            }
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
                    if s.started.is_some() {
                        s.display.phase = phase.into();
                        s.display.status = message.into();
                    }
                    s.display.connected = false;
                }),
                Event::Usage(usage) => publish(app, |s| s.observe_usage(&prior_usage, &usage)),
                Event::TimeLimit => publish(app, |s| {
                    s.reach_limit("已达到会话时长上限，本场翻译结束");
                }),
                Event::Level(level, active) => publish(app, |s| {
                    s.display.level = level;
                    if let Some(started) = s.started {
                        s.display.seconds = (s.elapsed + started.elapsed()).as_secs();
                        if s.display.connected {
                            s.display.phase = if active { "streaming" } else { "waiting" }.into();
                        }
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
}

async fn run_input<C: std::future::Future<Output = Result<()>>>(
    request: StartRequest,
    mut stop: Stop,
    mute: Mute,
    capture: impl FnOnce(
        Options,
        Stop,
        Mute,
        mpsc::Sender<Result<audio::Chunk>>,
    ) -> tokio::task::JoinHandle<()>,
    translate: impl FnOnce(CloudSession, AudioQueue, Stop, Mute) -> C,
    mut monitor: impl FnMut(audio::Chunk),
) -> Result<()> {
    if !stop.borrow().is_empty() {
        return Ok(());
    }
    let (tx, mut rx) = mpsc::channel(10);
    let capture = capture(request.options, stop.clone(), mute.clone(), tx);
    let result = if let Some(cloud) = request.cloud {
        translate(cloud, rx, stop, mute).await
    } else {
        let result = loop {
            tokio::select! {
                biased;
                _ = stop.changed() => break Ok(()),
                chunk = rx.recv() => match chunk {
                    Some(Ok(chunk)) => monitor(chunk),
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
