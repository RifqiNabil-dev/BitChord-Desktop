use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::Serialize;

use bitchord_core::addons::redact_sensitive_urls;
use bitchord_core::apple_music::AppleMusicClient;
use bitchord_core::listen_together::ListenTogetherManager;
use bitchord_core::{CoreError, PlayerEngine};

/// Shared application state managed by Tauri.
pub struct AppState {
    pub engine: Arc<PlayerEngine>,
    pub listen_together: Arc<ListenTogetherManager>,
    pub apple_music: AppleMusicClient,
    /// Cross-surface liked/favorite state shared by Main Window, Miniplayer, and Taskbar Toolbar.
    pub favorites: Arc<crate::favorites::FavoriteTracker>,
    /// Native Windows Taskbar Thumbnail Toolbar (`ITaskbarList3`) attached to the `"main"` HWND.
    #[cfg(target_os = "windows")]
    pub taskbar: Option<Arc<crate::taskbar::TaskbarToolbar>>,
    /// `true` while the `"main"` window is active (including normal taskbar minimize so
    /// Taskbar live preview stays alive); `false` only while hidden in the System Tray.
    pub main_visible: Arc<AtomicBool>,
    /// `true` while the Phase 2 `"miniplayer"` window is open and receiving player events.
    pub miniplayer_open: Arc<AtomicBool>,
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
        let code = err.code().to_string();
        let redacted_raw = redact_sensitive_urls(&err.to_string());
        tracing::error!(code = %code, error = %redacted_raw, "IPC command failed");

        let message = match err {
            CoreError::Storage(_) => "Local database operation failed.".to_string(),
            CoreError::Network(_) => {
                "Network request failed. Check your connection or endpoint URL.".to_string()
            }
            CoreError::InvalidInput(_) | CoreError::LosslessUnavailable(_) => err.to_string(),
            _ => redacted_raw,
        };

        Self { code, message }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_error_sanitizes_storage_and_redacts_addon_urls() {
        let dir_path = std::env::temp_dir();
        let storage_err = match bitchord_core::storage::Database::open(&dir_path) {
            Err(err) => err,
            Ok(_) => panic!("opening a directory as SQLite file should fail with storage error"),
        };
        let ipc_storage = IpcError::from(storage_err);
        assert_eq!(ipc_storage.code, "STORAGE_ERROR");
        assert_eq!(ipc_storage.message, "Local database operation failed.");
        assert!(!ipc_storage.message.contains(&dir_path.to_string_lossy().to_string()));

        let addon_err = CoreError::Addon(
            "Upstream failed at https://addon.example.com/private-token-99/stream/123?api_key=secret".to_string(),
        );
        let ipc_addon = IpcError::from(addon_err);
        assert_eq!(ipc_addon.code, "ADDON_ERROR");
        assert!(!ipc_addon.message.contains("private-token-99"));
        assert!(!ipc_addon.message.contains("api_key=secret"));
        assert!(ipc_addon.message.contains("https://addon.example.com/<redacted>"));

        let invalid_input = IpcError::from(CoreError::InvalidInput("Room code must look like BC-XXXX".to_string()));
        assert_eq!(invalid_input.code, "INVALID_INPUT");
        assert_eq!(invalid_input.message, "Invalid input: Room code must look like BC-XXXX");

        let lossless = IpcError::from(CoreError::LosslessUnavailable("No lossless match".to_string()));
        assert_eq!(lossless.code, "LOSSLESS_UNAVAILABLE");
        assert_eq!(lossless.message, "No lossless match");
    }
}
