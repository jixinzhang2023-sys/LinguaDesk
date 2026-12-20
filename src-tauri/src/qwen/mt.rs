use super::{fail, network, Config, LANGUAGES};
use crate::core::error::Result;
use reqwest::{redirect, Client};
use serde::Serialize;
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Translation {
    pub text: String,
    pub total_tokens: Option<u64>,
}

fn invalid_character(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

fn body(source: &str, target: &str) -> Result<Value> {
    if !LANGUAGES.contains(&target) {
        return Err(fail("请选择支持的目标语言"));
    }
    if source.trim().is_empty()
        || source.chars().count() > 500
        || source.chars().any(invalid_character)
    {
        return Err(fail("请输入 1–500 个字符的单段文字"));
    }
    let trimmed = source.trim();
    let lower = trimmed.to_ascii_lowercase();
    if ((4..=8).contains(&trimmed.len()) && trimmed.bytes().all(|b| b.is_ascii_digit()))
        || lower.contains("bearer ")
        || lower.contains("-----begin private key")
        || lower
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
            .any(|s| s.starts_with("sk-") && s.len() >= 15)
        || (trimmed.contains("验证码") && trimmed.chars().filter(char::is_ascii_digit).count() >= 4)
    {
        return Err(fail("内容可能包含验证码或密钥，已在本地拦截"));
    }
    Ok(json!({
        "model":"qwen-mt-flash", "stream":false,
        "messages":[{"role":"user","content":source}],
        "translation_options":{"source_lang":"auto","target_lang":target}
    }))
}

fn decode(status: u16, bytes: &[u8]) -> Result<Translation> {
    match status {
        200 => (),
        401 | 403 => return Err(fail("请检查百炼 Key 和此工作空间的文字模型权限")),
        404 => return Err(fail("工作空间或 Qwen-MT 模型不可用")),
        429 => return Err(network("文字翻译请求过于频繁或额度不足，请稍后再试")),
        500..=599 => return Err(network("百炼暂时不可用，请稍后再试")),
        _ => return Err(fail("百炼拒绝文字翻译请求，请检查配置与额度")),
    }
    let invalid = || fail("未收到完整的单段译文，请重试");
    let v: Value = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    let choice = &v["choices"][0];
    if choice["finish_reason"] != "stop" || !choice["message"]["refusal"].is_null() {
        return Err(invalid());
    }
    let text = choice["message"]["content"].as_str().ok_or_else(invalid)?;
    if text.trim().is_empty() || text.chars().count() > 4000 || text.chars().any(invalid_character)
    {
        return Err(invalid());
    }
    Ok(Translation {
        text: text.into(),
        total_tokens: v["usage"]["total_tokens"].as_u64(),
    })
}

pub async fn translate(config: &Config, source: &str, target: &str) -> Result<Translation> {
    config.validate_workspace()?;
    let payload = body(source, target)?;
    let key = crate::security::read_key()?;
    let client = Client::builder()
        .https_only(true)
        .redirect(redirect::Policy::none())
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|_| network("文字翻译客户端初始化失败"))?;
    let url = format!(
        "https://{}/compatible-mode/v1/chat/completions",
        config.host
    );
    let failure = |e: reqwest::Error| {
        if e.is_timeout() {
            network("翻译超时，请重试")
        } else {
            network("无法连接百炼，请检查网络和 API Host")
        }
    };
    let mut response = client
        .post(url)
        .bearer_auth(key.as_str())
        .json(&payload)
        .send()
        .await
        .map_err(failure)?;
    let status = response.status().as_u16();
    let mut bytes = Vec::new();
    if status == 200 {
        while let Some(part) = response.chunk().await.map_err(failure)? {
            if bytes.len() + part.len() > 64 * 1024 {
                return Err(fail("文字翻译响应过大"));
            }
            bytes.extend_from_slice(&part);
        }
    }
    decode(status, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "sends one fixed Chinese sentence to the explicitly selected Qwen-MT workspace"]
    async fn live_fixed_text() {
        let host = std::env::var("LINGUADESK_PROBE_HOST").expect("set LINGUADESK_PROBE_HOST");
        let region = host.split('.').nth(1).unwrap_or_default().to_owned();
        let config = Config {
            host,
            region,
            ..Default::default()
        };
        let start = std::time::Instant::now();
        let result = translate(&config, "明天见。", "en").await.unwrap();
        println!(
            "Fixed example: {:?}, tokens={:?}, elapsed={:?}",
            result.text,
            result.total_tokens,
            start.elapsed()
        );
        assert!(result.text.to_lowercase().contains("tomorrow"));
    }
    #[test]
    fn payload_only_contains_one_draft() {
        let v = body("明天开会", "en").unwrap();
        assert_eq!(v["messages"], json!([{"role":"user","content":"明天开会"}]));
        assert_eq!(
            v["translation_options"],
            json!({"source_lang":"auto","target_lang":"en"})
        );
        assert_eq!(v["stream"], false);
        assert!(body(&"好".repeat(500), "ja").is_ok());
        for t in [
            " ",
            "a\nb",
            "a\u{2028}b",
            "a\u{2029}b",
            "a\tb",
            "123456",
            "我的验证码是2345",
            "sk-EXAMPLE-ONLY",
            &"🚀".repeat(501),
        ] {
            assert!(body(t, "en").is_err());
        }
        assert!(body("hello", "bogus").is_err());
    }
    #[test]
    fn complete_responses_only() {
        let mut v = json!({"choices":[{"finish_reason":"stop","message":{"content":"Hello!"}}],"usage":{"total_tokens":29}});
        let result = decode(200, v.to_string().as_bytes()).unwrap();
        assert_eq!(result.text, "Hello!");
        assert_eq!(result.total_tokens, Some(29));
        v["choices"][0]["finish_reason"] = json!("length");
        assert!(decode(200, v.to_string().as_bytes()).is_err());
        for status in [200, 302, 401, 403, 404, 429, 500] {
            assert!(!decode(status, b"private")
                .unwrap_err()
                .to_string()
                .contains("private"));
        }
    }
}
