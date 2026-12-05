use crate::core::{
    error::{AppError, Result},
    state::Shortcuts,
};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
pub fn parse(settings: &Shortcuts) -> Result<Vec<Shortcut>> {
    let mut parsed = Vec::new();
    for value in settings.values() {
        let shortcut: Shortcut = value
            .parse()
            .map_err(|_| AppError::Validation(format!("快捷键格式无效：{value}")))?;
        if parsed.contains(&shortcut) {
            return Err(AppError::Validation("快捷键不能重复".into()));
        }
        parsed.push(shortcut);
    }
    Ok(parsed)
}
pub fn replace(app: &AppHandle, old: &Shortcuts, new: &Shortcuts) -> Result<()> {
    let old_keys = parse(old)?;
    let new_keys = parse(new)?;
    let mut added = Vec::new();
    for key in &new_keys {
        if old_keys.contains(key) && app.global_shortcut().is_registered(*key) {
            continue;
        }
        if app.global_shortcut().register(*key).is_err() {
            for rollback in added {
                let _ = app.global_shortcut().unregister(rollback);
            }
            return Err(AppError::Shortcut(
                "快捷键被其他程序占用，原配置已保留".into(),
            ));
        }
        added.push(*key);
    }
    for key in old_keys {
        if !new_keys.contains(&key) {
            app.global_shortcut()
                .unregister(key)
                .map_err(|_| AppError::Shortcut("旧快捷键注销失败".into()))?;
        }
    }
    Ok(())
}
pub fn handle(app: &AppHandle, shortcut: &Shortcut) {
    let state = app.state::<crate::core::state::AppState>();
    let Ok(snapshot) = state.snapshot.lock().map(|s| s.clone()) else {
        return;
    };
    let Ok(keys) = parse(&snapshot.shortcuts) else {
        return;
    };
    if let Some(index) = keys.iter().position(|k| k == shortcut) {
        match index {
            0 => {
                if let Err(e) = crate::live::act(app, "toggle", false) {
                    crate::notify(app, &e.to_string());
                    crate::show_main(app);
                }
            }
            1 | 2 => {
                let mut overlay = snapshot.overlay;
                if index == 1 {
                    overlay.visible = !overlay.visible;
                } else {
                    overlay.locked = !overlay.locked;
                }
                if let Err(e) = crate::commands::apply_overlay(app, overlay) {
                    crate::notify(app, &e.to_string());
                }
            }
            4 => {
                if let Err(e) = crate::live::act(app, "pause_resume", false) {
                    crate::notify(app, &e.to_string());
                }
            }
            _ => crate::show_main(app),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_are_valid_and_duplicates_rejected() {
        let mut s = Shortcuts::default();
        assert_eq!(parse(&s).unwrap().len(), 4);
        s.pause = "Control+Shift+P".into();
        assert_eq!(parse(&s).unwrap().len(), 5);
        s.pause = s.toggle.clone();
        assert!(parse(&s).is_err());
        s.pause.clear();
        s.lock = s.overlay.clone();
        assert!(parse(&s).is_err());
        s.lock = "NotAKey".into();
        assert!(parse(&s).is_err());
    }
}
