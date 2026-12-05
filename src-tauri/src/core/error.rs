use serde::Serialize;
#[derive(Debug, thiserror::Error, Serialize)]
#[serde(tag = "code", content = "message")]
pub enum AppError {
    #[error("{0}")]
    Network(String),
    #[error("会话达到上下文上限，正在开启新会话")]
    ContextLimit,
    #[error("默认音频设备已切换，正在恢复")]
    DeviceChanged,
    #[error("音频设备不可用，请检查连接后重新开始")]
    DeviceUnavailable,
    #[error("系统恢复或处理长时间停顿，请手动重新开始")]
    Suspended,
    #[error("{0}")]
    Validation(String),
    #[error("{0}")]
    Shortcut(String),
    #[error("设置存储失败，请查看诊断日志")]
    Storage,
    #[error("窗口操作失败，请查看诊断日志")]
    Window,
    #[error("内部状态不可用，请重启应用")]
    State,
}
impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        tracing::error!(kind = ?e.sqlite_error_code(), "database operation failed");
        Self::Storage
    }
}
impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        tracing::error!(error = %e, "window operation failed");
        Self::Window
    }
}
pub type Result<T> = std::result::Result<T, AppError>;
