pub mod mt;
use crate::core::error::{AppError, Result};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio_tungstenite::{
    tungstenite::{
        client::IntoClientRequest,
        http::{header::AUTHORIZATION, HeaderValue},
        Message,
    },
    MaybeTlsStream, WebSocketStream,
};

pub type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
pub const MODEL: &str = "qwen3.8-livetranslate-flash-realtime";
pub const LANGUAGES: [&str; 7] = ["zh", "en", "ja", "ko", "fr", "de", "es"];
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Config {
    pub host: String,
    pub region: String,
    pub model: String,
    pub target_language: String,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            host: String::new(),
            region: String::new(),
            model: MODEL.into(),
            target_language: "zh".into(),
        }
    }
}
pub fn fail(s: &str) -> AppError {
    AppError::Validation(s.into())
}
pub fn network(s: &str) -> AppError {
    AppError::Network(s.into())
}
impl Config {
    pub fn validate_workspace(&self) -> Result<()> {
        if !["cn-beijing", "ap-southeast-1"].contains(&self.region.as_str()) {
            return Err(fail("请选择控制台地域"));
        }
        let suffix = format!(".{}.maas.aliyuncs.com", self.region);
        let ws = self.host.strip_suffix(&suffix).unwrap_or_default();
        if ws.is_empty()
            || ws.len() > 63
            || ws.starts_with('-')
            || ws.ends_with('-')
            || !ws
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return Err(fail(
                "API Host 与地域或 Workspace 不匹配，请复制控制台主机名",
            ));
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<()> {
        self.validate_workspace()?;
        if self.model != MODEL {
            return Err(fail("协议验证仅支持 Qwen LiveTranslate 3.8 指定模型"));
        }
        if !LANGUAGES.contains(&self.target_language.as_str()) {
            return Err(fail("目标语言无效"));
        }
        Ok(())
    }
}
pub async fn send(ws: &mut Socket, event: Value) -> Result<()> {
    ws.send(Message::Text(event.to_string().into()))
        .await
        .map_err(|_| network("WebSocket 发送失败"))
}
pub async fn event(ws: &mut Socket) -> Result<Value> {
    loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => {
                let v: Value = serde_json::from_str(&t).map_err(|_| fail("服务端事件格式错误"))?;
                if v["type"] == "error" {
                    let code = v
                        .pointer("/error/code")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let msg = match code.as_str() {
                        "context_length_exceeded"
                        | "session_context_exceeded"
                        | "context_limit_exceeded" => return Err(AppError::ContextLimit),
                        "invalid_api_key" | "invalidapikey" | "unauthorized" => {
                            "API Key 无效或无权限"
                        }
                        "model_not_found" | "modelnotfound" => "模型未开通或不可用",
                        "insufficient_quota" | "quota_exceeded" => "服务额度不足",
                        "rate_limit_exceeded" | "rate_limited" => "请求频率过高",
                        _ => "服务端拒绝请求，请检查会话配置、模型权限与额度",
                    };
                    return Err(fail(msg));
                }
                return Ok(v);
            }
            Some(Ok(Message::Ping(_))) => ws.flush().await.map_err(|_| network("心跳响应失败"))?,
            Some(Ok(Message::Pong(_))) => continue,
            _ => return Err(network("实时翻译连接已断开")),
        }
    }
}
pub async fn open(config: &Config) -> Result<Socket> {
    config.validate()?;
    let key = crate::security::read_key()?;
    let url = format!(
        "wss://{}/api-ws/v1/realtime?model={}",
        config.host, config.model
    );
    let mut req = url
        .into_client_request()
        .map_err(|_| fail("API Host 无效"))?;
    let bearer = zeroize::Zeroizing::new(format!("Bearer {}", key.as_str()));
    let mut auth = HeaderValue::from_str(&bearer).map_err(|_| fail("API Key 格式无效"))?;
    auth.set_sensitive(true);
    req.headers_mut().insert(AUTHORIZATION, auth);
    let (ws, _) = tokio_tungstenite::connect_async(req).await.map_err(|e| {
        use tokio_tungstenite::tungstenite::Error;
        let msg = match e {
            Error::Http(r) => match r.status().as_u16() {
                401 | 403 => "API Key 无效或当前工作空间无权限",
                404 => "Workspace、API Host 或模型不可用",
                429 => return network("请求频率过高，请稍后重试"),
                500..=599 => return network("百炼暂时不可用"),
                _ => "WebSocket 握手被拒绝",
            },
            Error::Tls(_) => "TLS 验证失败，请检查网络与证书",
            _ => return network("无法连接百炼，请检查网络和 API Host"),
        };
        fail(msg)
    })?;
    Ok(ws)
}
pub async fn configured(
    config: &Config,
    phrases: &std::collections::BTreeMap<String, String>,
    mut observe: impl FnMut(&Value),
) -> Result<Socket> {
    let mut ws = open(config).await?;
    let created = event(&mut ws).await?;
    observe(&created);
    if created["type"] != "session.created" {
        return Err(fail("首个事件不是 session.created"));
    }
    let mut session = json!({
        "input_modalities": ["audio"],
        "output_modalities": ["text"],
        "audio": {"input": {
            "format": {"type": "pcm", "sample_rate": 16000},
            "turn_detection": {"type": "speaker_detection", "threshold": 0.5}
        }},
        "translation": {"language": config.target_language}
    });
    if !phrases.is_empty() {
        session["translation"]["corpus"] = json!({"phrases": phrases});
    }
    send(
        &mut ws,
        json!({"type": "session.update", "session": session}),
    )
    .await?;
    let updated = event(&mut ws).await?;
    observe(&updated);
    if updated["type"] != "session.updated"
        || updated.pointer("/session/output_modalities") != Some(&json!(["text"]))
    {
        return Err(fail("未收到文本模式的 session.updated 确认"));
    }
    Ok(ws)
}
pub async fn finish(ws: &mut Socket, mut observe: impl FnMut(&Value)) -> Result<()> {
    tokio::time::timeout(Duration::from_secs(3), async {
        send(ws, json!({"type":"session.finish"})).await?;
        loop {
            let v = event(ws).await?;
            observe(&v);
            if v["type"] == "session.finished" {
                break;
            }
        }
        let _ = ws.close(None).await;
        Ok(())
    })
    .await
    .map_err(|_| fail("等待 session.finished 超时"))?
}
#[cfg(test)]
mod probe;
