use std::sync::Arc;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};
use tracing_subscriber::EnvFilter;

use bitchord_core::models::PlaybackStatus;
use bitchord_core::{EngineEvent, PlayerEngine};

pub mod commands;
#[cfg(target_os = "windows")]
pub mod smtc;
pub mod state;

use state::AppState;

fn init_engine(app: &tauri::AppHandle) -> Arc<PlayerEngine> {
    if let Ok(mut dir) = app.path().app_local_data_dir() {
        dir.push("bitchord.db");
        if let Ok(engine) = PlayerEngine::new(&dir) {
            return Arc::new(engine);
        }
    }
    Arc::new(PlayerEngine::new_in_memory().expect("failed to initialize in-memory PlayerEngine"))
}

fn spawn_event_bridge(
    app: tauri::AppHandle,
    engine: Arc<PlayerEngine>,
    #[cfg(target_os = "windows")] smtc_controller: Option<Arc<smtc::SmtcController>>,
) {
    let mut rx = engine.subscribe();
    let app_for_events = app.clone();
    let engine_for_events = Arc::clone(&engine);
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => match event {
                    EngineEvent::StateChanged(payload) => {
                        let is_playing = payload.status == PlaybackStatus::Playing;
                        #[cfg(target_os = "windows")]
                        if let Some(ref ctrl) = smtc_controller {
                            ctrl.update_status(payload.status);
                        }
                        let _ = app_for_events.emit("player://state-changed", payload);
                        if is_playing {
                            let eng = Arc::clone(&engine_for_events);
                            tauri::async_runtime::spawn(async move {
                                if let Err(err) = eng.prebuffer_next_in_queue(true).await {
                                    tracing::debug!(%err, "Background Standby Deck pre-buffer skipped");
                                }
                            });
                        }
                    }
                    EngineEvent::TrackChanged(payload) => {
                        #[cfg(target_os = "windows")]
                        if let Some(ref ctrl) = smtc_controller {
                            ctrl.update_track(payload.as_ref());
                        }
                        let _ = app_for_events.emit("player://track-changed", payload);
                    }
                    EngineEvent::TrackEnded(payload) => {
                        // Automatically advance and play the next track in Up Next when available.
                        let eng = Arc::clone(&engine_for_events);
                        let app_next = app_for_events.clone();
                        #[cfg(target_os = "windows")]
                        let smtc_next = smtc_controller.clone();
                        tauri::async_runtime::spawn(async move {
                            match eng.play_next_in_queue(true).await {
                                Ok(Some(_)) => {}
                                Ok(None) => {
                                    #[cfg(target_os = "windows")]
                                    if let Some(ref ctrl) = smtc_next {
                                        ctrl.update_status(payload.status);
                                    }
                                    let _ = app_next.emit("player://state-changed", payload);
                                }
                                Err(err) => {
                                    tracing::warn!(
                                        %err,
                                        "Failed to auto-advance to next track in Up Next"
                                    );
                                    #[cfg(target_os = "windows")]
                                    if let Some(ref ctrl) = smtc_next {
                                        ctrl.update_status(payload.status);
                                    }
                                    let _ = app_next.emit("player://state-changed", payload);
                                }
                            }
                        });
                    }
                    EngineEvent::Progress {
                        position_ms,
                        duration_ms,
                    } => {
                        let _ = app_for_events.emit(
                            "player://progress",
                            serde_json::json!({
                                "positionMs": position_ms,
                                "durationMs": duration_ms,
                            }),
                        );
                    }
                    EngineEvent::VolumeChanged { volume, muted } => {
                        let _ = app_for_events.emit(
                            "player://volume-changed",
                            serde_json::json!({
                                "volume": volume,
                                "muted": muted,
                            }),
                        );
                    }
                    EngineEvent::AudioFormatChanged(payload) => {
                        let _ = app_for_events.emit("player://audio-format-changed", payload);
                    }
                    EngineEvent::PaletteChanged(payload) => {
                        let _ = app_for_events.emit("player://palette-changed", payload);
                    }
                    EngineEvent::QueueChanged(payload) => {
                        let _ = app_for_events.emit("player://queue-changed", &payload);
                        // Keep the Standby Deck pre-buffered with the next track (including AutoPlay)
                        // for gapless / crossfaded transitions whenever playback is active.
                        let status = engine_for_events.playback_state().status;
                        if matches!(status, PlaybackStatus::Playing | PlaybackStatus::Paused) {
                            let eng = Arc::clone(&engine_for_events);
                            tauri::async_runtime::spawn(async move {
                                if let Err(err) = eng.prebuffer_next_in_queue(true).await {
                                    tracing::debug!(%err, "Background Standby Deck pre-buffer skipped");
                                }
                            });
                        }
                    }
                    EngineEvent::YouTubeAuthChanged(payload) => {
                        let _ = app_for_events.emit("auth://youtube-changed", payload);
                    }
                    EngineEvent::SpotifyAuthChanged(payload) => {
                        let _ = app_for_events.emit("auth://spotify-changed", payload);
                    }
                    EngineEvent::SpotifySyncProgress(payload) => {
                        let _ = app_for_events.emit("spotify://sync-progress", payload);
                    }
                    EngineEvent::DiscordStatusChanged(payload) => {
                        let _ = app_for_events.emit("discord://status-changed", payload);
                    }
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::debug!(skipped, "Event bridge lagged behind EngineEvent channel");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    // Lightweight 100ms sample-clock progress emitter while playing so the frontend stays synced
    // with high precision for synced lyrics without polling IPC commands aggressively.
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(100));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_emitted_pos: u64 = u64::MAX;
        loop {
            ticker.tick().await;
            let st = engine.playback_state();
            if st.status == PlaybackStatus::Playing && st.position_ms != last_emitted_pos {
                last_emitted_pos = st.position_ms;
                let _ = app.emit(
                    "player://progress",
                    serde_json::json!({
                        "positionMs": st.position_ms,
                        "durationMs": st.duration_ms,
                    }),
                );
            }
        }
    });
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let toggle_item = MenuItem::with_id(app, "toggle", "Show / Hide BitChord", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("bitchord-tray")
        .menu(&menu)
        .tooltip("BitChord")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => {
                if let Some(win) = app.get_webview_window("main") {
                    if win.is_visible().unwrap_or(false) {
                        let _ = win.hide();
                    } else {
                        if win.is_minimized().unwrap_or(false) {
                            let _ = win.unminimize();
                        }
                        let _ = win.show();
                        let _ = win.set_focus();
                    }
                }
            }
            "quit" => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.engine.shutdown_discord_rpc();
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(win) = tray.app_handle().get_webview_window("main") {
                    if win.is_minimized().unwrap_or(false) {
                        let _ = win.unminimize();
                    }
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    } else {
        tracing::warn!("default_window_icon() returned None; tray icon may not have an image");
    }

    match builder.build(app) {
        Ok(_) => {
            tracing::info!("Windows System Tray icon created successfully");
            Ok(())
        }
        Err(err) => {
            tracing::error!(%err, "Failed to create Windows System Tray icon");
            Err(err)
        }
    }
}

#[cfg(target_os = "windows")]
fn win32_show_and_diagnose(hwnd_raw: isize, maximize: bool) {
    use core::ffi::c_void;
    use windows::Win32::Foundation::{HANDLE, HWND, RECT};
    use windows::Win32::System::StationsAndDesktops::{
        GetProcessWindowStation, GetThreadDesktop, GetUserObjectInformationW, UOI_NAME,
    };
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetWindowLongW, GetWindowRect, IsWindowVisible, SetForegroundWindow,
        ShowWindow, GWL_EXSTYLE, GWL_STYLE, SW_RESTORE, SW_SHOWMAXIMIZED, SW_SHOWNORMAL,
    };

    unsafe {
        let mut desktop_name = String::from("<unknown>");
        if let Ok(desk) = GetThreadDesktop(GetCurrentThreadId()) {
            let mut buf = [0u16; 256];
            let mut needed = 0u32;
            if GetUserObjectInformationW(
                HANDLE(desk.0),
                UOI_NAME,
                Some(buf.as_mut_ptr() as *mut c_void),
                (buf.len() * 2) as u32,
                Some(&mut needed),
            )
            .is_ok()
            {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                desktop_name = String::from_utf16_lossy(&buf[..len]);
            }
        }

        let mut winsta_name = String::from("<unknown>");
        if let Ok(winsta) = GetProcessWindowStation() {
            let mut buf = [0u16; 256];
            let mut needed = 0u32;
            if GetUserObjectInformationW(
                HANDLE(winsta.0),
                UOI_NAME,
                Some(buf.as_mut_ptr() as *mut c_void),
                (buf.len() * 2) as u32,
                Some(&mut needed),
            )
            .is_ok()
            {
                let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                winsta_name = String::from_utf16_lossy(&buf[..len]);
            }
        }

        let hwnd = HWND(hwnd_raw as *mut c_void);
        if maximize {
            let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
        } else {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        }
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);

        let visible = IsWindowVisible(hwnd).as_bool();
        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;

        tracing::info!(
            winsta = %winsta_name,
            desktop = %desktop_name,
            hwnd = format_args!("0x{:X}", hwnd_raw),
            visible,
            rect = format_args!("({},{},{},{})", rect.left, rect.top, rect.right, rect.bottom),
            style = format_args!("0x{:08X}", style),
            ex_style = format_args!("0x{:08X}", ex_style),
            "Win32 main window state verified"
        );

        if !desktop_name.eq_ignore_ascii_case("Default") {
            tracing::warn!(
                winsta = %winsta_name,
                desktop = %desktop_name,
                "Process is running on an isolated Windows desktop (not WinSta0\\Default); launch from a normal Windows Terminal / Explorer session so the window, taskbar, and tray icon appear on your interactive desktop"
            );
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tauri::Builder::default()
        .setup(|app| {
            let engine = init_engine(app.handle());

            #[cfg(target_os = "windows")]
            let mut smtc_controller: Option<Arc<smtc::SmtcController>> = None;

            let saved_zoom_percent = engine
                .get_ui_content_preferences()
                .map(|p| p.ui_zoom_percent)
                .unwrap_or(100);

            let windows = app.webview_windows();
            tracing::info!(
                window_count = windows.len(),
                saved_zoom_percent,
                "Configuring Tauri webview windows"
            );

            for (label, window) in windows {
                let is_main = label == "main";
                tracing::info!(%label, "Showing and focusing webview window");
                let _ = window.set_decorations(false);
                if is_main {
                    if let Err(err) = window.set_zoom(saved_zoom_percent as f64 / 100.0) {
                        tracing::warn!(%err, saved_zoom_percent, "Failed to restore saved WebView2 zoom");
                    }
                }
                #[cfg(target_os = "windows")]
                {
                    let _ = window_vibrancy::apply_mica(&window, Some(true));
                }
                let _ = window.set_skip_taskbar(false);
                if !is_main {
                    let _ = window.center();
                }
                if window.is_minimized().unwrap_or(false) {
                    let _ = window.unminimize();
                }
                let _ = window.show();
                if is_main {
                    let _ = window.maximize();
                }
                let _ = window.set_focus();

                #[cfg(target_os = "windows")]
                match window.hwnd() {
                    Ok(hwnd) => {
                        let hwnd_raw = hwnd.0 as isize;
                        win32_show_and_diagnose(hwnd_raw, is_main);
                        if is_main {
                            let _ = window.maximize();
                        }
                        if smtc_controller.is_none() {
                            match smtc::SmtcController::attach(hwnd_raw, Arc::clone(&engine)) {
                                Ok(ctrl) => smtc_controller = Some(Arc::new(ctrl)),
                                Err(err) => tracing::warn!(%err, "Failed to attach Windows SMTC"),
                            }
                        }
                    }
                    Err(err) => tracing::warn!(%err, "Failed to read window HWND"),
                }
            }

            #[cfg(target_os = "windows")]
            spawn_event_bridge(app.handle().clone(), Arc::clone(&engine), smtc_controller);
            #[cfg(not(target_os = "windows"))]
            spawn_event_bridge(app.handle().clone(), Arc::clone(&engine));

            app.manage(AppState { engine });
            if let Err(err) = setup_tray(app) {
                tracing::error!(%err, "Continuing startup without system tray icon");
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    // Keep background playback alive by minimizing/hiding to Windows System Tray.
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::open_youtube_login,
            commands::get_youtube_auth_status,
            commands::list_youtube_accounts,
            commands::switch_youtube_account,
            commands::remove_youtube_account,
            commands::logout_youtube,
            commands::open_spotify_login,
            commands::get_spotify_auth_status,
            commands::logout_spotify,
            commands::list_spotify_playlists,
            commands::sync_spotify_playlist,
            commands::list_local_playlists,
            commands::delete_local_playlist,
            commands::get_user_playlists,
            commands::get_liked_songs,
            commands::get_library_albums,
            commands::get_library_artists,
            commands::get_playlist_tracks,
            commands::set_track_liked,
            commands::get_home_feed,
            commands::get_home_feed_continuation,
            commands::get_moods_and_genres,
            commands::get_explore_feed,
            commands::get_browse_category,
            commands::get_search_suggestions,
            commands::search_tracks,
            commands::search_catalog,
            commands::get_album_detail,
            commands::get_artist_detail,
            commands::get_playback_state,
            commands::play_track,
            commands::play_context,
            commands::play_video_id,
            commands::toggle_playback,
            commands::seek_to,
            commands::set_volume,
            commands::set_muted,
            commands::set_crossfade_seconds,
            commands::list_audio_output_devices,
            commands::set_audio_output_device,
            commands::get_dsp_settings,
            commands::update_dsp_settings,
            commands::get_queue,
            commands::enqueue_next,
            commands::enqueue_end,
            commands::remove_queue_item,
            commands::clear_user_queue,
            commands::set_repeat_mode,
            commands::toggle_shuffle,
            commands::set_autoplay_enabled,
            commands::refresh_autoplay_queue,
            commands::play_next_track,
            commands::play_previous_track,
            commands::jump_to_queue_index,
            commands::fetch_lyrics,
            commands::extract_track_palette,
            commands::list_addons,
            commands::install_addon,
            commands::toggle_addon,
            commands::reorder_addons,
            commands::remove_addon,
            commands::set_addon_quality,
            commands::get_addon_resolution_mode,
            commands::set_addon_resolution_mode,
            commands::upgrade_current_track_to_lossless,
            commands::switch_current_track_to_youtube,
            commands::get_discord_rpc_settings,
            commands::update_discord_rpc_settings,
            commands::get_discord_rpc_status,
            commands::get_replay_stats,
            commands::export_backup_data,
            commands::import_backup_data,
            commands::list_local_folders,
            commands::add_local_folder,
            commands::remove_local_folder,
            commands::configure_network_share,
            commands::scan_local_library,
            commands::get_local_tracks,
            commands::get_local_library_settings,
            commands::set_local_filter_non_music,
            commands::pick_local_folder,
            commands::get_ui_content_preferences,
            commands::update_ui_content_preferences,
            commands::set_ui_zoom_level,
            commands::get_lyrics_sources_config,
            commands::update_lyrics_sources_config,
        ])
        .run(tauri::generate_context!())
        .expect("error while running BitChord Desktop");
}
