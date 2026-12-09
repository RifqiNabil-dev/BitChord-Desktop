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
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => match event {
                    EngineEvent::StateChanged(payload) => {
                        #[cfg(target_os = "windows")]
                        if let Some(ref ctrl) = smtc_controller {
                            ctrl.update_status(payload.status);
                        }
                        let _ = app_for_events.emit("player://state-changed", payload);
                    }
                    EngineEvent::TrackChanged(payload) => {
                        #[cfg(target_os = "windows")]
                        if let Some(ref ctrl) = smtc_controller {
                            ctrl.update_track(payload.as_ref());
                        }
                        let _ = app_for_events.emit("player://track-changed", payload);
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
                    EngineEvent::AudioFormatChanged(payload) => {
                        let _ = app_for_events.emit("player://audio-format-changed", payload);
                    }
                    EngineEvent::PaletteChanged(payload) => {
                        let _ = app_for_events.emit("player://palette-changed", payload);
                    }
                    EngineEvent::QueueChanged(payload) => {
                        let _ = app_for_events.emit("player://queue-changed", payload);
                    }
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::debug!(skipped, "Event bridge lagged behind EngineEvent channel");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    // Lightweight 250ms sample-clock progress emitter while playing so the frontend stays synced
    // without polling IPC commands aggressively.
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(250));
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

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("BitChord")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => {
                if let Some(win) = app.get_webview_window("main") {
                    if win.is_visible().unwrap_or(false) {
                        let _ = win.hide();
                    } else {
                        let _ = win.show();
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                    }
                }
            }
            "quit" => {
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
                    if win.is_visible().unwrap_or(false) {
                        let _ = win.hide();
                    } else {
                        let _ = win.show();
                        let _ = win.unminimize();
                        let _ = win.set_focus();
                    }
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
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

            if let Some(window) = app.get_webview_window("main") {
                #[cfg(target_os = "windows")]
                {
                    if window_vibrancy::apply_mica(&window, Some(true)).is_err() {
                        let _ = window_vibrancy::apply_acrylic(&window, Some((18, 18, 20, 180)));
                    }
                    match window.hwnd() {
                        Ok(hwnd) => match smtc::SmtcController::attach(hwnd.0 as isize, Arc::clone(&engine)) {
                            Ok(ctrl) => smtc_controller = Some(Arc::new(ctrl)),
                            Err(err) => tracing::warn!(%err, "Failed to attach Windows SMTC"),
                        },
                        Err(err) => tracing::warn!(%err, "Failed to read main window HWND for SMTC"),
                    }
                }
                let _ = &window;
            }

            #[cfg(target_os = "windows")]
            spawn_event_bridge(app.handle().clone(), Arc::clone(&engine), smtc_controller);
            #[cfg(not(target_os = "windows"))]
            spawn_event_bridge(app.handle().clone(), Arc::clone(&engine));

            app.manage(AppState { engine });
            setup_tray(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Keep background playback alive by minimizing/hiding to Windows System Tray.
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_home_feed,
            commands::search_tracks,
            commands::get_playback_state,
            commands::play_track,
            commands::play_video_id,
            commands::toggle_playback,
            commands::seek_to,
            commands::set_volume,
            commands::set_muted,
            commands::set_crossfade_seconds,
            commands::get_queue,
            commands::enqueue_next,
            commands::enqueue_end,
            commands::remove_queue_item,
            commands::clear_user_queue,
            commands::set_repeat_mode,
            commands::toggle_shuffle,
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running BitChord Desktop");
}
