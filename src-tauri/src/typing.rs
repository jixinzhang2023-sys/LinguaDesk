use crate::{
    core::{
        error::{AppError, Result},
        state::AppState,
    },
    database::Database,
    qwen::{fail, mt, Config, LANGUAGES},
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State, WindowEvent};
use tokio::sync::oneshot;

const PREFS: &str = "typing_preferences_v1";
mod paste;

fn default_keep() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Preferences {
    target: String,
    delay_ms: u32,
    consent_host: Option<String>,
    #[serde(default = "default_keep")]
    keep_draft: bool,
    #[serde(default)]
    auto_paste: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            target: "en".into(),
            delay_ms: 1200,
            consent_host: None,
            keep_draft: true,
            auto_paste: false,
        }
    }
}
impl Preferences {
    fn valid(&self) -> bool {
        LANGUAGES.contains(&self.target.as_str())
            && (500..=3000).contains(&self.delay_ms)
            && self.delay_ms.is_multiple_of(100)
    }
    fn allowed(&self, c: &Config) -> bool {
        self.valid()
            && c.validate_workspace().is_ok()
            && self.consent_host.as_deref() == Some(&c.host)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    keep_draft: bool,
    auto_paste: bool,
    paste_ready: bool,
    target: String,
    delay_ms: u32,
    host: String,
    allowed: bool,
    has_key: bool,
    theme: String,
}
fn read(db: &Database) -> Result<(Preferences, Config)> {
    let prefs = db
        .get::<Preferences>(PREFS)?
        .filter(Preferences::valid)
        .unwrap_or_default();
    Ok((prefs, db.get("qwen_config")?.unwrap_or_default()))
}
fn authorized(state: &AppState, host: &str) -> Result<Config> {
    let db = state.db.lock().map_err(|_| AppError::State)?;
    let (prefs, c) = read(&db)?;
    if c.host != host || !prefs.allowed(&c) {
        return Err(fail("请在主窗口的打字翻译页确认当前工作空间的文字处理授权"));
    }
    Ok(c)
}
#[tauri::command]
pub fn typing_settings(state: State<AppState>, service: State<Typing>) -> Result<Settings> {
    let db = state.db.lock().map_err(|_| AppError::State)?;
    let (prefs, c) = read(&db)?;
    let theme = db.get("theme")?.unwrap_or_else(|| "system".into());
    drop(db);
    let allowed = prefs.allowed(&c);
    Ok(Settings {
        keep_draft: prefs.keep_draft,
        auto_paste: prefs.auto_paste,
        paste_ready: service
            .0
            .lock()
            .map_err(|_| AppError::State)?
            .destination
            .is_some(),
        target: prefs.target,
        delay_ms: prefs.delay_ms,
        host: c.host,
        allowed,
        theme,
        has_key: crate::security::read_key().is_ok(),
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Options {
    target: String,
    delay_ms: u32,
    host: String,
    allowed: bool,
    keep_draft: bool,
    auto_paste: bool,
}
#[tauri::command]
pub fn save_typing(app: AppHandle, state: State<AppState>, options: Options) -> Result<()> {
    let Options {
        target,
        delay_ms,
        host,
        allowed,
        keep_draft,
        auto_paste,
    } = options;
    let db = state.db.lock().map_err(|_| AppError::State)?;
    let (previous, current) = read(&db)?;
    if current.host != host {
        return Err(fail("工作空间已变更，请重新进入打字翻译页"));
    }
    if allowed {
        current.validate_workspace()?;
    }
    let prefs = Preferences {
        target,
        delay_ms,
        consent_host: allowed.then_some(host),
        keep_draft,
        auto_paste,
    };
    if !prefs.valid() {
        return Err(fail("目标语言或停顿时长无效"));
    }
    db.set(PREFS, &prefs)?;
    drop(db);
    // A retained editor keeps its original language and delay until the next session.
    if !keep_draft || !previous.keep_draft || previous.consent_host != prefs.consent_host {
        dismiss(&app);
    } else if let Ok(mut session) = app.state::<Typing>().0.lock() {
        session.forget_destination();
    }
    Ok(())
}

#[tauri::command]
pub async fn test_typing(state: State<'_, AppState>, host: String) -> Result<mt::Translation> {
    let c = authorized(&state, &host)?;
    mt::translate(&c, "明天见。", "en").await
}

// No drafts in Snapshot, SQLite or event broadcasts. Dropping a sender stops its HTTP future.
#[derive(Default)]
struct Session {
    id: u64,
    open: bool,
    creating: bool,
    latest: u64,
    pending: Option<oneshot::Sender<()>>,
    destination: Option<paste::Target>,
    translated: Option<String>,
}
impl Session {
    fn toggle_creation(&mut self) -> Option<u64> {
        if self.creating {
            self.open = !self.open;
            self.forget_destination();
            return None;
        }
        if self.open {
            return None;
        }
        let id = self.start();
        self.creating = true;
        Some(id)
    }
    fn current(&self, id: u64) -> bool {
        self.open && self.id == id
    }
    fn start(&mut self) -> u64 {
        *self = Self {
            id: self.id + 1,
            open: true,
            ..Self::default()
        };
        self.id
    }
    fn close(&mut self, id: u64) {
        if self.id == id {
            self.forget_destination();
            self.open = false;
            self.pending = None;
        }
    }
    fn forget_destination(&mut self) {
        self.destination = None;
        self.translated = None;
    }
    fn invalidate(&mut self, id: u64, rev: u64) {
        if self.id == id && rev >= self.latest {
            self.translated = None;
            self.latest = rev;
            self.pending = None;
        }
    }
    fn begin(&mut self, id: u64, rev: u64) -> Result<oneshot::Receiver<()>> {
        if !self.current(id) || rev <= self.latest {
            return Err(fail("翻译已取消"));
        }
        let (tx, rx) = oneshot::channel();
        self.translated = None;
        self.latest = rev;
        self.pending = Some(tx);
        Ok(rx)
    }
}
#[derive(Default)]
pub struct Typing(Mutex<Session>);
#[tauri::command]
pub fn cancel_typing(service: State<Typing>, id: u64, rev: u64) -> Result<()> {
    service
        .0
        .lock()
        .map_err(|_| AppError::State)?
        .invalidate(id, rev);
    Ok(())
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    id: u64,
    rev: u64,
    host: String,
    source: String,
    target: String,
}
#[tauri::command]
pub async fn translate_draft(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    service: State<'_, Typing>,
    draft: Draft,
) -> Result<mt::Translation> {
    let Draft {
        id,
        rev,
        host,
        source,
        target,
    } = draft;
    if window.label() != "composer" || !foreground(&window) {
        return Err(fail("输入窗已失去焦点"));
    }
    let stop = service
        .0
        .lock()
        .map_err(|_| AppError::State)?
        .begin(id, rev)?;
    let c = authorized(&state, &host)?;
    // Settings may have waited on the database while focus moved elsewhere.
    if !foreground(&window) {
        return Err(fail("输入窗已失去焦点"));
    }
    let result = tokio::select! {
        biased;
        _=stop => Err(fail("翻译已取消")),
        result=mt::translate(&c,&source,&target)=>result
    }?;
    let mut session = service.0.lock().map_err(|_| AppError::State)?;
    if !session.current(id) || session.latest != rev || session.pending.take().is_none() {
        return Err(fail("翻译已取消"));
    }
    if session.destination.is_some() {
        session.translated = Some(result.text.clone());
    }
    Ok(result)
}
// WebView2 can move keyboard focus between native child windows.
// Compare only our own top-level HWND, never inspect another application's text.
fn foreground(window: &tauri::WebviewWindow) -> bool {
    window.hwnd().is_ok_and(|h| {
        h.0 == unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }
    })
}
pub fn dismiss(app: &AppHandle) {
    if let Some(service) = app.try_state::<Typing>() {
        if let Ok(mut session) = service.0.lock() {
            let id = session.id;
            session.close(id);
        }
    }
    if let Some(window) = app.get_webview_window("composer") {
        let _ = window.destroy();
    }
}
// No caller-supplied HWND or text. Only a copied, current translation can be inserted.
#[tauri::command]
pub async fn finish_composer(
    window: tauri::WebviewWindow,
    service: State<'_, Typing>,
    id: u64,
    rev: Option<u64>,
    paste: bool,
) -> Result<()> {
    if window.label() != "composer" {
        return Err(AppError::Window);
    }
    let focused = foreground(&window);
    let paste = {
        let mut s = service.0.lock().map_err(|_| AppError::State)?;
        if !s.current(id) || rev.is_some_and(|r| r != s.latest || !focused) {
            return Err(fail("输入窗或译文已变化"));
        }
        let insert = rev
            .filter(|_| paste)
            .and_then(|_| s.destination.take().zip(s.translated.take()));
        s.close(id);
        insert
    };
    if let Some((destination, text)) = paste {
        if !foreground(&window) || !destination.insert(&text) {
            crate::notify(
                window.app_handle(),
                "译文已复制，未确认自动粘贴，请检查原输入框。",
            );
        }
    }
    window.destroy()?;
    Ok(())
}

pub fn toggle(app: &AppHandle, shortcut: bool) {
    let origin = shortcut.then(paste::foreground_handle);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = switch(&app, origin) {
            crate::notify(&app, &e.to_string());
            crate::show_main(&app);
        }
    });
}
#[tauri::command]
pub async fn open_composer(app: AppHandle) -> Result<()> {
    tauri::async_runtime::spawn_blocking(move || switch(&app, None))
        .await
        .map_err(|_| AppError::State)?
}
fn switch(app: &AppHandle, origin: Option<usize>) -> Result<()> {
    if let Some(window) = app.get_webview_window("composer") {
        if foreground(&window) {
            window.close()?;
        } else {
            window.show()?;
            window.set_focus()?;
        }
        return Ok(());
    }
    let state = app.state::<AppState>();
    let (prefs, config) = {
        let db = state.db.lock().map_err(|_| AppError::State)?;
        read(&db)?
    };
    let destination = if prefs.auto_paste && prefs.allowed(&config) {
        origin.and_then(paste::Target::capture)
    } else {
        None
    };
    let service = app.state::<Typing>();
    let id = {
        let mut s = service.0.lock().map_err(|_| AppError::State)?;
        let Some(id) = s.toggle_creation() else {
            return Ok(());
        };
        s.destination = destination;
        id
    };
    let url = format!("index.html?window=composer&id={id}");
    let built =
        tauri::WebviewWindowBuilder::new(app, "composer", tauri::WebviewUrl::App(url.into()))
            .title("LinguaDesk · 打字翻译")
            .inner_size(500., 310.)
            .min_inner_size(420., 270.)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .minimizable(false)
            .maximizable(false)
            .center()
            .visible(false)
            .build();
    let window = match built {
        Ok(w) => w,
        Err(e) => {
            let mut s = service.0.lock().map_err(|_| AppError::State)?;
            s.creating = false;
            s.close(id);
            return Err(e.into());
        }
    };
    let handle = app.clone();
    window.on_window_event(move |event| {
        if !matches!(
            event,
            WindowEvent::Focused(_) | WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed
        ) {
            return;
        }
        let Some(w) = handle.get_webview_window("composer") else {
            if matches!(event, WindowEvent::Destroyed) {
                if let Ok(mut s) = handle.state::<Typing>().0.lock() {
                    s.close(id);
                }
            }
            return;
        };
        match event {
            WindowEvent::Focused(false) if !foreground(&w) => {
                let service = handle.state::<Typing>();
                let Ok(mut s) = service.0.lock() else { return };
                if !s.current(id) {
                    return;
                }
                s.forget_destination();
                if !prefs.keep_draft {
                    s.close(id);
                }
                drop(s);
                if prefs.keep_draft {
                    let _ = w.set_always_on_top(false);
                } else {
                    let _ = w.destroy();
                }
            }
            WindowEvent::Focused(true) if prefs.keep_draft => {
                let _ = w.set_always_on_top(true);
            }
            WindowEvent::CloseRequested { api, .. } if prefs.keep_draft => {
                api.prevent_close();
                if let Ok(mut s) = handle.state::<Typing>().0.lock() {
                    if s.current(id) {
                        s.forget_destination();
                    }
                }
                let _ = w.hide();
            }
            WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed => {
                if let Ok(mut s) = handle.state::<Typing>().0.lock() {
                    s.close(id);
                }
            }
            _ => {}
        }
    });
    let show = {
        let mut s = service.0.lock().map_err(|_| AppError::State)?;
        s.creating = false;
        s.current(id)
    };
    if !show {
        service.0.lock().map_err(|_| AppError::State)?.close(id);
        window.destroy()?;
        return Ok(());
    }
    if let Err(e) = window.show().and_then(|_| window.set_focus()) {
        service.0.lock().map_err(|_| AppError::State)?.close(id);
        let _ = window.destroy();
        return Err(e.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upgrade_retains_language_delay_and_consent_without_enabling_paste() {
        let mut prefs: Preferences =
            serde_json::from_str(r#"{"target":"ja","delayMs":900,"consentHost":"existing"}"#)
                .unwrap();
        assert!(prefs.keep_draft && !prefs.auto_paste);
        assert_eq!(prefs.target, "ja");
        assert_eq!(prefs.delay_ms, 900);
        assert_eq!(prefs.consent_host.as_deref(), Some("existing"));
        prefs.keep_draft = false;
        prefs.auto_paste = true;
        let restored: Preferences =
            serde_json::from_value(serde_json::to_value(prefs).unwrap()).unwrap();
        assert!(!restored.keep_draft && restored.auto_paste);
    }
    #[test]
    fn consent_bound_to_valid_workspace_and_preferences() {
        let mut c = Config {
            region: "cn-beijing".into(),
            host: "test.cn-beijing.maas.aliyuncs.com".into(),
            ..Default::default()
        };
        let mut p = Preferences::default();
        assert!(!p.allowed(&c));
        p.consent_host = Some(c.host.clone());
        assert!(p.allowed(&c));
        c.host = "other.cn-beijing.maas.aliyuncs.com".into();
        assert!(!p.allowed(&c));
        for delay in [0, 499, 501, 3001] {
            p.delay_ms = delay;
            assert!(!p.valid());
        }
    }
    #[test]
    fn toggles_during_creation_do_not_spawn_another_webview() {
        let mut s = Session::default();
        let id = s.toggle_creation().unwrap();
        assert!(s.toggle_creation().is_none());
        assert!(!s.current(id));
        assert!(s.toggle_creation().is_none());
        assert!(s.current(id));
        s.close(id);
        assert!(!s.current(id));
    }
    #[test]
    fn repeated_dismissals_cancel_pending_and_isolate_reopened_windows() {
        let mut s = Session::default();
        for _ in 0..1000 {
            let id = s.start();
            let mut rx = s.begin(id, 1).unwrap();
            s.close(id - 1);
            s.invalidate(id - 1, u64::MAX);
            assert!(s.current(id));
            assert!(matches!(
                rx.try_recv(),
                Err(oneshot::error::TryRecvError::Empty)
            ));
            s.close(id);
            assert!(!s.current(id));
            assert!(matches!(
                rx.try_recv(),
                Err(oneshot::error::TryRecvError::Closed)
            ));
            assert!(s.begin(id, 2).is_err());
        }
    }
    #[test]
    fn cancel_is_ordered_across_windows_and_requests() {
        let mut s = Session::default();
        let id = s.start();
        let mut a = s.begin(id, 1).unwrap();
        let mut b = s.begin(id, 2).unwrap();
        assert!(matches!(
            a.try_recv(),
            Err(oneshot::error::TryRecvError::Closed)
        ));
        s.invalidate(id, 1);
        assert!(matches!(
            b.try_recv(),
            Err(oneshot::error::TryRecvError::Empty)
        ));
        s.invalidate(id, 3);
        assert!(s.begin(id, 3).is_err());
        s.close(id);
        assert!(s.begin(id, 4).is_err());
        let fresh = s.start();
        s.close(id);
        assert!(s.begin(id, 9).is_err());
        assert!(s.begin(fresh, 1).is_ok());
    }
}
