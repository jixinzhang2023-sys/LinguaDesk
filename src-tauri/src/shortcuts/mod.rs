use crate::core::{
    error::{AppError, Result},
    state::Shortcuts,
};
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Toggle,
    Overlay,
    Lock,
    Dashboard,
    Pause,
    Typing,
}
pub fn parse(settings: &Shortcuts) -> Result<Vec<(Shortcut, Action)>> {
    let mut parsed = Vec::new();
    for (action, value) in [
        (Action::Toggle, &settings.toggle),
        (Action::Overlay, &settings.overlay),
        (Action::Lock, &settings.lock),
        (Action::Dashboard, &settings.dashboard),
        (Action::Pause, &settings.pause),
        (Action::Typing, &settings.typing),
    ] {
        if matches!(action, Action::Pause | Action::Typing) && value.is_empty() {
            continue;
        }
        let shortcut: Shortcut = value
            .parse()
            .map_err(|_| AppError::Validation(format!("快捷键格式无效：{value}")))?;
        if action == Action::Typing
            && (shortcut.mods.is_empty()
                || matches!(
                    shortcut.key,
                    tauri_plugin_global_shortcut::Code::Enter
                        | tauri_plugin_global_shortcut::Code::NumpadEnter
                ))
        {
            return Err(AppError::Validation(
                "打字翻译请使用带修饰键的组合，避免占用回车".into(),
            ));
        }
        if parsed.iter().any(|(key, _)| key == &shortcut) {
            return Err(AppError::Validation("快捷键不能重复".into()));
        }
        parsed.push((shortcut, action));
    }
    Ok(parsed)
}
pub fn replace(app: &AppHandle, old: &Shortcuts, new: &Shortcuts) -> Result<String> {
    let old_keys: Vec<_> = parse(old)?.into_iter().map(|(k, _)| k).collect();
    let new_keys: Vec<_> = parse(new)?.into_iter().map(|(k, _)| k).collect();
    let mut added = Vec::new();
    let mut conflicts = Vec::new();
    for key in &new_keys {
        if old_keys.contains(key) && app.global_shortcut().is_registered(*key) {
            continue;
        }
        if app.global_shortcut().register(*key).is_err() {
            // An existing, unavailable binding must not disable unrelated actions on startup.
            if old_keys.contains(key) {
                conflicts.push(key.to_string());
                continue;
            }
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
        if !new_keys.contains(&key) && app.global_shortcut().is_registered(key) {
            app.global_shortcut()
                .unregister(key)
                .map_err(|_| AppError::Shortcut("旧快捷键注销失败".into()))?;
        }
    }
    Ok(if conflicts.is_empty() {
        String::new()
    } else {
        format!("快捷键已被占用，以下组合未启用：{}", conflicts.join("、"))
    })
}
pub fn handle(app: &AppHandle, shortcut: &Shortcut) {
    let state = app.state::<crate::core::state::AppState>();
    let Ok(snapshot) = state.snapshot.lock().map(|s| s.clone()) else {
        return;
    };
    let Ok(keys) = parse(&snapshot.shortcuts) else {
        return;
    };
    if let Some((_, action)) = keys.into_iter().find(|(k, _)| k == shortcut) {
        match action {
            Action::Toggle => {
                if let Err(e) = crate::live::act(app, "toggle", None) {
                    crate::notify(app, &e.to_string());
                    crate::show_main(app);
                }
            }
            Action::Overlay | Action::Lock => {
                let mut overlay = snapshot.overlay;
                if action == Action::Overlay {
                    overlay.visible = !overlay.visible;
                } else {
                    overlay.locked = !overlay.locked;
                }
                if let Err(e) = crate::commands::apply_overlay(app, overlay) {
                    crate::notify(app, &e.to_string());
                }
            }
            Action::Pause => {
                if let Err(e) = crate::live::act(app, "pause_resume", None) {
                    crate::notify(app, &e.to_string());
                }
            }
            Action::Dashboard => crate::show_main(app),
            Action::Typing => crate::typing::toggle(app, true),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn typing_without_pause_does_not_change_action() {
        let mut s: Shortcuts = serde_json::from_str(
            r#"{"toggle":"Alt+S","overlay":"Alt+H","lock":"Alt+L","dashboard":"Alt+D"}"#,
        )
        .unwrap();
        assert!(s.typing.is_empty());
        s.typing = "Control+Shift+J".into();
        assert_eq!(parse(&s).unwrap()[4].1, Action::Typing);
        s.pause = "Control+Shift+P".into();
        assert_eq!(parse(&s).unwrap()[5].1, Action::Typing);
        for invalid in ["Alt+S", "J", "Control+Enter"] {
            s.typing = invalid.into();
            assert!(parse(&s).is_err());
        }
    }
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
