mod audio;
mod commands;
mod core;
mod database;
mod history;
mod live;
mod power;
mod qwen;
mod security;
mod session;
mod shortcuts;
mod subtitles;
mod typing;
use core::state::{AppState, OverlaySettings, Shortcuts, Snapshot};
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

fn show_main(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}
fn broadcast(app: &tauri::AppHandle) {
    if let Ok(state) = app.state::<AppState>().snapshot.lock() {
        for label in ["main", "overlay"] {
            if let Err(e) = app.emit_to(label, "desktop-state", &*state) {
                tracing::warn!(error=%e, "state event delivery failed");
            }
        }
    }
}
fn notify(app: &tauri::AppHandle, message: &str) {
    if let Ok(mut state) = app.state::<AppState>().snapshot.lock() {
        state.notice = message.into();
    }
    broadcast(app);
}
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, key, event| {
                    if event.state == ShortcutState::Pressed {
                        shortcuts::handle(app, key);
                    }
                })
                .build(),
        )
        .manage(live::Live::default())
        .manage(typing::Typing::default())
        .manage(commands::cloud::Probe::default())
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            typing::typing_settings,
            typing::save_typing,
            typing::test_typing,
            typing::open_composer,
            typing::finish_composer,
            typing::translate_draft,
            typing::cancel_typing,
            live::playback_devices,
            live::audio_options,
            live::edit_audio,
            live::consent_status,
            live::save_audio,
            live::session_limits,
            live::save_session_limits,
            live::display_action,
            live::live_action,
            live::mute_microphone,
            history::glossary,
            history::save_glossary,
            history::history_enabled,
            history::set_history,
            history::history_list,
            history::history_detail,
            history::delete_history,
            history::export_history,
            commands::update_overlay,
            commands::save_shortcuts,
            commands::save_theme,
            commands::cloud::cloud_settings,
            commands::cloud::save_cloud,
            commands::cloud::edit_cloud_key,
            commands::cloud::test_cloud,
            commands::cloud::cancel_probe
        ])
        .setup(|app| {
            let log_dir = app.path().app_log_dir()?;
            std::fs::create_dir_all(&log_dir)?;
            let log = tracing_appender::rolling::Builder::new()
                .rotation(tracing_appender::rolling::Rotation::DAILY)
                .filename_prefix("linguadesk")
                .max_log_files(7)
                .build(log_dir)?;
            let (writer, guard) = tracing_appender::non_blocking(log);
            app.manage(guard);
            tracing_subscriber::fmt()
                .with_ansi(false)
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_new("linguadesk_lib=info")
                        .unwrap_or_else(|_| "info".into()),
                )
                .with_writer(writer)
                .init();
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let (db, recovered) = database::Database::open(&dir.join("linguadesk.sqlite"))?;
            let mut overlay = db
                .get::<OverlaySettings>("overlay")?
                .filter(|s| s.validate().is_ok())
                .unwrap_or_default();
            overlay.visible = false; // Always start hidden; restore appearance and lock preference only.
            let shortcuts = db
                .get::<Shortcuts>("shortcuts")?
                .filter(|s| shortcuts::parse(s).is_ok())
                .unwrap_or_default();
            let theme = db
                .get::<String>("theme")?
                .filter(|s| ["system", "light", "dark"].contains(&s.as_str()))
                .unwrap_or("system".into());
            let snapshot = Snapshot {
                live: Default::default(),
                overlay: overlay.clone(),
                shortcuts: shortcuts.clone(),
                theme,
                notice: if recovered {
                    "设置数据库已损坏，原文件已保留并创建新数据库".into()
                } else {
                    String::new()
                },
            };
            app.manage(AppState {
                db: std::sync::Mutex::new(db),
                snapshot: std::sync::Mutex::new(snapshot),
            });
            power::register(app.handle())?;
            tauri::WebviewWindowBuilder::new(
                app,
                "overlay",
                tauri::WebviewUrl::App("index.html?window=overlay".into()),
            )
            .title("LinguaDesk Subtitles")
            .inner_size(760.0, 180.0)
            .min_inner_size(360.0, 100.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .focusable(false)
            .visible(false)
            .resizable(!overlay.locked)
            .build()?
            .set_ignore_cursor_events(overlay.locked)?;
            let conflicts = shortcuts::replace(app.handle(), &shortcuts, &shortcuts)?;
            if !conflicts.is_empty() {
                notify(app.handle(), &conflicts);
            }
            use tauri::menu::{Menu, MenuItem};
            let open = MenuItem::with_id(app, "open", "打开 LinguaDesk", true, None::<&str>)?;
            let composer = MenuItem::with_id(app, "composer", "打字翻译", true, None::<&str>)?;
            let translation =
                MenuItem::with_id(app, "start", "开始 / 继续翻译", true, None::<&str>)?;
            let pause = MenuItem::with_id(app, "pause", "暂停翻译", true, None::<&str>)?;
            let stop = MenuItem::with_id(app, "stop", "停止翻译", true, None::<&str>)?;
            let show = MenuItem::with_id(app, "overlay", "显示 / 隐藏字幕", true, None::<&str>)?;
            let lock = MenuItem::with_id(
                app,
                "lock",
                "锁定 / 解锁字幕（鼠标穿透）",
                true,
                None::<&str>,
            )?;
            let exit = MenuItem::with_id(app, "exit", "退出 LinguaDesk", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &open,
                    &composer,
                    &translation,
                    &pause,
                    &stop,
                    &show,
                    &lock,
                    &exit,
                ],
            )?;
            let icon = app.default_window_icon().expect("application icon").clone();
            tauri::tray::TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .tooltip("LinguaDesk · 未连接")
                .menu(&menu)
                .show_menu_on_left_click(true)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_main(app),
                    "composer" => typing::toggle(app, false),
                    action @ ("start" | "pause" | "stop") => {
                        if let Err(e) = live::act(app, action, None) {
                            notify(app, &e.to_string());
                            show_main(app);
                        }
                    }
                    "exit" => {
                        typing::dismiss(app);
                        let _ = app.global_shortcut().unregister_all();
                        let _ = live::act(app, "exit", None);
                    }
                    "overlay" | "lock" => {
                        let state = app.state::<AppState>();
                        let snapshot = state.snapshot.lock().map(|s| s.clone());
                        if let Ok(s) = snapshot {
                            let mut o = s.overlay;
                            if event.id.as_ref() == "overlay" {
                                o.visible = !o.visible;
                            } else {
                                o.locked = !o.locked;
                            }
                            if let Err(e) = commands::apply_overlay(app, o) {
                                notify(app, &e.to_string());
                            }
                        }
                    }
                    _ => {}
                })
                .build(app)?;
            tracing::info!("Desktop ready");
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if let Err(e) = window.hide() {
                        tracing::error!(error=%e,"hide main window failed");
                    }
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("LinguaDesk initialization failed");
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            app.state::<power::PowerSubscription>().close();
            let _ = app.global_shortcut().unregister_all();
            tracing::info!("desktop shutdown");
        }
    });
}
