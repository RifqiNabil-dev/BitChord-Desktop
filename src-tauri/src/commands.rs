use serde::{Deserialize, Serialize};
use tauri::State;

use bitchord_core::innertube::{
    AlbumDetail, ArtistDetail, BrowseCategoryPage, CatalogShelf, HomeFeed, MoodCategoryGroup,
    SearchCatalogResult, SearchFilter, SearchSuggestions,
};
use bitchord_core::lyrics::LyricsQuery;
use bitchord_core::models::{
    AddonConfig, AddonResolutionMode, AudioFormatInfo, LyricDocument, PaletteColors, PlaybackState,
    QueueTimeline, RepeatMode, Track,
};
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

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayVideoIdResponse {
    pub track: Track,
    pub audio_format: AudioFormatInfo,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FetchLyricsRequest {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub video_id: Option<String>,
    pub isrc: Option<String>,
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
pub async fn get_home_feed(state: State<'_, AppState>) -> Result<HomeFeed, IpcError> {
    state.engine.innertube.browse_home().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_moods_and_genres(
    state: State<'_, AppState>,
) -> Result<Vec<MoodCategoryGroup>, IpcError> {
    state
        .engine
        .innertube
        .browse_moods_and_genres()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_explore_feed(state: State<'_, AppState>) -> Result<Vec<CatalogShelf>, IpcError> {
    state
        .engine
        .innertube
        .browse_explore()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_browse_category(
    state: State<'_, AppState>,
    browse_id: String,
    params: Option<String>,
    title: Option<String>,
) -> Result<BrowseCategoryPage, IpcError> {
    state
        .engine
        .innertube
        .browse_category(&browse_id, params.as_deref(), title.as_deref())
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_search_suggestions(
    state: State<'_, AppState>,
    query: String,
) -> Result<SearchSuggestions, IpcError> {
    state
        .engine
        .innertube
        .search_suggestions(&query)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn search_tracks(
    state: State<'_, AppState>,
    query: String,
    filter: Option<SearchFilter>,
) -> Result<Vec<Track>, IpcError> {
    state
        .engine
        .innertube
        .search(&query, filter.unwrap_or(SearchFilter::Songs))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn search_catalog(
    state: State<'_, AppState>,
    query: String,
    filter: Option<SearchFilter>,
) -> Result<SearchCatalogResult, IpcError> {
    state
        .engine
        .innertube
        .search_catalog(&query, filter.unwrap_or(SearchFilter::All))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_album_detail(
    state: State<'_, AppState>,
    browse_id: String,
) -> Result<AlbumDetail, IpcError> {
    state
        .engine
        .innertube
        .browse_album(&browse_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_artist_detail(
    state: State<'_, AppState>,
    browse_id: String,
) -> Result<ArtistDetail, IpcError> {
    state
        .engine
        .innertube
        .browse_artist(&browse_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn play_context(
    state: State<'_, AppState>,
    tracks: Vec<Track>,
    start_index: usize,
    shuffle: Option<bool>,
    source_title: Option<String>,
    output_supports_lossless: Option<bool>,
) -> Result<Option<AudioFormatInfo>, IpcError> {
    state
        .engine
        .play_context(
            tracks,
            start_index,
            shuffle.unwrap_or(false),
            source_title.as_deref(),
            output_supports_lossless.unwrap_or(true),
        )
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_playback_state(state: State<'_, AppState>) -> PlaybackState {
    state.engine.playback_state()
}

#[tauri::command]
pub async fn play_track(
    state: State<'_, AppState>,
    track: Track,
    output_supports_lossless: Option<bool>,
) -> Result<AudioFormatInfo, IpcError> {
    state
        .engine
        .play_track(track, output_supports_lossless.unwrap_or(true))
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn play_video_id(
    state: State<'_, AppState>,
    video_id: String,
) -> Result<PlayVideoIdResponse, IpcError> {
    let (track, audio_format) = state.engine.play_video_id(&video_id).await?;
    Ok(PlayVideoIdResponse {
        track,
        audio_format,
    })
}

#[tauri::command]
pub async fn toggle_playback(state: State<'_, AppState>) -> Result<PlaybackState, IpcError> {
    let current = state.engine.playback_state();
    if current.status == bitchord_core::models::PlaybackStatus::Stopped {
        if let Some(track) = current.current_track {
            let _ = state.engine.play_track(track, true).await?;
            return Ok(state.engine.playback_state());
        }
    }
    Ok(state.engine.toggle_playback())
}

#[tauri::command]
pub fn seek_to(state: State<'_, AppState>, position_ms: u64) -> Result<PlaybackState, IpcError> {
    state.engine.seek_to(position_ms).map_err(Into::into)
}

#[tauri::command]
pub fn set_volume(state: State<'_, AppState>, volume: f32) -> PlaybackState {
    state.engine.set_volume(volume)
}

#[tauri::command]
pub fn set_muted(state: State<'_, AppState>, muted: bool) -> PlaybackState {
    state.engine.set_muted(muted)
}

#[tauri::command]
pub fn set_crossfade_seconds(state: State<'_, AppState>, seconds: f32) -> PlaybackState {
    state.engine.set_crossfade_seconds(seconds)
}

#[tauri::command]
pub fn get_queue(state: State<'_, AppState>) -> QueueTimeline {
    state.engine.queue_snapshot()
}

#[tauri::command]
pub fn enqueue_next(state: State<'_, AppState>, track: Track) -> QueueTimeline {
    state.engine.play_next(track)
}

#[tauri::command]
pub fn enqueue_end(state: State<'_, AppState>, track: Track) -> QueueTimeline {
    state.engine.add_to_queue(track)
}

#[tauri::command]
pub fn remove_queue_item(state: State<'_, AppState>, queue_entry_id: String) -> QueueTimeline {
    state.engine.remove_queue_item(&queue_entry_id)
}

#[tauri::command]
pub fn clear_user_queue(state: State<'_, AppState>) -> QueueTimeline {
    state.engine.clear_user_queue()
}

#[tauri::command]
pub fn set_repeat_mode(state: State<'_, AppState>, mode: RepeatMode) -> QueueTimeline {
    state.engine.set_repeat_mode(mode)
}

#[tauri::command]
pub fn toggle_shuffle(state: State<'_, AppState>) -> QueueTimeline {
    state.engine.toggle_shuffle()
}

#[tauri::command]
pub async fn play_next_track(
    state: State<'_, AppState>,
) -> Result<Option<AudioFormatInfo>, IpcError> {
    state
        .engine
        .play_next_in_queue(true)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn play_previous_track(
    state: State<'_, AppState>,
) -> Result<Option<AudioFormatInfo>, IpcError> {
    state
        .engine
        .play_previous_in_queue(true)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn jump_to_queue_index(
    state: State<'_, AppState>,
    index: usize,
) -> Result<Option<AudioFormatInfo>, IpcError> {
    state
        .engine
        .jump_to_queue_index(index, true)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn fetch_lyrics(
    state: State<'_, AppState>,
    request: FetchLyricsRequest,
) -> Result<Option<LyricDocument>, IpcError> {
    let query = LyricsQuery {
        title: request.title,
        artist: request.artist,
        album: request.album,
        duration_ms: request.duration_ms,
        video_id: request.video_id,
        isrc: request.isrc,
    };
    state.engine.fetch_lyrics(&query).await.map_err(Into::into)
}

#[tauri::command]
pub async fn extract_track_palette(
    state: State<'_, AppState>,
    artwork_url: String,
) -> Result<PaletteColors, IpcError> {
    state
        .engine
        .extract_palette_for_url(&artwork_url)
        .await
        .map_err(Into::into)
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
pub fn reorder_addons(
    state: State<'_, AppState>,
    ordered_ids: Vec<String>,
) -> Result<(), IpcError> {
    state
        .engine
        .reorder_addons(&ordered_ids)
        .map_err(Into::into)
}

#[tauri::command]
pub fn remove_addon(
    state: State<'_, AppState>,
    addon_id: String,
) -> Result<bool, IpcError> {
    state.engine.remove_addon(&addon_id).map_err(Into::into)
}

#[tauri::command]
pub fn set_addon_quality(
    state: State<'_, AppState>,
    addon_id: String,
    quality: Option<String>,
) -> Result<bool, IpcError> {
    state
        .engine
        .set_addon_quality(&addon_id, quality.as_deref())
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_addon_resolution_mode(
    state: State<'_, AppState>,
) -> Result<AddonResolutionMode, IpcError> {
    state.engine.addon_resolution_mode().map_err(Into::into)
}

#[tauri::command]
pub fn set_addon_resolution_mode(
    state: State<'_, AppState>,
    mode: AddonResolutionMode,
) -> Result<AddonResolutionMode, IpcError> {
    state
        .engine
        .set_addon_resolution_mode(mode)
        .map_err(Into::into)
}

#[tauri::command]
pub async fn upgrade_current_track_to_lossless(
    state: State<'_, AppState>,
    output_supports_lossless: Option<bool>,
) -> Result<AudioFormatInfo, IpcError> {
    state
        .engine
        .upgrade_current_track_to_lossless(output_supports_lossless.unwrap_or(true))
        .await
        .map_err(Into::into)
}
