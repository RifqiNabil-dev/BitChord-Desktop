use std::sync::Arc;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};
use tracing_subscriber::EnvFilter;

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

fn spawn_event_bridge(app: tauri::AppHandle, engine: Arc<PlayerEngine>) {
    let mut rx = engine.subscribe();
    tauri::async_runtime::spawn(async move {
        while let Ok(event) = rx.recv().await {
            match event {
                EngineEvent::StateChanged(payload) => {
                    let _ = app.emit("player://state-changed", payload);
                }
                EngineEvent::TrackChanged(payload) => {
                    let _ = app.emit("player://track-changed", payload);
                }
                EngineEvent::Progress {
                    position_ms,
                    duration_ms,
                } => {
                    let _ = app.emit(
                        "player://progress",
                        serde_json::json!({
                            "positionMs": position_ms,
                            "durationMs": duration_ms,
                        }),
                    );
                }
                EngineEvent::AudioFormatChanged(payload) => {
                    let _ = app.emit("player://audio-format-changed", payload);
                }
                EngineEvent::PaletteChanged(payload) => {
                    let _ = app.emit("player://palette-changed", payload);
                }
            }
        }
    });
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Show BitChord", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("BitChord")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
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
                    let _ = win.show();
                    let _ = win.set_focus();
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
            spawn_event_bridge(app.handle().clone(), Arc::clone(&engine));
            app.manage(AppState { engine });

            if let Some(window) = app.get_webview_window("main") {
                #[cfg(target_os = "windows")]
                {
                    if window_vibrancy::apply_mica(&window, Some(true)).is_err() {
                        let _ = window_vibrancy::apply_acrylic(&window, Some((18, 18, 20, 180)));
                    }
                    smtc::init_smtc_stub();
                }
                let _ = &window;
            }

            setup_tray(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Keep background playback alive by hiding to tray on close.
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            commands::get_playback_state,
            commands::toggle_playback,
            commands::set_volume,
            commands::list_addons,
            commands::install_addon,
            commands::toggle_addon,
            commands::remove_addon,
        ])
        .run(tauri::generate_context!())
        .expect("error while running BitChord Desktop");
}
