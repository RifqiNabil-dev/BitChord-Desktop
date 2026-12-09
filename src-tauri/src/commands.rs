use serde::Serialize;
use tauri::State;

use bitchord_core::models::{AddonConfig, PlaybackState};
use bitchord_core::CORE_VERSION;

use crate::state::{AppState, IpcError};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfoPayload {
    pub name: String,
    pub core_version: String,
    pub innertube_client_version: String,
    pub installed_addons: usize,
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> Result<AppInfoPayload, IpcError> {
    let addons = state.engine.list_addons()?;
    Ok(AppInfoPayload {
        name: "BitChord".to_string(),
        core_version: CORE_VERSION.to_string(),
        innertube_client_version: state.engine.innertube.client_version().to_string(),
        installed_addons: addons.len(),
    })
}

#[tauri::command]
pub fn get_playback_state(state: State<'_, AppState>) -> PlaybackState {
    state.engine.playback_state()
}

#[tauri::command]
pub fn toggle_playback(state: State<'_, AppState>) -> PlaybackState {
    state.engine.toggle_playback()
}

#[tauri::command]
pub fn set_volume(state: State<'_, AppState>, volume: f32) -> PlaybackState {
    state.engine.set_volume(volume)
}

#[tauri::command]
pub fn list_addons(state: State<'_, AppState>) -> Result<Vec<AddonConfig>, IpcError> {
    state.engine.list_addons().map_err(Into::into)
}

#[tauri::command]
pub async fn install_addon(
    state: State<'_, AppState>,
    manifest_url: String,
) -> Result<AddonConfig, IpcError> {
    state
        .engine
        .install_addon(&manifest_url)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn toggle_addon(
    state: State<'_, AppState>,
    addon_id: String,
    enabled: bool,
) -> Result<bool, IpcError> {
    state
        .engine
        .set_addon_enabled(&addon_id, enabled)
        .map_err(Into::into)
}

#[tauri::command]
pub fn remove_addon(
    state: State<'_, AppState>,
    addon_id: String,
) -> Result<bool, IpcError> {
    state.engine.remove_addon(&addon_id).map_err(Into::into)
}
