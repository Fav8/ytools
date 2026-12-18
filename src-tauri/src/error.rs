//! Error type shared by every Tauri command.
//!
//! The frontend receives `{ code, message, details }`: `code` selects the translated message
//! shown to the user, `details` (raw stderr, paths...) goes in an expandable "Details" box.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidUrl,
    LoginRequired,
    AgeRestricted,
    PrivateVideo,
    GeoBlocked,
    BotCheck,
    Unavailable,
    Network,
    NoSubtitles,
    ToolMissing,
    Unsupported,
    DownloadFailed,
    ChecksumMismatch,
    ToolFailed,
    Cancelled,
    /// Another job of the same kind is running.
    Busy,
    Io,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct AppError {
    pub code: ErrorCode,
    pub message: String,
    pub details: Option<String>,
}

impl AppError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), details: None }
    }

    pub fn with_details(mut self, details: impl Into<String>) -> Self {
        let d = details.into();
        self.details = (!d.trim().is_empty()).then_some(d);
        self
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        Self::new(ErrorCode::Io, e.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_for_the_frontend() {
        let e = AppError::new(ErrorCode::BotCheck, "blocked").with_details("stderr here");
        assert_eq!(
            serde_json::to_value(&e).unwrap(),
            serde_json::json!({"code": "bot_check", "message": "blocked", "details": "stderr here"})
        );
    }

    #[test]
    fn blank_details_are_dropped() {
        assert_eq!(AppError::internal("x").with_details("  \n").details, None);
    }
}
