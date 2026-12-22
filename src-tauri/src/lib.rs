use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tracing_subscriber::EnvFilter;

use bitchord_core::models::{PlaybackStatus, Track};
use bitchord_core::{CoreError, EngineEvent, PlayerEngine};

pub mod commands;
pub mod favorites;
#[cfg(target_os = "windows")]
pub mod smtc;
#[cfg(target_os = "windows")]
pub mod taskbar;
pub mod state;
pub mod updater;
pub mod webview_solver;

use state::AppState;

fn init_engine(app: &tauri::AppHandle) -> Arc<PlayerEngine> {
    if let Ok(custom_path) = std::env::var("BITCHORD_DB_PATH") {
        let trimmed = custom_path.trim();
        if !trimmed.is_empty() {
            match PlayerEngine::new(trimmed) {
                Ok(engine) => {
                    tracing::info!(
                        db_path = trimmed,
                        "Initialized PlayerEngine using BITCHORD_DB_PATH"
                    );
                    return Arc::new(engine);
                }
                Err(err) => {
                    tracing::warn!(
                        %err,
                        db_path = trimmed,
                        "Failed to open BITCHORD_DB_PATH; falling back to default database path"
                    );
                }
            }
        }
    }

    if let Ok(mut dir) = app.path().app_local_data_dir() {
        dir.push("bitchord.db");
        if let Ok(engine) = PlayerEngine::new(&dir) {
            return Arc::new(engine);
        }
    }
    Arc::new(PlayerEngine::new_in_memory().expect("failed to initialize in-memory PlayerEngine"))
}

fn emit_to_main_if_visible<S: serde::Serialize + Clone>(
    app: &tauri::AppHandle,
    main_visible: &AtomicBool,
    event: &str,
    payload: S,
) {
    if main_visible.load(Ordering::Acquire) {
        let _ = app.emit_to("main", event, payload);
    }
}

pub(crate) fn emit_to_active_player_windows<S: serde::Serialize + Clone>(
    app: &tauri::AppHandle,
    main_visible: &AtomicBool,
    miniplayer_open: &AtomicBool,
    event: &str,
    payload: S,
) {
    let to_main = main_visible.load(Ordering::Acquire);
    let to_mini = miniplayer_open.load(Ordering::Acquire);
    if to_main && to_mini {
        let _ = app.emit_to("main", event, payload.clone());
        let _ = app.emit_to("miniplayer", event, payload);
    } else if to_main {
        let _ = app.emit_to("main", event, payload);
    } else if to_mini {
        let _ = app.emit_to("miniplayer", event, payload);
    }
}

pub(crate) fn refresh_taskbar_toolbar(app: &tauri::AppHandle) {
    #[cfg(target_os = "windows")]
    {
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        let Some(ref tb) = state.taskbar else {
            return;
        };
        let st = state.engine.playback_state();
        let has_track = st.current_track.is_some();
        let is_playing = matches!(st.status, PlaybackStatus::Playing | PlaybackStatus::Buffering);
        let is_liked = st
            .current_track
            .as_ref()
            .map(|t| state.favorites.is_liked(&state.engine, &t.video_id))
            .unwrap_or(false);
        let lang_is_id = state
            .engine
            .get_ui_content_preferences()
            .map(|p| p.app_language.eq_ignore_ascii_case("id"))
            .unwrap_or(false);
        tb.update(taskbar::ToolbarSnapshot {
            has_track,
            is_playing,
            is_liked,
            lang_is_id,
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
    }
}

pub(crate) async fn toggle_favorite_and_broadcast(
    app: &tauri::AppHandle,
    state: &AppState,
    track: Track,
) -> Result<favorites::FavoriteChangedPayload, CoreError> {
    let payload = state.favorites.toggle_track(&state.engine, track).await?;
    refresh_taskbar_toolbar(app);
    emit_to_active_player_windows(
        app,
        &state.main_visible,
        &state.miniplayer_open,
        "player://favorite-changed",
        payload.clone(),
    );
    Ok(payload)
}

#[cfg(target_os = "windows")]
pub(crate) async fn handle_taskbar_button_click(app: tauri::AppHandle, button_id: u32) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };

    match button_id {
        taskbar::BTN_FAVORITE => {
            if let Some(track) = state.engine.playback_state().current_track {
                if let Err(err) = toggle_favorite_and_broadcast(&app, &state, track).await {
                    tracing::warn!(%err, "Taskbar toolbar favorite toggle failed");
                }
            }
        }
        taskbar::BTN_PREVIOUS => {
            let st = state.engine.playback_state();
            if st.position_ms > 3000 {
                if let Err(err) = state.engine.seek_to(0) {
                    tracing::warn!(%err, "Taskbar toolbar seek-to-start failed");
                }
            } else if let Err(err) = state.engine.play_previous_in_queue(true).await {
                tracing::warn!(%err, "Taskbar toolbar previous track failed");
            }
        }
        taskbar::BTN_PLAY_PAUSE => {
            let current = state.engine.playback_state();
            if current.status == PlaybackStatus::Stopped {
                if let Some(track) = current.current_track {
                    let resume_pos_ms = current.position_ms;
                    if let Err(err) = state.engine.play_track(track, true).await {
                        tracing::warn!(%err, "Taskbar toolbar resume track failed");
                    } else if resume_pos_ms > 0 {
                        let _ = state.engine.seek_to(resume_pos_ms);
                    }
                    refresh_taskbar_toolbar(&app);
                    return;
                }
            }
            let _ = state.engine.toggle_playback();
        }
        taskbar::BTN_NEXT => {
            if let Err(err) = state.engine.play_next_in_queue(true).await {
                tracing::warn!(%err, "Taskbar toolbar next track failed");
            }
        }
        _ => {}
    }

    refresh_taskbar_toolbar(&app);
}

fn spawn_event_bridge(
    app: tauri::AppHandle,
    engine: Arc<PlayerEngine>,
    main_visible: Arc<AtomicBool>,
    miniplayer_open: Arc<AtomicBool>,
    #[cfg(target_os = "windows")] smtc_controller: Option<Arc<smtc::SmtcController>>,
) {
    let mut rx = engine.subscribe();
    let app_for_events = app.clone();
    let engine_for_events = Arc::clone(&engine);
    let main_visible_for_events = Arc::clone(&main_visible);
    let miniplayer_open_for_events = Arc::clone(&miniplayer_open);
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
                        refresh_taskbar_toolbar(&app_for_events);
                        emit_to_active_player_windows(
                            &app_for_events,
                            &main_visible_for_events,
                            &miniplayer_open_for_events,
                            "player://state-changed",
                            payload,
                        );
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
                        refresh_taskbar_toolbar(&app_for_events);
                        emit_to_active_player_windows(
                            &app_for_events,
                            &main_visible_for_events,
                            &miniplayer_open_for_events,
                            "player://track-changed",
                            payload,
                        );
                    }
                    EngineEvent::TrackEnded(payload) => {
                        // Automatically advance and play the next track in Up Next when available.
                        let eng = Arc::clone(&engine_for_events);
                        let app_next = app_for_events.clone();
                        let main_vis_next = Arc::clone(&main_visible_for_events);
                        let mini_open_next = Arc::clone(&miniplayer_open_for_events);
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
                                    refresh_taskbar_toolbar(&app_next);
                                    emit_to_active_player_windows(
                                        &app_next,
                                        &main_vis_next,
                                        &mini_open_next,
                                        "player://state-changed",
                                        payload,
                                    );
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
                                    refresh_taskbar_toolbar(&app_next);
                                    emit_to_active_player_windows(
                                        &app_next,
                                        &main_vis_next,
                                        &mini_open_next,
                                        "player://state-changed",
                                        payload,
                                    );
                                }
                            }
                        });
                    }
                    EngineEvent::PlaybackError { message, state } => {
                        #[cfg(target_os = "windows")]
                        if let Some(ref ctrl) = smtc_controller {
                            ctrl.update_status(state.status);
                        }
                        refresh_taskbar_toolbar(&app_for_events);
                        emit_to_active_player_windows(
                            &app_for_events,
                            &main_visible_for_events,
                            &miniplayer_open_for_events,
                            "player://state-changed",
                            state,
                        );
                        emit_to_main_if_visible(
                            &app_for_events,
                            &main_visible_for_events,
                            "player://playback-error",
                            serde_json::json!({ "message": message }),
                        );
                    }
                    EngineEvent::PlaybackNotice(payload) => {
                        emit_to_main_if_visible(
                            &app_for_events,
                            &main_visible_for_events,
                            "player://playback-notice",
                            payload,
                        );
                    }
                    EngineEvent::Progress {
                        position_ms,
                        duration_ms,
                    } => {
                        if main_visible_for_events.load(Ordering::Acquire)
                            || miniplayer_open_for_events.load(Ordering::Acquire)
                        {
                            emit_to_active_player_windows(
                                &app_for_events,
                                &main_visible_for_events,
                                &miniplayer_open_for_events,
                                "player://progress",
                                serde_json::json!({
                                    "positionMs": position_ms,
                                    "durationMs": duration_ms,
                                }),
                            );
                        }
                    }
                    EngineEvent::VolumeChanged { volume, muted } => {
                        if main_visible_for_events.load(Ordering::Acquire)
                            || miniplayer_open_for_events.load(Ordering::Acquire)
                        {
                            emit_to_active_player_windows(
                                &app_for_events,
                                &main_visible_for_events,
                                &miniplayer_open_for_events,
                                "player://volume-changed",
                                serde_json::json!({
                                    "volume": volume,
                                    "muted": muted,
                                }),
                            );
                        }
                    }
                    EngineEvent::AudioFormatChanged(payload) => {
                        emit_to_active_player_windows(
                            &app_for_events,
                            &main_visible_for_events,
                            &miniplayer_open_for_events,
                            "player://audio-format-changed",
                            payload,
                        );
                    }
                    EngineEvent::PaletteChanged(payload) => {
                        emit_to_active_player_windows(
                            &app_for_events,
                            &main_visible_for_events,
                            &miniplayer_open_for_events,
                            "player://palette-changed",
                            payload,
                        );
                    }
                    EngineEvent::QueueChanged(payload) => {
                        emit_to_active_player_windows(
                            &app_for_events,
                            &main_visible_for_events,
                            &miniplayer_open_for_events,
                            "player://queue-changed",
                            &payload,
                        );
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
                        let signed_in = payload.signed_in;
                        let _ = app_for_events.emit_to("main", "auth://youtube-changed", payload);
                        let app_auth = app_for_events.clone();
                        let eng_auth = Arc::clone(&engine_for_events);
                        tauri::async_runtime::spawn(async move {
                            if let Some(st) = app_auth.try_state::<AppState>() {
                                if signed_in {
                                    if let Ok(tracks) = eng_auth.get_liked_songs().await {
                                        st.favorites.set_remote_liked_tracks(&tracks);
                                    }
                                } else {
                                    st.favorites.clear_remote_liked();
                                }
                            }
                            refresh_taskbar_toolbar(&app_auth);
                        });
                    }
                    EngineEvent::SpotifyAuthChanged(payload) => {
                        let _ = app_for_events.emit_to("main", "auth://spotify-changed", payload);
                    }
                    EngineEvent::SpotifySyncProgress(payload) => {
                        emit_to_main_if_visible(
                            &app_for_events,
                            &main_visible_for_events,
                            "spotify://sync-progress",
                            payload,
                        );
                    }
                    EngineEvent::DiscordStatusChanged(payload) => {
                        emit_to_main_if_visible(
                            &app_for_events,
                            &main_visible_for_events,
                            "discord://status-changed",
                            payload,
                        );
                    }
                    EngineEvent::ListenTogetherChanged(payload) => {
                        emit_to_main_if_visible(
                            &app_for_events,
                            &main_visible_for_events,
                            "listen-together://changed",
                            payload,
                        );
                    }
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::debug!(skipped, "Event bridge lagged behind EngineEvent channel");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    // Lightweight 100ms sample-clock progress emitter while playing so visible windows stay synced
    // with high precision for synced lyrics without waking a suspended main WebView2 in the tray.
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(100));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut last_emitted_pos: u64 = u64::MAX;
        loop {
            ticker.tick().await;
            // Always sample playback_state() so background history checkpoints continue uninterrupted.
            let st = engine.playback_state();
            if st.status == PlaybackStatus::Playing && st.position_ms != last_emitted_pos {
                last_emitted_pos = st.position_ms;
                let to_main = main_visible.load(Ordering::Acquire);
                let to_mini = miniplayer_open.load(Ordering::Acquire);
                if !to_main && !to_mini {
                    continue;
                }
                let payload = serde_json::json!({
                    "positionMs": st.position_ms,
                    "durationMs": st.duration_ms,
                });
                if to_main && to_mini {
                    let _ = app.emit_to("main", "player://progress", payload.clone());
                    let _ = app.emit_to("miniplayer", "player://progress", payload);
                } else if to_main {
                    let _ = app.emit_to("main", "player://progress", payload);
                } else {
                    let _ = app.emit_to("miniplayer", "player://progress", payload);
                }
            }
        }
    });
}

#[cfg(target_os = "windows")]
fn suspend_main_webview(win: &tauri::WebviewWindow, main_visible: Arc<AtomicBool>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::TrySuspendCompletedHandler;
    use windows_core::Interface;

    if let Err(err) = win.with_webview(move |webview| {
        // Bail out if the user already restored the window before this UI-thread closure ran.
        if main_visible.load(Ordering::Acquire) {
            tracing::debug!("Skipping main WebView2 suspend because window is visible again");
            return;
        }

        let controller = webview.controller();
        if let Err(err) = unsafe { controller.SetIsVisible(false) } {
            tracing::warn!(%err, "ICoreWebView2Controller::SetIsVisible(false) failed");
        }

        match unsafe { controller.CoreWebView2() } {
            Ok(core) => match core.cast::<ICoreWebView2_3>() {
                Ok(webview3) => {
                    let visible_flag = Arc::clone(&main_visible);
                    let controller_for_cb = controller.clone();
                    let webview3_for_cb = webview3.clone();
                    let handler = TrySuspendCompletedHandler::create(Box::new(
                        move |hr_res, is_successful| {
                            match hr_res {
                                Ok(()) => {
                                    tracing::debug!(
                                        is_successful,
                                        "Main WebView2 TrySuspend completed"
                                    );
                                }
                                Err(err) => {
                                    tracing::warn!(
                                        %err,
                                        "Main WebView2 TrySuspend completion reported error"
                                    );
                                }
                            }
                            // Handle rapid hide -> restore race while TrySuspend was in flight.
                            if visible_flag.load(Ordering::Acquire) {
                                tracing::debug!(
                                    "Main window restored during TrySuspend; resuming WebView2 immediately"
                                );
                                unsafe {
                                    if let Err(err) = webview3_for_cb.Resume() {
                                        tracing::warn!(
                                            %err,
                                            "ICoreWebView2_3::Resume() after race failed"
                                        );
                                    }
                                    if let Err(err) = controller_for_cb.SetIsVisible(true) {
                                        tracing::warn!(
                                            %err,
                                            "ICoreWebView2Controller::SetIsVisible(true) after race failed"
                                        );
                                    }
                                }
                            }
                            Ok(())
                        },
                    ));

                    if let Err(err) = unsafe { webview3.TrySuspend(&handler) } {
                        tracing::warn!(%err, "ICoreWebView2_3::TrySuspend failed");
                    }
                }
                Err(err) => {
                    tracing::debug!(
                        %err,
                        "ICoreWebView2_3 interface unavailable; skipping TrySuspend"
                    );
                }
            },
            Err(err) => {
                tracing::warn!(
                    %err,
                    "ICoreWebView2Controller::CoreWebView2 failed during suspend"
                );
            }
        }
    }) {
        tracing::warn!(%err, "Failed to schedule main WebView2 suspend via with_webview");
    }
}

#[cfg(target_os = "windows")]
fn resume_main_webview(win: &tauri::WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use windows_core::Interface;

    if let Err(err) = win.with_webview(|webview| {
        let controller = webview.controller();
        unsafe {
            match controller.CoreWebView2() {
                Ok(core) => match core.cast::<ICoreWebView2_3>() {
                    Ok(webview3) => {
                        if let Err(err) = webview3.Resume() {
                            tracing::debug!(%err, "ICoreWebView2_3::Resume() returned error");
                        } else {
                            tracing::debug!("Main WebView2 resumed");
                        }
                    }
                    Err(err) => {
                        tracing::debug!(
                            %err,
                            "ICoreWebView2_3 interface unavailable during resume"
                        );
                    }
                },
                Err(err) => {
                    tracing::warn!(
                        %err,
                        "ICoreWebView2Controller::CoreWebView2 failed during resume"
                    );
                }
            }

            if let Err(err) = controller.SetIsVisible(true) {
                tracing::warn!(%err, "ICoreWebView2Controller::SetIsVisible(true) failed");
            }
        }
    }) {
        tracing::warn!(%err, "Failed to schedule main WebView2 resume via with_webview");
    }
}

fn emit_main_resync(app: &tauri::AppHandle, state: &AppState) {
    let engine = &state.engine;
    let st = engine.playback_state();
    // Emit track-changed before state-changed/progress so applyTrackChanged() does not
    // overwrite the live playback clock position with 0ms.
    let _ = app.emit_to("main", "player://track-changed", st.current_track.clone());
    let _ = app.emit_to("main", "player://state-changed", &st);
    let _ = app.emit_to(
        "main",
        "player://progress",
        serde_json::json!({
            "positionMs": st.position_ms,
            "durationMs": st.duration_ms,
        }),
    );
    let _ = app.emit_to("main", "player://audio-format-changed", st.audio_format.clone());
    let _ = app.emit_to("main", "player://queue-changed", engine.queue_snapshot());
    let _ = app.emit_to(
        "main",
        "player://favorites-resync",
        favorites::FavoritesResyncPayload {
            signed_in: engine.innertube.has_auth(),
            local_favorites: state.favorites.local_favorites(),
        },
    );
}

/// Hide the `"main"` window to the Windows System Tray and suspend its WebView2 renderer
/// while keeping native WASAPI audio, SMTC, Discord RPC, and AutoPlay running uninterrupted.
pub(crate) fn hide_main_to_tray(app: &tauri::AppHandle) {
    let main_visible = app
        .try_state::<AppState>()
        .map(|s| Arc::clone(&s.main_visible));
    if let Some(ref flag) = main_visible {
        flag.store(false, Ordering::Release);
    }

    if let Some(win) = app.get_webview_window("main") {
        if let Err(err) = win.hide() {
            tracing::warn!(%err, "Failed to hide main window to System Tray");
        }
        #[cfg(target_os = "windows")]
        if let Some(flag) = main_visible {
            suspend_main_webview(&win, flag);
        }
    }
}

/// Restore the `"main"` window from the System Tray (or taskbar/single-instance activation),
/// resume its WebView2 renderer, and push an immediate one-shot playback resync.
pub(crate) fn restore_main_window(app: &tauri::AppHandle) {
    let state = app.try_state::<AppState>();
    if let Some(ref st) = state {
        st.main_visible.store(true, Ordering::Release);
    }

    if let Some(win) = app.get_webview_window("main") {
        #[cfg(target_os = "windows")]
        resume_main_webview(&win);

        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();

        if let Some(ref st) = state {
            emit_main_resync(app, st);
            #[cfg(target_os = "windows")]
            if let Some(ref tb) = st.taskbar {
                tb.request_sync();
            }
        }
    }
}

fn is_allowed_local_app_url(url: &tauri::Url) -> bool {
    if url.scheme() == "tauri" {
        return true;
    }
    if matches!(url.scheme(), "http" | "https") {
        if let Some(host) = url.host_str() {
            let normalized = host.trim_end_matches('.').to_ascii_lowercase();
            return matches!(normalized.as_str(), "tauri.localhost" | "localhost" | "127.0.0.1");
        }
    }
    false
}

#[cfg(target_os = "windows")]
fn configure_win32_miniplayer_window(hwnd_raw: isize) {
    use core::ffi::c_void;
    use windows::Win32::Foundation::{BOOL, HWND};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE,
    };

    unsafe {
        let hwnd = HWND(hwnd_raw as *mut c_void);

        let dark_mode = BOOL(1);
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_mode as *const BOOL as *const c_void,
            std::mem::size_of::<BOOL>() as u32,
        );

        let corner_pref = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_pref as *const DWM_WINDOW_CORNER_PREFERENCE as *const c_void,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );

        let backdrop = DWMSBT_TRANSIENTWINDOW;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const DWM_SYSTEMBACKDROP_TYPE as *const c_void,
            std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
    }
}

/// Lazily creates the floating `"miniplayer"` window on demand or focuses it if already open.
/// Must be called off the Win32 menu-event thread (e.g. from an async task) so WebView2
/// controller initialization never deadlocks the UI message pump.
pub(crate) fn open_or_focus_miniplayer(app: &tauri::AppHandle) {
    static MINIPLAYER_BUILDING: AtomicBool = AtomicBool::new(false);

    if let Some(existing) = app.get_webview_window("miniplayer") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return;
    }

    if MINIPLAYER_BUILDING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    struct BuildingGuard;
    impl Drop for BuildingGuard {
        fn drop(&mut self) {
            MINIPLAYER_BUILDING.store(false, Ordering::Release);
        }
    }
    let _guard = BuildingGuard;

    if let Some(existing) = app.get_webview_window("miniplayer") {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return;
    }

    match WebviewWindowBuilder::new(
        app,
        "miniplayer",
        WebviewUrl::App("index.html?window=miniplayer".into()),
    )
    .title("BitChord Miniplayer")
    .inner_size(300.0, 350.0)
    .min_inner_size(260.0, 300.0)
    .max_inner_size(480.0, 560.0)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .resizable(true)
    .skip_taskbar(true)
    .on_navigation(|url| {
        let allowed = is_allowed_local_app_url(url);
        if !allowed {
            tracing::warn!(
                scheme = %url.scheme(),
                host = ?url.host_str(),
                "Blocked external navigation in Miniplayer window"
            );
        }
        allowed
    })
    .build()
    {
        Ok(win) => {
            #[cfg(target_os = "windows")]
            if let Ok(hwnd) = win.hwnd() {
                configure_win32_miniplayer_window(hwnd.0 as isize);
            }
            if let Some(state) = app.try_state::<AppState>() {
                state.miniplayer_open.store(true, Ordering::Release);
            }
            let _ = win.set_focus();
            tracing::info!("Floating Miniplayer window lazily created");
        }
        Err(err) => {
            tracing::error!(%err, "Failed to create floating Miniplayer window");
        }
    }
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let toggle_item = MenuItem::with_id(app, "toggle", "Show / Hide BitChord", true, None::<&str>)?;
    let miniplayer_item = MenuItem::with_id(app, "miniplayer", "Open Miniplayer", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle_item, &miniplayer_item, &separator, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("bitchord-tray")
        .menu(&menu)
        .tooltip("BitChord")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => {
                if let Some(win) = app.get_webview_window("main") {
                    let visible = win.is_visible().unwrap_or(false);
                    let minimized = win.is_minimized().unwrap_or(false);
                    if visible && !minimized {
                        hide_main_to_tray(app);
                    } else {
                        restore_main_window(app);
                    }
                }
            }
            "miniplayer" => {
                // Spawn onto Tokio worker so WebviewWindowBuilder::build() never deadlocks the UI thread.
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    open_or_focus_miniplayer(&handle);
                });
            }
            "quit" => {
                if let Some(state) = app.try_state::<AppState>() {
                    state.engine.shutdown_discord_rpc();
                    state.engine.shutdown_web_remix_solver();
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
                restore_main_window(tray.app_handle());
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
fn dark_background_brush() -> isize {
    use std::sync::OnceLock;
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;

    static BRUSH: OnceLock<isize> = OnceLock::new();
    *BRUSH.get_or_init(|| unsafe { CreateSolidBrush(COLORREF(0x001F_1F1F)).0 as isize })
}

#[cfg(target_os = "windows")]
fn configure_win32_dark_mode(hwnd_raw: isize) {
    use core::ffi::c_void;
    use windows::Win32::Foundation::{BOOL, HWND};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_COLOR_NONE,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows::Win32::UI::WindowsAndMessaging::GCLP_HBRBACKGROUND;

    unsafe {
        let hwnd = HWND(hwnd_raw as *mut c_void);

        // Replace the Win32 window class background brush so native backing areas never paint white.
        let brush = dark_background_brush();
        if brush != 0 {
            #[cfg(target_pointer_width = "64")]
            {
                use windows::Win32::UI::WindowsAndMessaging::SetClassLongPtrW;
                SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, brush);
            }
            #[cfg(target_pointer_width = "32")]
            {
                use windows::Win32::UI::WindowsAndMessaging::SetClassLongW;
                SetClassLongW(hwnd, GCLP_HBRBACKGROUND, brush as i32);
            }
        }

        let dark_mode = BOOL(1);
        if let Err(err) = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_mode as *const BOOL as *const c_void,
            std::mem::size_of::<BOOL>() as u32,
        ) {
            tracing::debug!(%err, "DWMWA_USE_IMMERSIVE_DARK_MODE attribute not applied");
        }

        // Disable the Windows 11 DWM border around frameless windows so no white outline appears.
        let border_none: u32 = DWMWA_COLOR_NONE;
        if let Err(err) = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_none as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        ) {
            tracing::debug!(%err, "DWMWA_BORDER_COLOR attribute not applied");
        }

        // Match the non-client caption color to dark --pageBG (#1f1f1f in COLORREF BGR).
        let caption_dark: u32 = 0x001F_1F1F;
        if let Err(err) = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption_dark as *const u32 as *const c_void,
            std::mem::size_of::<u32>() as u32,
        ) {
            tracing::debug!(%err, "DWMWA_CAPTION_COLOR attribute not applied");
        }
    }
}

#[cfg(target_os = "windows")]
fn log_win32_window_geometry(hwnd_raw: isize, source: &'static str, is_maximized: bool) {
    use core::ffi::c_void;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetWindowLongW, GetWindowRect, GWL_EXSTYLE, GWL_STYLE,
    };

    unsafe {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        let mut win_rect = RECT::default();
        let mut client_rect = RECT::default();
        let mut dwm_rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut win_rect);
        let _ = GetClientRect(hwnd, &mut client_rect);
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut dwm_rect as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        );
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let _ = GetMonitorInfoW(mon, &mut mi);
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;

        tracing::info!(
            source,
            is_maximized,
            win_rect = format_args!(
                "({},{},{},{})",
                win_rect.left, win_rect.top, win_rect.right, win_rect.bottom
            ),
            client_rect = format_args!("{}x{}", client_rect.right, client_rect.bottom),
            dwm_rect = format_args!(
                "({},{},{},{})",
                dwm_rect.left, dwm_rect.top, dwm_rect.right, dwm_rect.bottom
            ),
            work_area = format_args!(
                "({},{},{},{})",
                mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom
            ),
            style = format_args!("0x{:08X}", style),
            ex_style = format_args!("0x{:08X}", ex_style),
            "Main window revealed"
        );
    }
}

pub(crate) fn reveal_main_window_impl(win: &tauri::WebviewWindow, source: &'static str) {
    if let Some(state) = win.app_handle().try_state::<AppState>() {
        state.main_visible.store(true, Ordering::Release);
    }

    if win.is_visible().unwrap_or(false) {
        return;
    }

    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = win.hwnd() {
        configure_win32_dark_mode(hwnd.0 as isize);
    }

    if !win.is_maximized().unwrap_or(false) {
        let _ = win.maximize();
    }
    let _ = win.show();
    let _ = win.set_focus();

    let is_maximized = win.is_maximized().unwrap_or(false);
    #[cfg(target_os = "windows")]
    if let Ok(hwnd) = win.hwnd() {
        let hwnd_raw = hwnd.0 as isize;
        configure_win32_dark_mode(hwnd_raw);
        log_win32_window_geometry(hwnd_raw, source, is_maximized);
    }
    #[cfg(not(target_os = "windows"))]
    tracing::info!(source, is_maximized, "Main window revealed");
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
            let web_remix_solver =
                Arc::new(webview_solver::WebView2RemixSolver::new(app.handle().clone()));
            engine.set_web_remix_solver(Some(web_remix_solver));

            #[cfg(target_os = "windows")]
            let mut smtc_controller: Option<Arc<smtc::SmtcController>> = None;
            #[cfg(target_os = "windows")]
            let mut taskbar_toolbar: Option<Arc<taskbar::TaskbarToolbar>> = None;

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
                tracing::info!(%label, "Configuring hidden webview window before first paint");
                if is_main {
                    if let Err(err) = window.set_zoom(saved_zoom_percent as f64 / 100.0) {
                        tracing::warn!(%err, saved_zoom_percent, "Failed to restore saved WebView2 zoom");
                    }
                    let _ = window.set_skip_taskbar(false);
                }

                #[cfg(target_os = "windows")]
                match window.hwnd() {
                    Ok(hwnd) => {
                        let hwnd_raw = hwnd.0 as isize;
                        configure_win32_dark_mode(hwnd_raw);
                        if smtc_controller.is_none() {
                            match smtc::SmtcController::attach(hwnd_raw, Arc::clone(&engine)) {
                                Ok(ctrl) => smtc_controller = Some(Arc::new(ctrl)),
                                Err(err) => tracing::warn!(%err, "Failed to attach Windows SMTC"),
                            }
                        }
                        if is_main && taskbar_toolbar.is_none() {
                            match taskbar::TaskbarToolbar::attach(hwnd_raw, app.handle().clone()) {
                                Ok(tb) => taskbar_toolbar = Some(tb),
                                Err(err) => tracing::warn!(%err, "Failed to attach Windows Taskbar Thumbnail Toolbar"),
                            }
                        }
                    }
                    Err(err) => tracing::warn!(%err, "Failed to read window HWND"),
                }
            }

            let main_visible = Arc::new(AtomicBool::new(true));
            let miniplayer_open = Arc::new(AtomicBool::new(false));

            // Safety fallback: reveal the main window if the frontend fails to invoke reveal_main_window.
            let app_handle_fallback = app.handle().clone();
            let main_visible_fallback = Arc::clone(&main_visible);
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(3000)).await;
                if let Some(win) = app_handle_fallback.get_webview_window("main") {
                    if main_visible_fallback.load(Ordering::Acquire)
                        && !win.is_visible().unwrap_or(false)
                    {
                        tracing::warn!(
                            "Main window still hidden after 3000ms; showing via Rust fallback"
                        );
                        reveal_main_window_impl(&win, "rust-fallback");
                    }
                }
            });

            #[cfg(target_os = "windows")]
            spawn_event_bridge(
                app.handle().clone(),
                Arc::clone(&engine),
                Arc::clone(&main_visible),
                Arc::clone(&miniplayer_open),
                smtc_controller,
            );
            #[cfg(not(target_os = "windows"))]
            spawn_event_bridge(
                app.handle().clone(),
                Arc::clone(&engine),
                Arc::clone(&main_visible),
                Arc::clone(&miniplayer_open),
            );

            // Restore last persisted playback session (paused) with ATV resolution before add-on lookup.
            let engine_for_restore = Arc::clone(&engine);
            tauri::async_runtime::spawn(async move {
                if let Err(err) = engine_for_restore.restore_last_session(true).await {
                    tracing::debug!(%err, "Startup last-session restore skipped");
                }
            });

            let favorites_path = app
                .path()
                .app_local_data_dir()
                .ok()
                .map(|dir| dir.join("local_favorites.json"));
            let favorites = Arc::new(favorites::FavoriteTracker::new(favorites_path));

            // Warm remote YouTube Music liked songs in the background so Taskbar Button 0
            // and Miniplayer immediately reflect accurate liked state on launch.
            if engine.innertube.has_auth() {
                let eng_for_likes = Arc::clone(&engine);
                let favs_for_likes = Arc::clone(&favorites);
                let app_for_likes = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Ok(tracks) = eng_for_likes.get_liked_songs().await {
                        favs_for_likes.set_remote_liked_tracks(&tracks);
                        refresh_taskbar_toolbar(&app_for_likes);
                    }
                });
            }

            let listen_together = Arc::new(bitchord_core::listen_together::ListenTogetherManager::new(
                Arc::clone(&engine),
            ));
            let apple_music = match bitchord_core::apple_music::AppleMusicClient::new() {
                Ok(client) => client,
                Err(err) => {
                    tracing::error!(%err, "Failed to initialize Apple Music client");
                    return Err(Box::new(err));
                }
            };
            app.manage(AppState {
                engine,
                listen_together,
                apple_music,
                favorites,
                #[cfg(target_os = "windows")]
                taskbar: taskbar_toolbar,
                main_visible,
                miniplayer_open,
            });
            refresh_taskbar_toolbar(app.handle());
            if let Err(err) = setup_tray(app) {
                tracing::error!(%err, "Continuing startup without system tray icon");
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                if window.label() == "main" {
                    // Keep background playback alive by hiding to Windows System Tray
                    // and suspending the main WebView2 renderer (normal taskbar minimize is untouched).
                    api.prevent_close();
                    hide_main_to_tray(window.app_handle());
                }
            }
            WindowEvent::Destroyed => {
                if window.label() == "miniplayer" {
                    if let Some(state) = window.app_handle().try_state::<AppState>() {
                        state.miniplayer_open.store(false, Ordering::Release);
                    }
                    tracing::info!("Miniplayer window destroyed and WebView2 released");
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::reveal_main_window,
            commands::open_main_from_miniplayer,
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
            commands::create_local_playlist,
            commands::add_track_to_local_playlist,
            commands::delete_local_playlist,
            commands::add_track_to_youtube_playlist,
            commands::create_youtube_playlist,
            commands::get_user_playlists,
            commands::get_liked_songs,
            commands::get_library_albums,
            commands::get_library_artists,
            commands::get_playlist_tracks,
            commands::set_track_liked,
            commands::get_track_favorite_status,
            commands::toggle_track_favorite,
            commands::sync_local_favorites,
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
        commands::get_apple_artist_art,
        commands::get_apple_album_artwork,
        commands::fetch_apple_media,
        commands::get_listen_together_state,
        commands::get_listen_together_relay_config,
        commands::create_listen_together_room,
        commands::join_listen_together_room,
        commands::leave_listen_together_room,
        commands::update_listen_together_relay_url,
            commands::set_ui_zoom_level,
            commands::check_for_update,
            commands::download_and_install_update,
            commands::get_lyrics_sources_config,
            commands::update_lyrics_sources_config,
        ])
        .build(tauri::generate_context!())
        .expect("error while building BitChord Desktop")
        .run(|app_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    state.engine.shutdown_discord_rpc();
                    state.engine.shutdown_web_remix_solver();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::is_allowed_local_app_url;

    #[test]
    fn miniplayer_navigation_guard_allows_only_local_app_origins() {
        for allowed in [
            "tauri://localhost/index.html?window=miniplayer",
            "http://tauri.localhost/index.html?window=miniplayer",
            "https://tauri.localhost/index.html?window=miniplayer",
            "http://localhost:1420/?window=miniplayer",
            "http://127.0.0.1:1420/?window=miniplayer",
        ] {
            let url = tauri::Url::parse(allowed).unwrap();
            assert!(is_allowed_local_app_url(&url), "expected allowed: {allowed}");
        }

        for blocked in [
            "https://example.com/",
            "https://tauri.localhost.evil.com/",
            "file:///C:/Windows/win.ini",
            "javascript:alert(1)",
        ] {
            let url = tauri::Url::parse(blocked).unwrap();
            assert!(!is_allowed_local_app_url(&url), "expected blocked: {blocked}");
        }
    }
}
