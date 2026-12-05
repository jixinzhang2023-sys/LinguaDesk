use crate::database::Database;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySettings {
    pub visible: bool,
    pub locked: bool,
    pub opacity: f64,
    pub font_size: u16,
    pub font_family: String,
    pub line_height: f64,
    pub mode: String,
}
impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            visible: false,
            locked: false,
            opacity: 0.85,
            font_size: 26,
            font_family: "Segoe UI".into(),
            line_height: 1.5,
            mode: "bilingual".into(),
        }
    }
}
impl OverlaySettings {
    pub fn validate(&self) -> crate::core::error::Result<()> {
        if !self.opacity.is_finite()
            || !(0.2..=1.0).contains(&self.opacity)
            || !(16..=48).contains(&self.font_size)
            || !["Segoe UI", "Microsoft YaHei", "Arial"].contains(&self.font_family.as_str())
            || !self.line_height.is_finite()
            || !(1.0..=2.0).contains(&self.line_height)
            || !["bilingual", "source", "translation"].contains(&self.mode.as_str())
        {
            return Err(crate::core::error::AppError::Validation(
                "字幕设置超出允许范围".into(),
            ));
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Shortcuts {
    pub toggle: String,
    pub overlay: String,
    pub lock: String,
    pub dashboard: String,
    #[serde(default)]
    pub pause: String,
}
impl Default for Shortcuts {
    fn default() -> Self {
        Self {
            toggle: "Alt+S".into(),
            overlay: "Alt+H".into(),
            lock: "Alt+L".into(),
            dashboard: "Alt+D".into(),
            pause: String::new(),
        }
    }
}
impl Shortcuts {
    pub fn values(&self) -> impl Iterator<Item = &str> {
        [&*self.toggle, &*self.overlay, &*self.lock, &*self.dashboard]
            .into_iter()
            .chain((!self.pause.is_empty()).then_some(self.pause.as_str()))
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub live: crate::live::View,
    pub overlay: OverlaySettings,
    pub shortcuts: Shortcuts,
    pub theme: String,
    pub notice: String,
}
pub struct AppState {
    pub db: Mutex<Database>,
    pub snapshot: Mutex<Snapshot>,
}
