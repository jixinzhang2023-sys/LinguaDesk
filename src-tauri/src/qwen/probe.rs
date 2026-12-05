use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::collections::HashMap;

// Preserve identifier equality across event types without retaining service IDs.
#[derive(Default)]
struct Capture {
    events: Vec<Value>,
    ids: HashMap<String, String>,
    source: bool,
    translation: bool,
}
impl Capture {
    fn redact(&mut self, v: &Value, key: &str) -> Value {
        match v {
            Value::Object(map) => Value::Object(
                map.iter()
                    .filter(|(k, _)| {
                        !["audio", "authorization", "api_key", "token", "voice"]
                            .contains(&k.as_str())
                            || k.as_str() == "audio" && map[*k].is_object()
                    })
                    .map(|(k, v)| (k.clone(), self.redact(v, k)))
                    .collect(),
            ),
            Value::Array(a) => Value::Array(a.iter().map(|v| self.redact(v, key)).collect()),
            Value::String(s) if key == "id" || key.ends_with("_id") => {
                let n = self.ids.len() + 1;
                json!(self
                    .ids
                    .entry(s.clone())
                    .or_insert_with(|| format!("id-{n}")))
            }
            Value::String(s)
                if [
                    "type",
                    "model",
                    "role",
                    "status",
                    "language",
                    "input_modalities",
                    "output_modalities",
                    "object",
                ]
                .contains(&key)
                    && s.len() < 84
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) =>
            {
                v.clone()
            }
            Value::String(_) => json!("[redacted]"),
            _ => v.clone(),
        }
    }
    fn observe(&mut self, v: &Value) {
        let nonempty = |k: &str| v[k].as_str().is_some_and(|s| !s.trim().is_empty());
        self.source |= v["type"] == "conversation.item.input_audio_transcription.completed"
            && nonempty("transcript");
        self.translation |= v["type"] == "response.text.done" && nonempty("text");
        let entry = self.redact(v, "");
        self.events.push(entry);
    }
}
#[test]
fn rejects_foreign_hosts_and_model_versions() {
    let mut c = Config {
        region: "cn-beijing".into(),
        host: "ws-demo.cn-beijing.maas.aliyuncs.com".into(),
        ..Config::default()
    };
    assert!(c.validate().is_ok());
    for host in [
        "evil.test",
        "evil.test/ws-demo.cn-beijing.maas.aliyuncs.com",
        "x@ws-demo.cn-beijing.maas.aliyuncs.com",
        "ws-demo.ap-southeast-1.maas.aliyuncs.com",
    ] {
        c.host = host.into();
        assert!(c.validate().is_err());
    }
}
#[test]
fn redaction_preserves_links_without_text_or_audio() {
    let mut cap = Capture::default();
    let v = json!({"item_id":"private","item":{"id":"private","text":"sensitive","audio":"bytes"}});
    let r = cap.redact(&v, "");
    assert_eq!(r["item_id"], r["item"]["id"]);
    assert!(!r.to_string().contains("private"));
    assert!(!r.to_string().contains("sensitive"));
    assert!(r["item"].get("audio").is_none());
}
#[tokio::test]
async fn reports_service_errors_without_exposing_server_details() {
    use tokio::net::TcpListener;
    use tokio_tungstenite::tungstenite::protocol::Role;

    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    let (client, server) = tokio::join!(TcpStream::connect(address), listener.accept());
    let mut client =
        Socket::from_raw_socket(MaybeTlsStream::Plain(client.unwrap()), Role::Client, None).await;
    let mut server = WebSocketStream::from_raw_socket(server.unwrap().0, Role::Server, None).await;

    for (code, expected) in [
        ("InvalidApiKey", "API Key 无效或无权限"),
        ("model_not_found", "模型未开通或不可用"),
        ("insufficient_quota", "服务额度不足"),
        ("rate_limit_exceeded", "请求频率过高"),
        ("unknown", "服务端拒绝请求，请检查会话配置、模型权限与额度"),
    ] {
        let frame = json!({
            "type": "error",
            "error": {"code": code, "message": "private provider detail"}
        });
        server
            .send(Message::Text(frame.to_string().into()))
            .await
            .unwrap();
        assert_eq!(event(&mut client).await.unwrap_err().to_string(), expected);
    }
}

fn live_config() -> Result<Config> {
    let host = std::env::var("LINGUADESK_PROBE_HOST").map_err(|_| fail("需要控制台 Host"))?;
    let region = host.split('.').nth(1).unwrap_or_default().to_string();
    let config = Config {
        host,
        region,
        ..Config::default()
    };
    config.validate()?;
    Ok(config)
}

async fn send_fixed_audio(ws: &mut Socket) -> Result<()> {
    let pcm = include_bytes!("../../../tests/integration/good-morning.pcm");
    let mut bytes = pcm.to_vec();
    bytes.resize(bytes.len() + 32000, 0);
    for chunk in bytes.chunks(3200) {
        send(
            ws,
            json!({"type": "input_audio_buffer.append", "audio": STANDARD.encode(chunk)}),
        )
        .await?;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "explicit live verification sends the fixed English sample to the configured workspace"]
async fn live_fixed_sample() -> Result<()> {
    let config = live_config()?;
    tokio::time::timeout(Duration::from_secs(40), async {
        let mut capture = Capture::default();
        let mut ws = configured(&config, &Default::default(), |v| capture.observe(v)).await?;
        send_fixed_audio(&mut ws).await?;
        if let Ok(observed) = tokio::time::timeout(Duration::from_secs(8), async {
            while !(capture.source && capture.translation) {
                capture.observe(&event(&mut ws).await?);
            }
            Ok::<(), AppError>(())
        })
        .await
        {
            observed?;
        }
        finish(&mut ws, |v| capture.observe(v)).await?;
        if !capture.source || !capture.translation {
            return Err(fail("缺少非空原文或译文最终事件"));
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures");
        let name = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis();
        std::fs::write(
            dir.join(format!("qwen38-live-{name}.json")),
            serde_json::to_vec_pretty(&capture.events).map_err(|_| AppError::Storage)?,
        )
        .map_err(|_| AppError::Storage)?;
        Ok(())
    })
    .await
    .map_err(|_| fail("固定样本验证超时"))?
}

#[tokio::test]
#[ignore = "explicit live glossary verification sends the public fixed sample"]
async fn live_glossary_sample() -> Result<()> {
    let config = live_config()?;
    let expected = "晨安问候";
    let phrases = [("Good morning".into(), expected.into())]
        .into_iter()
        .collect();
    tokio::time::timeout(Duration::from_secs(30), async {
        let mut echoed = false;
        let mut ws = configured(&config, &phrases, |event| {
            if event["type"] == "session.updated" {
                echoed = event
                    .pointer("/session/translation/corpus/phrases/Good morning")
                    .and_then(Value::as_str)
                    == Some(expected);
            }
        })
        .await?;
        send_fixed_audio(&mut ws).await?;
        let mut used = false;
        finish(&mut ws, |event| {
            if event["type"] == "response.text.done" {
                used |= event["text"]
                    .as_str()
                    .is_some_and(|text| text.contains(expected));
            }
        })
        .await?;
        assert!(
            echoed || used,
            "server did not echo the configured glossary or use it in the final translation"
        );
        assert!(
            used,
            "server confirmed the glossary but did not use the requested term in this sample"
        );
        Ok(())
    })
    .await
    .map_err(|_| fail("热词联调超时"))?
}
