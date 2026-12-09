#![cfg(target_os = "windows")]

use std::sync::Arc;

use bitchord_core::models::{PlaybackStatus, Track};
use bitchord_core::PlayerEngine;
use windows::core::{factory, HSTRING};
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;

/// Maps core `PlaybackStatus` into Windows SMTC `MediaPlaybackStatus`.
pub fn to_smtc_status(status: PlaybackStatus) -> MediaPlaybackStatus {
    match status {
        PlaybackStatus::Playing => MediaPlaybackStatus::Playing,
        PlaybackStatus::Paused => MediaPlaybackStatus::Paused,
        PlaybackStatus::Buffering => MediaPlaybackStatus::Changing,
        PlaybackStatus::Stopped => MediaPlaybackStatus::Stopped,
    }
}

/// Thin Windows SMTC adapter attached to the main Tauri window HWND.
pub struct SmtcController {
    controls: SystemMediaTransportControls,
}

impl SmtcController {
    /// Initializes Windows `SystemMediaTransportControls` for the given raw HWND and wires
    /// hardware media keys (Play, Pause, Next, Previous) directly to `PlayerEngine`.
    pub fn attach(hwnd_raw: isize, engine: Arc<PlayerEngine>) -> windows::core::Result<Self> {
        let interop: ISystemMediaTransportControlsInterop =
            factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?;
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let controls: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd)? };

        controls.SetIsEnabled(true)?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsNextEnabled(true)?;
        controls.SetIsPreviousEnabled(true)?;
        controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;

        let engine_for_keys = Arc::clone(&engine);
        let handler = TypedEventHandler::<
            SystemMediaTransportControls,
            SystemMediaTransportControlsButtonPressedEventArgs,
        >::new(move |_sender, args| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            let Ok(button) = args.Button() else {
                return Ok(());
            };
            match button {
                SystemMediaTransportControlsButton::Play => {
                    let _ = engine_for_keys.play();
                }
                SystemMediaTransportControlsButton::Pause => {
                    let _ = engine_for_keys.pause();
                }
                SystemMediaTransportControlsButton::Next => {
                    let eng = Arc::clone(&engine_for_keys);
                    tauri::async_runtime::spawn(async move {
                        if let Err(err) = eng.play_next_in_queue(true).await {
                            tracing::warn!(%err, "SMTC Next track failed");
                        }
                    });
                }
                SystemMediaTransportControlsButton::Previous => {
                    let eng = Arc::clone(&engine_for_keys);
                    tauri::async_runtime::spawn(async move {
                        if let Err(err) = eng.play_previous_in_queue(true).await {
                            tracing::warn!(%err, "SMTC Previous track failed");
                        }
                    });
                }
                _ => {}
            }
            Ok(())
        });

        let _token = controls.ButtonPressed(&handler)?;
        tracing::info!("Windows SMTC initialized and bound to main HWND");
        Ok(Self { controls })
    }

    pub fn update_status(&self, status: PlaybackStatus) {
        let _ = self.controls.SetPlaybackStatus(to_smtc_status(status));
    }

    pub fn update_track(&self, track: Option<&Track>) {
        let Ok(updater) = self.controls.DisplayUpdater() else {
            return;
        };
        match track {
            Some(t) => {
                let _ = updater.SetType(MediaPlaybackType::Music);
                if let Ok(music) = updater.MusicProperties() {
                    let _ = music.SetTitle(&HSTRING::from(t.title.as_str()));
                    let _ = music.SetArtist(&HSTRING::from(t.artist.as_str()));
                    if let Some(album) = &t.album_name {
                        let _ = music.SetAlbumTitle(&HSTRING::from(album.as_str()));
                    } else {
                        let _ = music.SetAlbumTitle(&HSTRING::new());
                    }
                }
                if let Some(url) = t.thumbnail_url.as_deref() {
                    if let Ok(uri) = Uri::CreateUri(&HSTRING::from(url)) {
                        if let Ok(stream_ref) = RandomAccessStreamReference::CreateFromUri(&uri) {
                            let _ = updater.SetThumbnail(&stream_ref);
                        }
                    }
                }
                let _ = updater.Update();
            }
            None => {
                let _ = updater.ClearAll();
                let _ = updater.Update();
            }
        }
    }
}
