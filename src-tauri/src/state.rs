use std::sync::Arc;

use serde::Serialize;

use bitchord_core::{CoreError, PlayerEngine};

/// Shared application state managed by Tauri.
pub struct AppState {
    pub engine: Arc<PlayerEngine>,
}

/// Serializable IPC error boundary mapped from `bitchord_core::CoreError`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IpcError {
    pub code: String,
    pub message: String,
}

impl From<CoreError> for IpcError {
    fn from(err: CoreError) -> Self {
        Self {
            code: err.code().to_string(),
            message: err.to_string(),
        }
    }
}
