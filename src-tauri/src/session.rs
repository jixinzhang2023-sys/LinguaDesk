use crate::{
    audio::Chunk,
    core::error::{AppError, Result},
    qwen::{self, Config, Socket},
};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures_util::SinkExt;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant, SystemTime},
};
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
};
use tokio_tungstenite::tungstenite::Message;

pub const ROTATE_AFTER: Duration = Duration::from_secs(20 * 60);
const ROTATE_TOKENS: u64 = 40_000;

#[derive(Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
}
impl Usage {
    fn read(event: &Value) -> Option<Self> {
        if event["type"] != "response.done" {
            return None;
        }
        let usage = event.pointer("/response/usage")?;
        Some(Self {
            input_tokens: usage["input_tokens"].as_u64()?,
            output_tokens: usage["output_tokens"].as_u64()?,
            total_tokens: usage["total_tokens"].as_u64()?,
        })
    }
    pub fn add(&mut self, other: &Self) {
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.total_tokens = self.total_tokens.saturating_add(other.total_tokens);
    }
}

pub enum Event {
    Status(&'static str, &'static str),
    Connected(u64),
    Closed(u64),
    Server(u64, Value),
    Usage(Usage),
    TimeLimit,
    Level(f32, bool),
}

struct Connection {
    socket: Socket,
    generation: u64,
    opened: Instant,
    usage: Option<Usage>,
    speaking: bool,
}
impl Connection {
    fn observe(&mut self, value: Value, emit: &mut impl FnMut(Event)) {
        match value["type"].as_str() {
            Some("input_audio_buffer.speech_started") => self.speaking = true,
            Some("input_audio_buffer.speech_stopped") => self.speaking = false,
            _ => {}
        }
        if let Some(usage) = Usage::read(&value) {
            self.usage = Some(usage);
        }
        emit(Event::Server(self.generation, value));
    }
}

fn connect(config: &Config, phrases: &BTreeMap<String, String>) -> JoinHandle<Result<Socket>> {
    let config = config.clone();
    let phrases = phrases.clone();
    tokio::spawn(async move {
        tokio::time::timeout(
            Duration::from_secs(15),
            qwen::configured(&config, &phrases, |_| {}),
        )
        .await
        .map_err(|_| qwen::network("会话连接超时"))?
    })
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;

pub fn retry_delay(attempt: usize) -> Option<Duration> {
    [1, 2, 4]
        .get(attempt)
        .map(|seconds| Duration::from_secs(*seconds))
}

// One bounded receiver owns the audio path. While disconnected, arriving audio is discarded.
pub async fn run(
    config: Config,
    phrases: BTreeMap<String, String>,
    audio: mpsc::Receiver<Result<Chunk>>,
    stop: watch::Receiver<String>,
    mute: watch::Receiver<u64>,
    deadline: Option<Instant>,
    emit: impl FnMut(Event),
) -> Result<()> {
    run_with(
        audio,
        stop,
        mute,
        emit,
        || connect(&config, &phrases),
        ROTATE_AFTER,
        deadline,
    )
    .await
}

async fn run_with(
    mut audio: mpsc::Receiver<Result<Chunk>>,
    mut stop: watch::Receiver<String>,
    mut mute: watch::Receiver<u64>,
    mut emit: impl FnMut(Event),
    open: impl Fn() -> JoinHandle<Result<Socket>>,
    rotate_after: Duration,
    deadline: Option<Instant>,
) -> Result<()> {
    if !stop.borrow().is_empty() {
        return Ok(());
    }
    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
        emit(Event::TimeLimit);
        return Ok(());
    }
    let mut active: Option<Connection> = None;
    let mut retiring: Option<Connection> = None;
    let mut prepared: Option<Socket> = None;
    let mut pending = Some(open());
    let mut retry_at: Option<Instant> = None;
    let mut retiring_deadline = Instant::now();
    let mut retries = 0;
    let mut generation = 0;
    let mut completed = Usage::default();
    let mut reported = Usage::default();
    let wait_for_deadline = || async {
        match deadline {
            Some(deadline) => tokio::time::sleep_until(deadline.into()).await,
            None => std::future::pending::<()>().await,
        }
    };
    let mut timer = tokio::time::interval(Duration::from_secs(1));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_wake = SystemTime::now();
    let mut last_audio = Instant::now();
    let mut last_ping = Instant::now();
    let mut previous_sequence = 0;
    let mut previous_timestamp = 0;
    let result: Result<()> = async {
        loop {
            if !stop.borrow().is_empty() { break; }
            if last_wake.elapsed().unwrap_or(Duration::MAX) > Duration::from_secs(8) {
                return Err(AppError::Suspended);
            }
            last_wake = SystemTime::now();
            let mut failure = None;
            tokio::select! {
                biased;
                _ = stop.changed() => break,
                _ = wait_for_deadline() => {
                    emit(Event::TimeLimit);
                    break;
                },
                _ = mute.changed() => {
                    // A cancelled send may have buffered bytes. Close that connection before continuing.
                    failure = Some(qwen::network("麦克风静音状态已变更，重新建立音频会话"));
                },
                _ = timer.tick() => {
                    if last_wake.elapsed().unwrap_or(Duration::MAX) > Duration::from_secs(8) {
                        return Err(AppError::Suspended);
                    }
                    if last_audio.elapsed() > Duration::from_secs(8) {
                        return Err(qwen::fail("音频设备长时间未响应，请重新开始"));
                    }
                    if retry_at.is_some_and(|time| Instant::now() >= time) {
                        pending = Some(open());
                        retry_at = None;
                    }
                    if let Some(connection) = &mut active {
                        let due = connection.opened.elapsed() >= rotate_after
                            || connection.usage.as_ref().is_some_and(|u| u.total_tokens >= ROTATE_TOKENS);
                        if due && pending.is_none() && prepared.is_none() && retry_at.is_none() && retiring.is_none() {
                            pending = Some(open());
                        }
                        if last_ping.elapsed() >= Duration::from_secs(10) {
                            let result = tokio::time::timeout(Duration::from_secs(2), connection.socket.send(Message::Ping(Default::default()))).await;
                            if !matches!(result, Ok(Ok(()))) {
                                failure = Some(qwen::network("连接心跳失败"));
                            }
                            last_ping = Instant::now();
                        }
                    }
                    if retiring.is_some() && Instant::now() >= retiring_deadline {
                        if let Some(old) = retiring.take() {
                            emit(Event::Closed(old.generation));
                            if let Some(usage) = old.usage { completed.add(&usage); }
                        }
                    }
                },
                result = async { pending.as_mut().unwrap().await }, if pending.is_some() => {
                    pending = None;
                    match result.map_err(|_| AppError::State)? {
                        Ok(socket) => {
                            prepared = Some(socket);
                        },
                        Err(error) => failure = Some(error),
                    }
                },
                value = async { qwen::event(&mut retiring.as_mut().unwrap().socket).await }, if retiring.is_some() => {
                    match value {
                        Ok(value) if value["type"] != "session.finished" => {
                            retiring.as_mut().unwrap().observe(value, &mut emit);
                        }
                        _ => {
                            if let Some(old) = retiring.take() {
                                emit(Event::Closed(old.generation));
                                if let Some(usage) = old.usage { completed.add(&usage); }
                            }
                        }
                    }
                },
                value = async { qwen::event(&mut active.as_mut().unwrap().socket).await }, if active.is_some() => {
                    match value {
                        Ok(value) if value["type"] == "session.finished" => failure = Some(qwen::network("会话已由服务器关闭")),
                        Ok(value) => active.as_mut().unwrap().observe(value, &mut emit),
                        Err(error) => failure = Some(error),
                    }
                },
                chunk = audio.recv() => {
                    let Some(chunk) = chunk else { break };
                    let chunk = chunk?;
                    if chunk.sequence != previous_sequence + 1 || chunk.timestamp_ms < previous_timestamp {
                        return Err(qwen::fail("音频块顺序异常，请重新开始"));
                    }
                    previous_sequence = chunk.sequence;
                    previous_timestamp = chunk.timestamp_ms;
                    if last_wake.elapsed().unwrap_or(Duration::MAX) > Duration::from_secs(8) {
                        return Err(AppError::Suspended);
                    }
                    last_audio = Instant::now();
                    let epoch = *mute.borrow_and_update();
                    let audible = epoch & 1 == 0 && chunk.mute_epoch == epoch && !chunk.pcm.is_empty();
                    emit(Event::Level(if epoch & 1 == 0 { chunk.level } else { 0. }, audible && active.is_some()));
                    if let Some(connection) = active.as_mut().filter(|_| audible) {
                        if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
                            emit(Event::TimeLimit);
                            break;
                        }
                        let send = tokio::time::timeout(Duration::from_secs(2), qwen::send(&mut connection.socket,
                            serde_json::json!({"type":"input_audio_buffer.append","audio":STANDARD.encode(&chunk.pcm)})));
                        tokio::select! {
                            biased;
                            _ = stop.changed() => break,
                            _ = wait_for_deadline() => {
                                emit(Event::TimeLimit);
                                // Do not flush a frame that may have been buffered by the cancelled send.
                                if let Some(usage) = active.take().and_then(|connection| connection.usage) {
                                    completed.add(&usage);
                                }
                                break;
                            },
                            _ = mute.changed() => failure = Some(qwen::network("麦克风静音状态已变更，重新建立音频会话")),
                            result = send => {
                                if let Err(error) = result.unwrap_or_else(|_| Err(qwen::network("音频发送超时"))) {
                                    failure = Some(error);
                                }
                            }
                        }
                    }
                },
            }
            let mut total = completed.clone();
            if let Some(usage) = active.as_ref().and_then(|c| c.usage.as_ref()) { total.add(usage); }
            if let Some(usage) = retiring.as_ref().and_then(|c| c.usage.as_ref()) { total.add(usage); }
            if total != reported {
                reported = total.clone();
                emit(Event::Usage(total));
            }
            if !stop.borrow().is_empty() { break; }
            if active.as_ref().is_some_and(|c| c.opened.elapsed() > Duration::from_secs(30)) {
                retries = 0;
            }
            if let Some(error) = failure {
                if !matches!(error, AppError::Network(_) | AppError::ContextLimit) { return Err(error); }
                if let Some(old) = active.take() {
                    emit(Event::Closed(old.generation));
                    if let Some(usage) = old.usage { completed.add(&usage); }
                }
                if let Some(task) = pending.take() { task.abort(); }
                if prepared.is_none() {
                    let delay = retry_delay(retries).ok_or(error)?;
                    retries += 1;
                    retry_at = Some(Instant::now() + delay);
                }
                emit(Event::Status("reconnecting", "连接中断，正在有限重连。期间字幕可能缺失"));
            }
            let can_switch = active.as_ref().is_none_or(|connection| !connection.speaking || connection.opened.elapsed() >= rotate_after + Duration::from_secs(60));
            if prepared.is_some() && can_switch && retiring.is_none() {
                if let Some(mut old) = active.take() {
                    let _ = tokio::time::timeout(Duration::from_millis(300), qwen::send(&mut old.socket, serde_json::json!({"type":"session.finish"}))).await;
                    retiring_deadline = Instant::now() + Duration::from_secs(3);
                    retiring = Some(old);
                }
                generation += 1;
                active = Some(Connection {
                    socket: prepared.take().unwrap(), generation, opened: Instant::now(), usage: None, speaking: false,
                });
                emit(Event::Connected(generation));
            }
        }
        Ok(())
    }.await;
    drop(audio);
    if let Some(task) = pending {
        task.abort();
    }
    drop(prepared);
    if result.is_err() {
        return result;
    }
    // The retiring stream already received session.finish and keeps its original deadline.
    if let Some(mut connection) = active {
        let generation = connection.generation;
        let _ = qwen::finish(&mut connection.socket, |value| {
            if let Some(usage) = Usage::read(value) {
                connection.usage = Some(usage);
            }
            emit(Event::Server(generation, value.clone()));
        })
        .await;
        if let Some(usage) = connection.usage {
            completed.add(&usage);
        }
    }
    if let Some(mut old) = retiring {
        while Instant::now() < retiring_deadline {
            match tokio::time::timeout_at(retiring_deadline.into(), qwen::event(&mut old.socket))
                .await
            {
                Ok(Ok(value)) if value["type"] != "session.finished" => {
                    old.observe(value, &mut emit);
                }
                _ => break,
            }
        }
        if let Some(usage) = old.usage {
            completed.add(&usage);
        }
    }
    if completed.total_tokens > reported.total_tokens {
        emit(Event::Usage(completed));
    }
    result
}
