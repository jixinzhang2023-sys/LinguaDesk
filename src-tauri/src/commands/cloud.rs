use crate::{
    core::{
        error::{AppError, Result},
        state::AppState,
    },
    qwen::{self, Config},
    security,
};
use std::{sync::Mutex, time::Duration};
use tokio::sync::watch;
#[derive(Default)]
pub struct Probe(pub Mutex<Option<watch::Sender<bool>>>);
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSettings {
    config: Config,
    has_key: bool,
}
#[tauri::command]
pub fn cloud_settings(state: tauri::State<AppState>) -> Result<CloudSettings> {
    let config = state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .get("qwen_config")?
        .unwrap_or_default();
    Ok(CloudSettings {
        config,
        has_key: security::read_key().is_ok(),
    })
}
#[tauri::command]
pub fn save_cloud(
    app: tauri::AppHandle,
    state: tauri::State<AppState>,
    config: Config,
) -> Result<()> {
    config.validate()?;
    state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .set("qwen_config", &config)?;
    crate::typing::dismiss(&app);
    Ok(())
}
#[tauri::command]
pub async fn edit_cloud_key(window: tauri::WebviewWindow) -> Result<()> {
    let parent = window.hwnd()?.0 as isize;
    tauri::async_runtime::spawn_blocking(move || security::edit_key(parent))
        .await
        .map_err(|_| AppError::State)?
}
#[tauri::command]
pub fn cancel_probe(probe: tauri::State<Probe>) -> Result<()> {
    let mut slot = probe.0.lock().map_err(|_| AppError::State)?;
    if let Some(tx) = slot.as_mut() {
        let _ = tx.send(true);
    }
    Ok(())
}
#[tauri::command]
pub async fn test_cloud(
    config: Config,
    probe: tauri::State<'_, Probe>,
    state: tauri::State<'_, AppState>,
) -> Result<()> {
    let phrases = state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .phrases(&config.target_language)?;
    let (tx, mut rx) = watch::channel(false);
    {
        let mut slot = probe.0.lock().map_err(|_| AppError::State)?;
        if slot.is_some() {
            return Err(qwen::fail("已有验证正在进行"));
        }
        *slot = Some(tx);
    }
    let result = tokio::select! {_=rx.changed()=>Err(qwen::fail("已取消连接验证")), result=tokio::time::timeout(Duration::from_secs(20),async {let mut ws=qwen::configured(&config,&phrases,|_|{}).await?;qwen::finish(&mut ws,|_|{}).await})=>result.unwrap_or_else(|_|Err(qwen::fail("连接验证超时")))};
    *probe.0.lock().map_err(|_| AppError::State)? = None;
    result
}
