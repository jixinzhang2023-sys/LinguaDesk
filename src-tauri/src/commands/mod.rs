use crate::core::{
    error::{AppError, Result},
    state::{AppState, OverlaySettings, Shortcuts, Snapshot},
};
use tauri::{AppHandle, Manager};
#[tauri::command]
pub fn get_state(state: tauri::State<'_, AppState>) -> Result<Snapshot> {
    Ok(state.snapshot.lock().map_err(|_| AppError::State)?.clone())
}
pub fn apply_overlay(app: &AppHandle, overlay: OverlaySettings) -> Result<()> {
    overlay.validate()?;
    let state = app.state::<AppState>();
    let mut current = state.snapshot.lock().map_err(|_| AppError::State)?;
    let window = app.get_webview_window("overlay").ok_or(AppError::Window)?;
    let old = current.overlay.clone();
    let apply = |s: &OverlaySettings| -> Result<()> {
        window.set_ignore_cursor_events(s.locked)?;
        window.set_resizable(!s.locked)?;
        if s.visible {
            window.show()?;
        } else {
            window.hide()?;
        }
        Ok(())
    };
    if let Err(e) = apply(&overlay).and_then(|_| {
        state
            .db
            .lock()
            .map_err(|_| AppError::State)?
            .set("overlay", &overlay)
    }) {
        let _ = apply(&old);
        return Err(e);
    }
    current.overlay = overlay;
    drop(current);
    crate::broadcast(app);
    Ok(())
}
#[tauri::command]
pub fn update_overlay(app: AppHandle, overlay: OverlaySettings) -> Result<()> {
    apply_overlay(&app, overlay)
}
#[tauri::command]
pub fn save_shortcuts(app: AppHandle, shortcuts: Shortcuts) -> Result<()> {
    let state = app.state::<AppState>();
    let mut current = state.snapshot.lock().map_err(|_| AppError::State)?;
    let notice = crate::shortcuts::replace(&app, &current.shortcuts, &shortcuts)?;
    if let Err(e) = state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .set("shortcuts", &shortcuts)
    {
        let _ = crate::shortcuts::replace(&app, &shortcuts, &current.shortcuts);
        return Err(e);
    }
    current.shortcuts = shortcuts;
    current.notice = notice;
    drop(current);
    crate::broadcast(&app);
    Ok(())
}
#[tauri::command]
pub fn save_theme(app: AppHandle, theme: String) -> Result<()> {
    if !["system", "light", "dark"].contains(&theme.as_str()) {
        return Err(AppError::Validation("主题无效".into()));
    }
    let state = app.state::<AppState>();
    let mut current = state.snapshot.lock().map_err(|_| AppError::State)?;
    state
        .db
        .lock()
        .map_err(|_| AppError::State)?
        .set("theme", &theme)?;
    current.theme = theme;
    drop(current);
    crate::broadcast(&app);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlay_rejects_invalid_values() {
        let mut o = OverlaySettings::default();
        assert!(o.validate().is_ok());
        o.opacity = f64::NAN;
        assert!(o.validate().is_err());
        o.opacity = 0.85;
        o.font_size = 0;
        assert!(o.validate().is_err());
    }
}
pub mod cloud;
