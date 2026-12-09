#![cfg(target_os = "windows")]

use bitchord_core::models::PlaybackStatus;
use windows::Media::MediaPlaybackStatus;

/// Maps core `PlaybackStatus` into Windows SMTC `MediaPlaybackStatus`.
pub fn to_smtc_status(status: PlaybackStatus) -> MediaPlaybackStatus {
    match status {
        PlaybackStatus::Playing => MediaPlaybackStatus::Playing,
        PlaybackStatus::Paused => MediaPlaybackStatus::Paused,
        PlaybackStatus::Buffering => MediaPlaybackStatus::Changing,
        PlaybackStatus::Stopped => MediaPlaybackStatus::Stopped,
    }
}

/// Placeholder for initializing `SystemMediaTransportControls` on the main HWND
/// during the audio playback integration phase.
pub fn init_smtc_stub() {
    tracing::debug!("Windows SMTC adapter module compiled and ready");
}
