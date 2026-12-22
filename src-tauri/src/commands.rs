use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State, Url, WebviewUrl, WebviewWindowBuilder};

use bitchord_core::innertube::{
    AlbumDetail, ArtistDetail, BrowseCategoryPage, CatalogItem, CatalogShelf, HomeFeed,
    MoodCategoryGroup, SearchCatalogResult, SearchFilter, SearchSuggestions, WEB_USER_AGENT,
};
use bitchord_core::apple_music::{AppleAlbumArtwork, AppleArtistArt};
use bitchord_core::listen_together::ListenTogetherState;
use bitchord_core::lyrics::LyricsQuery;
use bitchord_core::models::{
    AddonConfig, AddonResolutionMode, AudioFormatInfo, AudioOutputDevice, BackupImportSummary,
    DiscordRpcSettings, DiscordRpcStatus, DspSettings, LocalFolder, LocalLibrarySettings,
    LocalPlaylist, LocalScanSummary, LocalTrack, LyricDocument, LyricsSourcesConfig,
    NetworkShareConfig, PaletteColors, PlaybackState, QueueTimeline, RepeatMode, ReplayStats,
    SpotifyAuthStatus, SpotifyPlaylist, SpotifySyncSummary, Track, UiContentPreferences,
    YouTubeAccountSummary, YouTubeAuthStatus,
};
use bitchord_core::CORE_VERSION;

use crate::state::{AppState, IpcError};

const YTM_LOGIN_WINDOW_LABEL: &str = "ytm-login";
const YTM_LOGIN_URL: &str =
    "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
const YTM_ADD_ACCOUNT_URL: &str =
    "https://accounts.google.com/AddSession?service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
const YTM_MUSIC_URL: &str = "https://music.youtube.com";
const YTM_WWW_URL: &str = "https://www.youtube.com";
const AUTH_CHANGED_EVENT: &str = "auth://youtube-changed";
const SPOTIFY_LOGIN_WINDOW_LABEL: &str = "spotify-login";
const SPOTIFY_LOGIN_URL: &str =
    "https://accounts.spotify.com/en/login?continue=https%3A%2F%2Fopen.spotify.com%2F";
const SPOTIFY_OPEN_URL: &str = "https://open.spotify.com";
const SPOTIFY_AUTH_CHANGED_EVENT: &str = "auth://spotify-changed";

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
pub async fn get_home_feed_continuation(
    state: State<'_, AppState>,
    continuation: String,
) -> Result<HomeFeed, IpcError> {
    state
        .engine
        .innertube
        .browse_home_continuation(&continuation)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_moods_and_genres(
    state: State<'_, AppState>,
) -> Result<Vec<MoodCategoryGroup>, IpcError> {
    state
        .engine
        .get_moods_and_genres()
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
            let resume_pos_ms = current.position_ms;
            let _ = state.engine.play_track(track, true).await?;
            if resume_pos_ms > 0 {
                let _ = state.engine.seek_to(resume_pos_ms);
            }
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
pub fn list_audio_output_devices(
    state: State<'_, AppState>,
) -> Result<Vec<AudioOutputDevice>, IpcError> {
    state
        .engine
        .list_audio_output_devices()
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_audio_output_device(
    state: State<'_, AppState>,
    device_name: Option<String>,
) -> Result<Option<String>, IpcError> {
    state
        .engine
        .set_audio_output_device(device_name)
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_dsp_settings(state: State<'_, AppState>) -> Result<DspSettings, IpcError> {
    state.engine.get_dsp_settings().map_err(Into::into)
}

#[tauri::command]
pub fn update_dsp_settings(
    state: State<'_, AppState>,
    settings: DspSettings,
) -> Result<DspSettings, IpcError> {
    state
        .engine
        .update_dsp_settings(settings)
        .map_err(Into::into)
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
    let snapshot = state.engine.toggle_shuffle();
    let status = state.engine.playback_state().status;
    if matches!(
        status,
        bitchord_core::models::PlaybackStatus::Playing
            | bitchord_core::models::PlaybackStatus::Paused
    ) {
        let engine = Arc::clone(&state.engine);
        tauri::async_runtime::spawn(async move {
            if let Err(err) = engine.prebuffer_next_in_queue(true).await {
                tracing::debug!(%err, "Standby Deck pre-buffer refresh after shuffle skipped");
            }
        });
    }
    snapshot
}

#[tauri::command]
pub async fn set_autoplay_enabled(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<QueueTimeline, IpcError> {
    state
        .engine
        .set_autoplay_enabled(enabled)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn refresh_autoplay_queue(
    state: State<'_, AppState>,
) -> Result<QueueTimeline, IpcError> {
    state
        .engine
        .refresh_autoplay_queue()
        .await
        .map_err(Into::into)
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

#[tauri::command]
pub async fn switch_current_track_to_youtube(
    state: State<'_, AppState>,
) -> Result<AudioFormatInfo, IpcError> {
    state
        .engine
        .switch_current_track_to_youtube()
        .await
        .map_err(Into::into)
}

const YOUTUBE_LOGIN_ALLOWED_HOSTS: &[&str] = &[
    "accounts.google.com",
    "accounts.youtube.com",
    "music.youtube.com",
    "www.youtube.com",
    "youtube.com",
    "consent.youtube.com",
];

const SPOTIFY_LOGIN_ALLOWED_HOSTS: &[&str] = &[
    "accounts.spotify.com",
    "open.spotify.com",
    "login.spotify.com",
    "www.spotify.com",
];

fn is_allowed_oauth_navigation(url: &Url, allowed_hosts: &[&str]) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    allowed_hosts.iter().any(|allowed| normalized == *allowed)
}

#[tauri::command]
pub async fn open_youtube_login(
    app: AppHandle,
    state: State<'_, AppState>,
    add_account: Option<bool>,
) -> Result<(), IpcError> {
    let is_add = add_account.unwrap_or(false);
    if let Some(existing) = app.get_webview_window(YTM_LOGIN_WINDOW_LABEL) {
        if is_add {
            let _ = existing.close();
        } else {
            let _ = existing.unminimize();
            let _ = existing.show();
            let _ = existing.set_focus();
            return Ok(());
        }
    }

    let target_url_str = if is_add {
        YTM_ADD_ACCOUNT_URL
    } else {
        YTM_LOGIN_URL
    };
    let login_url = Url::parse(target_url_str).map_err(|e| IpcError {
        code: "INVALID_INPUT".to_string(),
        message: format!("Invalid login URL: {e}"),
    })?;

    // Use an isolated incognito WebView2 profile so adding another Google account
    // always starts with a clean cookie jar without clobbering saved sessions in SQLite.
    WebviewWindowBuilder::new(&app, YTM_LOGIN_WINDOW_LABEL, WebviewUrl::External(login_url))
        .title(if is_add {
            "Add YouTube Music Account"
        } else {
            "Sign in to YouTube Music"
        })
        .inner_size(520.0, 720.0)
        .decorations(true)
        .incognito(true)
        .center()
        .user_agent(WEB_USER_AGENT)
        .on_navigation(|url| {
            let allowed = is_allowed_oauth_navigation(url, YOUTUBE_LOGIN_ALLOWED_HOSTS);
            if !allowed {
                tracing::warn!(
                    scheme = %url.scheme(),
                    host = ?url.host_str(),
                    "Blocked external navigation in YouTube login window"
                );
            }
            allowed
        })
        .build()
        .map_err(|e| IpcError {
            code: "WINDOW_ERROR".to_string(),
            message: format!("Failed to open YouTube Music login window: {e}"),
        })?;

    let app_handle = app.clone();
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn(async move {
        let music_url = Url::parse(YTM_MUSIC_URL).expect("valid music url");
        let www_url = Url::parse(YTM_WWW_URL).expect("valid youtube url");
        let mut ticker = tokio::time::interval(Duration::from_millis(800));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            ticker.tick().await;
            let Some(win) = app_handle.get_webview_window(YTM_LOGIN_WINDOW_LABEL) else {
                break;
            };

            let mut cookie_map: BTreeMap<String, String> = BTreeMap::new();
            if let Ok(www_cookies) = win.cookies_for_url(www_url.clone()) {
                for c in www_cookies {
                    let name = c.name().trim();
                    let val = c.value().trim();
                    if !name.is_empty() && !val.is_empty() {
                        cookie_map.insert(name.to_string(), val.to_string());
                    }
                }
            }
            if let Ok(music_cookies) = win.cookies_for_url(music_url.clone()) {
                for c in music_cookies {
                    let name = c.name().trim();
                    let val = c.value().trim();
                    if !name.is_empty() && !val.is_empty() {
                        cookie_map.insert(name.to_string(), val.to_string());
                    }
                }
            }

            let has_sapisid = cookie_map.contains_key("SAPISID")
                || cookie_map.contains_key("__Secure-3PAPISID");
            let has_sid = cookie_map.contains_key("SID");

            if has_sapisid && has_sid {
                let cookie_header = cookie_map
                    .iter()
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join("; ");

                match engine.set_youtube_auth(cookie_header, None).await {
                    Ok(status) => {
                        let _ = win.close();
                        let _ = app_handle.emit(AUTH_CHANGED_EVENT, status);
                        break;
                    }
                    Err(err) => {
                        tracing::warn!(%err, "Failed to persist captured YouTube Music cookies");
                    }
                }
            }
        }
    });

    Ok(())
}

#[tauri::command]
pub async fn get_youtube_auth_status(
    state: State<'_, AppState>,
) -> Result<YouTubeAuthStatus, IpcError> {
    state
        .engine
        .get_youtube_auth_status()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn list_youtube_accounts(
    state: State<'_, AppState>,
) -> Result<Vec<YouTubeAccountSummary>, IpcError> {
    state.engine.list_youtube_accounts().map_err(Into::into)
}

#[tauri::command]
pub async fn switch_youtube_account(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> Result<YouTubeAuthStatus, IpcError> {
    let status = state.engine.switch_youtube_account(&account_id).await?;
    let _ = app.emit(AUTH_CHANGED_EVENT, &status);
    Ok(status)
}

#[tauri::command]
pub async fn remove_youtube_account(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
) -> Result<YouTubeAuthStatus, IpcError> {
    let status = state.engine.remove_youtube_account(&account_id).await?;
    let _ = app.emit(AUTH_CHANGED_EVENT, &status);
    Ok(status)
}

#[tauri::command]
pub fn logout_youtube(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<YouTubeAuthStatus, IpcError> {
    let status = state.engine.clear_youtube_auth()?;
    let _ = app.emit(AUTH_CHANGED_EVENT, &status);
    Ok(status)
}

#[tauri::command]
pub async fn open_spotify_login(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), IpcError> {
    if let Some(existing) = app.get_webview_window(SPOTIFY_LOGIN_WINDOW_LABEL) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let login_url = Url::parse(SPOTIFY_LOGIN_URL).map_err(|e| IpcError {
        code: "INVALID_INPUT".to_string(),
        message: format!("Invalid Spotify login URL: {e}"),
    })?;

    WebviewWindowBuilder::new(
        &app,
        SPOTIFY_LOGIN_WINDOW_LABEL,
        WebviewUrl::External(login_url),
    )
    .title("Sign in to Spotify")
    .inner_size(520.0, 720.0)
    .decorations(true)
    .incognito(true)
    .center()
    .user_agent(WEB_USER_AGENT)
    .on_navigation(|url| {
        let allowed = is_allowed_oauth_navigation(url, SPOTIFY_LOGIN_ALLOWED_HOSTS);
        if !allowed {
            tracing::warn!(
                scheme = %url.scheme(),
                host = ?url.host_str(),
                "Blocked external navigation in Spotify login window"
            );
        }
        allowed
    })
    .build()
    .map_err(|e| IpcError {
        code: "WINDOW_ERROR".to_string(),
        message: format!("Failed to open Spotify login window: {e}"),
    })?;

    let app_handle = app.clone();
    let engine = Arc::clone(&state.engine);
    tauri::async_runtime::spawn(async move {
        let open_url = Url::parse(SPOTIFY_OPEN_URL).expect("valid spotify open url");
        let mut ticker = tokio::time::interval(Duration::from_millis(800));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            ticker.tick().await;
            let Some(win) = app_handle.get_webview_window(SPOTIFY_LOGIN_WINDOW_LABEL) else {
                break;
            };

            let mut captured_sp_dc: Option<String> = None;
            if let Ok(cookies) = win.cookies_for_url(open_url.clone()) {
                for c in cookies {
                    if c.name().trim() == "sp_dc" {
                        let val = c.value().trim();
                        if !val.is_empty() {
                            captured_sp_dc = Some(val.to_string());
                            break;
                        }
                    }
                }
            }

            if let Some(sp_dc) = captured_sp_dc {
                match engine.set_spotify_auth(sp_dc).await {
                    Ok(status) => {
                        let _ = win.close();
                        let _ = app_handle.emit(SPOTIFY_AUTH_CHANGED_EVENT, status);
                        break;
                    }
                    Err(err) => {
                        tracing::warn!(%err, "Failed to persist captured Spotify sp_dc cookie");
                    }
                }
            }
        }
    });

    Ok(())
}

#[tauri::command]
pub async fn get_spotify_auth_status(
    state: State<'_, AppState>,
) -> Result<SpotifyAuthStatus, IpcError> {
    state
        .engine
        .get_spotify_auth_status()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn logout_spotify(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SpotifyAuthStatus, IpcError> {
    let status = state.engine.clear_spotify_auth()?;
    let _ = app.emit(SPOTIFY_AUTH_CHANGED_EVENT, &status);
    Ok(status)
}

#[tauri::command]
pub async fn list_spotify_playlists(
    state: State<'_, AppState>,
) -> Result<Vec<SpotifyPlaylist>, IpcError> {
    state
        .engine
        .list_spotify_playlists()
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn sync_spotify_playlist(
    state: State<'_, AppState>,
    spotify_playlist_id: String,
    title: Option<String>,
    description: Option<String>,
    thumbnail_url: Option<String>,
) -> Result<SpotifySyncSummary, IpcError> {
    state
        .engine
        .sync_spotify_playlist(
            &spotify_playlist_id,
            title.as_deref(),
            description.as_deref(),
            thumbnail_url.as_deref(),
        )
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn list_local_playlists(state: State<'_, AppState>) -> Result<Vec<LocalPlaylist>, IpcError> {
    state.engine.list_local_playlists().map_err(Into::into)
}

#[tauri::command]
pub fn create_local_playlist(
    state: State<'_, AppState>,
    title: String,
    description: Option<String>,
    initial_tracks: Vec<Track>,
) -> Result<LocalPlaylist, IpcError> {
    state
        .engine
        .create_local_playlist(&title, description.as_deref(), &initial_tracks)
        .map_err(Into::into)
}

#[tauri::command]
pub fn add_track_to_local_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track: Track,
) -> Result<LocalPlaylist, IpcError> {
    state
        .engine
        .add_track_to_local_playlist(&playlist_id, &track)
        .map_err(Into::into)
}

#[tauri::command]
pub fn delete_local_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<bool, IpcError> {
    state
        .engine
        .delete_local_playlist(&playlist_id)
        .map_err(Into::into)
}

#[tauri::command]
pub async fn add_track_to_youtube_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    video_id: String,
) -> Result<(), IpcError> {
    state
        .engine
        .add_track_to_youtube_playlist(&playlist_id, &video_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn create_youtube_playlist(
    state: State<'_, AppState>,
    title: String,
    description: Option<String>,
    privacy_status: Option<String>,
    video_ids: Vec<String>,
) -> Result<String, IpcError> {
    state
        .engine
        .create_youtube_playlist(
            &title,
            description.as_deref(),
            privacy_status.as_deref(),
            &video_ids,
        )
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn get_user_playlists(
    state: State<'_, AppState>,
) -> Result<Vec<CatalogItem>, IpcError> {
    state.engine.get_user_playlists().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_liked_songs(state: State<'_, AppState>) -> Result<Vec<Track>, IpcError> {
    state.engine.get_liked_songs().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_library_albums(
    state: State<'_, AppState>,
) -> Result<Vec<CatalogItem>, IpcError> {
    state.engine.get_library_albums().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_library_artists(
    state: State<'_, AppState>,
) -> Result<Vec<CatalogItem>, IpcError> {
    state.engine.get_library_artists().await.map_err(Into::into)
}

#[tauri::command]
pub async fn get_playlist_tracks(
    state: State<'_, AppState>,
    browse_id: String,
) -> Result<Vec<Track>, IpcError> {
    state
        .engine
        .get_playlist_tracks(&browse_id)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn set_track_liked(
    app: AppHandle,
    state: State<'_, AppState>,
    video_id: String,
    liked: bool,
) -> Result<(), IpcError> {
    state.engine.set_track_liked(&video_id, liked).await?;
    state.favorites.mark_remote_liked(&video_id, liked);
    crate::refresh_taskbar_toolbar(&app);
    crate::emit_to_active_player_windows(
        &app,
        &state.main_visible,
        &state.miniplayer_open,
        "player://favorite-changed",
        crate::favorites::FavoriteChangedPayload {
            video_id,
            liked,
            signed_in: true,
            track: None,
        },
    );
    Ok(())
}

#[tauri::command]
pub fn get_track_favorite_status(
    state: State<'_, AppState>,
    video_id: String,
) -> crate::favorites::FavoriteStatusPayload {
    let trimmed = video_id.trim().to_string();
    let signed_in = crate::favorites::FavoriteTracker::uses_remote_likes(&state.engine, &trimmed);
    let liked = if trimmed.is_empty() {
        false
    } else {
        state.favorites.is_liked(&state.engine, &trimmed)
    };
    crate::favorites::FavoriteStatusPayload {
        video_id: trimmed,
        liked,
        signed_in,
    }
}

#[tauri::command]
pub async fn toggle_track_favorite(
    app: AppHandle,
    state: State<'_, AppState>,
    track: Track,
) -> Result<crate::favorites::FavoriteChangedPayload, IpcError> {
    crate::toggle_favorite_and_broadcast(&app, &state, track)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn sync_local_favorites(
    app: AppHandle,
    state: State<'_, AppState>,
    tracks: Vec<Track>,
    replace: Option<bool>,
) -> Vec<Track> {
    let saved = if replace.unwrap_or(false) {
        state.favorites.replace_local_favorites(tracks)
    } else {
        state.favorites.sync_local_favorites(tracks)
    };
    crate::refresh_taskbar_toolbar(&app);
    if replace.unwrap_or(false) && state.miniplayer_open.load(std::sync::atomic::Ordering::Acquire)
    {
        let _ = app.emit_to(
            "miniplayer",
            "player://favorites-resync",
            crate::favorites::FavoritesResyncPayload {
                signed_in: state.engine.innertube.has_auth(),
                local_favorites: saved.clone(),
            },
        );
    }
    saved
}

#[tauri::command]
pub fn get_discord_rpc_settings(
    state: State<'_, AppState>,
) -> Result<DiscordRpcSettings, IpcError> {
    state.engine.get_discord_rpc_settings().map_err(Into::into)
}

#[tauri::command]
pub fn update_discord_rpc_settings(
    state: State<'_, AppState>,
    settings: DiscordRpcSettings,
) -> Result<DiscordRpcSettings, IpcError> {
    state
        .engine
        .update_discord_rpc_settings(settings)
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_discord_rpc_status(state: State<'_, AppState>) -> DiscordRpcStatus {
    state.engine.get_discord_rpc_status()
}

#[tauri::command]
pub fn get_replay_stats(
    state: State<'_, AppState>,
    year: Option<i32>,
) -> Result<ReplayStats, IpcError> {
    state.engine.get_replay_stats(year).map_err(Into::into)
}

#[tauri::command]
pub fn export_backup_data(
    state: State<'_, AppState>,
    include_addons: Option<bool>,
) -> Result<String, IpcError> {
    state
        .engine
        .export_backup_json_with_options(include_addons.unwrap_or(false))
        .map_err(Into::into)
}

#[tauri::command]
pub fn import_backup_data(
    state: State<'_, AppState>,
    json_str: String,
) -> Result<BackupImportSummary, IpcError> {
    state
        .engine
        .import_backup_json(&json_str)
        .map_err(Into::into)
}

#[tauri::command]
pub fn list_local_folders(state: State<'_, AppState>) -> Result<Vec<LocalFolder>, IpcError> {
    state.engine.list_local_folders().map_err(Into::into)
}

#[tauri::command]
pub fn add_local_folder(
    state: State<'_, AppState>,
    path: String,
    name: Option<String>,
) -> Result<LocalFolder, IpcError> {
    state
        .engine
        .add_local_folder(&path, name.as_deref())
        .map_err(Into::into)
}

#[tauri::command]
pub fn remove_local_folder(
    state: State<'_, AppState>,
    folder_id: String,
) -> Result<bool, IpcError> {
    state
        .engine
        .remove_local_folder(&folder_id)
        .map_err(Into::into)
}

#[tauri::command]
pub fn configure_network_share(
    state: State<'_, AppState>,
    config: NetworkShareConfig,
) -> Result<LocalFolder, IpcError> {
    state
        .engine
        .configure_network_share(config)
        .map_err(Into::into)
}

#[tauri::command]
pub async fn scan_local_library(
    state: State<'_, AppState>,
    folder_id: Option<String>,
) -> Result<LocalScanSummary, IpcError> {
    state
        .engine
        .scan_local_library(folder_id.as_deref())
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_local_tracks(
    state: State<'_, AppState>,
    filter_non_music: Option<bool>,
) -> Result<Vec<LocalTrack>, IpcError> {
    state
        .engine
        .get_local_tracks(filter_non_music)
        .map_err(Into::into)
}

#[tauri::command]
pub fn get_local_library_settings(
    state: State<'_, AppState>,
) -> Result<LocalLibrarySettings, IpcError> {
    state
        .engine
        .get_local_library_settings()
        .map_err(Into::into)
}

#[tauri::command]
pub fn set_local_filter_non_music(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<LocalLibrarySettings, IpcError> {
    state
        .engine
        .set_local_filter_non_music(enabled)
        .map_err(Into::into)
}

#[cfg(target_os = "windows")]
fn pick_folder_windows(owner_hwnd_raw: Option<isize>) -> Result<Option<String>, IpcError> {
    use core::ffi::c_void;
    use windows::core::w;
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
        SIGDN_FILESYSPATH,
    };

    unsafe {
        let hr_init = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let should_uninit = hr_init.is_ok();

        struct ComGuard(bool);
        impl Drop for ComGuard {
            fn drop(&mut self) {
                if self.0 {
                    unsafe { CoUninitialize() };
                }
            }
        }
        let _guard = ComGuard(should_uninit);

        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)
            .map_err(|e| IpcError {
                code: "DIALOG_ERROR".to_string(),
                message: format!("Failed to create Windows folder picker: {e}"),
            })?;

        let mut opts = dialog.GetOptions().map_err(|e| IpcError {
            code: "DIALOG_ERROR".to_string(),
            message: format!("Failed to read folder picker options: {e}"),
        })?;
        opts |= FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST;
        dialog.SetOptions(opts).map_err(|e| IpcError {
            code: "DIALOG_ERROR".to_string(),
            message: format!("Failed to configure folder picker options: {e}"),
        })?;
        let _ = dialog.SetTitle(w!("Select Local Music Folder"));

        let owner = owner_hwnd_raw
            .map(|raw| HWND(raw as *mut c_void))
            .unwrap_or_default();

        match dialog.Show(owner) {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(e) => {
                return Err(IpcError {
                    code: "DIALOG_ERROR".to_string(),
                    message: format!("Folder picker failed: {e}"),
                });
            }
        }

        let item = dialog.GetResult().map_err(|e| IpcError {
            code: "DIALOG_ERROR".to_string(),
            message: format!("Failed to read selected folder: {e}"),
        })?;
        let raw_path = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(|e| IpcError {
                code: "DIALOG_ERROR".to_string(),
                message: format!("Failed to read folder path: {e}"),
            })?;

        let path_string = raw_path.to_string().map_err(|e| IpcError {
            code: "DIALOG_ERROR".to_string(),
            message: format!("Invalid UTF-16 folder path: {e}"),
        })?;
        CoTaskMemFree(Some(raw_path.0 as *const c_void));

        let trimmed = path_string.trim().to_string();
        if trimmed.is_empty() {
            Ok(None)
        } else {
            Ok(Some(trimmed))
        }
    }
}

#[tauri::command]
pub async fn pick_local_folder(app: AppHandle) -> Result<Option<String>, IpcError> {
    #[cfg(target_os = "windows")]
    {
        let owner_hwnd = app
            .get_webview_window("main")
            .and_then(|win| win.hwnd().ok())
            .map(|h| h.0 as isize);

        tokio::task::spawn_blocking(move || pick_folder_windows(owner_hwnd))
            .await
            .map_err(|e| IpcError {
                code: "DIALOG_ERROR".to_string(),
                message: format!("Folder picker thread failed: {e}"),
            })?
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
        Ok(None)
    }
}

#[tauri::command]
pub fn get_ui_content_preferences(
    state: State<'_, AppState>,
) -> Result<UiContentPreferences, IpcError> {
    state
        .engine
        .get_ui_content_preferences()
        .map_err(Into::into)
}

#[tauri::command]
pub fn update_ui_content_preferences(
    app: AppHandle,
    state: State<'_, AppState>,
    preferences: UiContentPreferences,
) -> Result<UiContentPreferences, IpcError> {
    let saved = state.engine.update_ui_content_preferences(preferences)?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_zoom(saved.ui_zoom_percent as f64 / 100.0);
    }
    crate::refresh_taskbar_toolbar(&app);
    if state.miniplayer_open.load(std::sync::atomic::Ordering::Acquire) {
        let _ = app.emit_to("miniplayer", "ui://preferences-changed", &saved);
    }
    Ok(saved)
}

/// Apple Music editorial artist art (photo, logo, accent). Returns an empty payload when disabled.
#[tauri::command]
pub async fn get_apple_artist_art(
    state: State<'_, AppState>,
    artist_name: String,
) -> Result<AppleArtistArt, IpcError> {
    let prefs = state.engine.get_ui_content_preferences()?;
    if !prefs.apple_artist_art {
        return Ok(AppleArtistArt {
            artist_name,
            ..Default::default()
        });
    }
    state
        .apple_music
        .get_artist_art(&state.engine.db, &artist_name)
        .await
        .map_err(Into::into)
}

/// Apple Music animated (motion) album artwork. Returns an empty payload when disabled.
#[tauri::command]
pub async fn get_apple_album_artwork(
    state: State<'_, AppState>,
    album_title: String,
    artist_name: String,
) -> Result<AppleAlbumArtwork, IpcError> {
    let prefs = state.engine.get_ui_content_preferences()?;
    if !prefs.apple_animated_artwork {
        return Ok(AppleAlbumArtwork {
            album_title,
            artist_name,
            ..Default::default()
        });
    }
    state
        .apple_music
        .get_album_artwork(&state.engine.db, &album_title, &artist_name)
        .await
        .map_err(Into::into)
}

/// Maximum bytes accepted from a single Apple Music HLS manifest or fMP4 segment fetch.
const MAX_APPLE_MEDIA_BYTES: usize = 16 * 1024 * 1024;

/// Strictly allowlists HTTPS Apple media hosts (`.apple.com` / `.mzstatic.com`) without
/// credentials, non-443 ports, or IP literals, preventing SSRF or arbitrary proxying.
pub(crate) fn is_allowed_apple_media_url(raw: &str) -> bool {
    let Ok(url) = Url::parse(raw.trim()) else {
        return false;
    };
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if let Some(port) = url.port() {
        if port != 443 {
            return false;
        }
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let normalized = host.trim_end_matches('.').to_ascii_lowercase();
    if normalized.is_empty()
        || !normalized.is_ascii()
        || normalized.starts_with('.')
        || normalized.contains("..")
    {
        return false;
    }
    normalized.ends_with(".apple.com") || normalized.ends_with(".mzstatic.com")
}

/// Validates an optional HTTP `Range` header of the form `bytes=<start>-<end?>`.
pub(crate) fn is_valid_byte_range_header(raw: &str) -> bool {
    let Some(spec) = raw.trim().strip_prefix("bytes=") else {
        return false;
    };
    let Some((start, end)) = spec.split_once('-') else {
        return false;
    };
    if start.is_empty() || !start.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if !end.is_empty() && !end.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    if let (Ok(s), Ok(e)) = (start.parse::<u64>(), end.parse::<u64>()) {
        if e < s {
            return false;
        }
    }
    true
}

fn apple_media_http_client() -> Result<&'static reqwest::Client, IpcError> {
    static CLIENT: std::sync::OnceLock<Result<reqwest::Client, String>> =
        std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(12))
                .user_agent(WEB_USER_AGENT)
                .redirect(reqwest::redirect::Policy::custom(|attempt| {
                    if attempt.previous().len() >= 5 {
                        attempt.error("too many redirects")
                    } else if is_allowed_apple_media_url(attempt.url().as_str()) {
                        attempt.follow()
                    } else {
                        attempt.error("redirect to disallowed host")
                    }
                }))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|msg| IpcError {
            code: "NETWORK_ERROR".to_string(),
            message: format!("Failed to initialize Apple media HTTP client: {msg}"),
        })
}

/// Strictly allowlisted Apple Music HLS manifest / segment fetcher for WebView2 `MotionArtwork`.
/// Bypasses browser CORS `OPTIONS` preflights on `Range` requests while rejecting all non-Apple hosts.
#[tauri::command]
pub async fn fetch_apple_media(
    url: String,
    range: Option<String>,
) -> Result<tauri::ipc::Response, IpcError> {
    if !is_allowed_apple_media_url(&url) {
        return Err(IpcError {
            code: "INVALID_INPUT".to_string(),
            message: "URL is not an allowed Apple Music media host.".to_string(),
        });
    }

    let range_header = match range.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(r) => {
            if !is_valid_byte_range_header(r) {
                return Err(IpcError {
                    code: "INVALID_INPUT".to_string(),
                    message: "Invalid byte Range header.".to_string(),
                });
            }
            Some(r.to_string())
        }
        None => None,
    };

    let client = apple_media_http_client()?;
    let mut req = client.get(url.trim());
    if let Some(ref r) = range_header {
        req = req.header(reqwest::header::RANGE, r);
    }

    let mut resp = req.send().await.map_err(|e| IpcError {
        code: "NETWORK_ERROR".to_string(),
        message: format!("Apple media fetch failed: {e}"),
    })?;

    let status = resp.status();
    if !status.is_success() {
        return Err(IpcError {
            code: "NETWORK_ERROR".to_string(),
            message: format!("Apple media HTTP {}", status.as_u16()),
        });
    }

    if resp
        .content_length()
        .is_some_and(|len| len > MAX_APPLE_MEDIA_BYTES as u64)
    {
        return Err(IpcError {
            code: "NETWORK_ERROR".to_string(),
            message: "Apple media payload exceeded maximum allowed size.".to_string(),
        });
    }

    let cap = resp
        .content_length()
        .map_or(0, |len| (len as usize).min(MAX_APPLE_MEDIA_BYTES));
    let mut bytes = Vec::with_capacity(cap);
    while let Some(chunk) = resp.chunk().await.map_err(|e| IpcError {
        code: "NETWORK_ERROR".to_string(),
        message: format!("Failed to read Apple media stream: {e}"),
    })? {
        if bytes.len().saturating_add(chunk.len()) > MAX_APPLE_MEDIA_BYTES {
            return Err(IpcError {
                code: "NETWORK_ERROR".to_string(),
                message: "Apple media payload exceeded maximum allowed size.".to_string(),
            });
        }
        bytes.extend_from_slice(&chunk);
    }

    Ok(tauri::ipc::Response::new(bytes))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ListenTogetherRelayConfig {
    pub custom_url: Option<String>,
    pub effective_url: String,
}

fn relay_config(state: &AppState) -> Result<ListenTogetherRelayConfig, IpcError> {
    Ok(ListenTogetherRelayConfig {
        custom_url: state.listen_together.custom_relay_url()?,
        effective_url: state.listen_together.effective_relay_url()?,
    })
}

#[tauri::command]
pub fn get_listen_together_state(state: State<'_, AppState>) -> ListenTogetherState {
    state.listen_together.state()
}

#[tauri::command]
pub fn get_listen_together_relay_config(
    state: State<'_, AppState>,
) -> Result<ListenTogetherRelayConfig, IpcError> {
    relay_config(&state)
}

#[tauri::command]
pub async fn create_listen_together_room(
    state: State<'_, AppState>,
    display_name: Option<String>,
) -> Result<ListenTogetherState, IpcError> {
    state
        .listen_together
        .create_room(display_name)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn join_listen_together_room(
    state: State<'_, AppState>,
    room_code: String,
    display_name: Option<String>,
) -> Result<ListenTogetherState, IpcError> {
    state
        .listen_together
        .join_room(&room_code, display_name)
        .await
        .map_err(Into::into)
}

#[tauri::command]
pub async fn leave_listen_together_room(
    state: State<'_, AppState>,
) -> Result<ListenTogetherState, IpcError> {
    Ok(state.listen_together.leave_room())
}

#[tauri::command]
pub fn update_listen_together_relay_url(
    state: State<'_, AppState>,
    relay_url: Option<String>,
) -> Result<ListenTogetherRelayConfig, IpcError> {
    state.listen_together.update_relay_url(relay_url)?;
    relay_config(&state)
}

#[tauri::command]
pub fn set_ui_zoom_level(
    app: AppHandle,
    state: State<'_, AppState>,
    zoom_percent: u32,
) -> Result<u32, IpcError> {
    let saved = state.engine.set_ui_zoom_level(zoom_percent)?;
    if let Some(window) = app.get_webview_window("main") {
        window
            .set_zoom(saved as f64 / 100.0)
            .map_err(|e| IpcError {
                code: "WINDOW_ERROR".to_string(),
                message: format!("Failed to apply WebView2 zoom level {saved}%: {e}"),
            })?;
    }
    Ok(saved)
}

#[tauri::command]
pub fn get_lyrics_sources_config(
    state: State<'_, AppState>,
) -> Result<LyricsSourcesConfig, IpcError> {
    state
        .engine
        .get_lyrics_sources_config()
        .map_err(Into::into)
}

#[tauri::command]
pub fn update_lyrics_sources_config(
    state: State<'_, AppState>,
    config: LyricsSourcesConfig,
) -> Result<LyricsSourcesConfig, IpcError> {
    state
        .engine
        .update_lyrics_sources_config(config)
        .map_err(Into::into)
}

#[tauri::command]
pub fn reveal_main_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        crate::reveal_main_window_impl(&win, "frontend");
    }
}

#[tauri::command]
pub async fn open_main_from_miniplayer(app: AppHandle, close_miniplayer: Option<bool>) {
    crate::restore_main_window(&app);
    if close_miniplayer.unwrap_or(true) {
        if let Some(mini) = app.get_webview_window("miniplayer") {
            let _ = mini.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_navigation_allowlists_enforce_https_and_official_hosts() {
        for raw in [
            "https://accounts.google.com/ServiceLogin",
            "https://accounts.youtube.com/accounts/SetSID",
            "https://music.youtube.com/",
            "https://www.youtube.com/signin",
            "https://youtube.com/",
            "https://consent.youtube.com/m",
        ] {
            let url = Url::parse(raw).unwrap();
            assert!(
                is_allowed_oauth_navigation(&url, YOUTUBE_LOGIN_ALLOWED_HOSTS),
                "expected YouTube OAuth URL to be allowed: {raw}"
            );
        }

        for raw in [
            "http://accounts.google.com/ServiceLogin",
            "https://evil.example.com/",
            "https://accounts.google.com.evil.com/",
            "https://open.spotify.com/",
            "javascript:alert(1)",
        ] {
            let url = Url::parse(raw).unwrap();
            assert!(
                !is_allowed_oauth_navigation(&url, YOUTUBE_LOGIN_ALLOWED_HOSTS),
                "expected URL to be blocked for YouTube login: {raw}"
            );
        }

        for raw in [
            "https://accounts.spotify.com/en/login",
            "https://open.spotify.com/",
            "https://login.spotify.com/v1/login",
            "https://www.spotify.com/",
        ] {
            let url = Url::parse(raw).unwrap();
            assert!(
                is_allowed_oauth_navigation(&url, SPOTIFY_LOGIN_ALLOWED_HOSTS),
                "expected Spotify OAuth URL to be allowed: {raw}"
            );
        }

        for raw in [
            "http://accounts.spotify.com/en/login",
            "https://evil.example.com/",
            "https://accounts.spotify.com.evil.com/",
            "https://accounts.google.com/",
        ] {
            let url = Url::parse(raw).unwrap();
            assert!(
                !is_allowed_oauth_navigation(&url, SPOTIFY_LOGIN_ALLOWED_HOSTS),
                "expected URL to be blocked for Spotify login: {raw}"
            );
        }
    }

    #[test]
    fn apple_media_url_allowlist_and_range_validation() {
        for ok in [
            "https://mvod.itunes.apple.com/itunes-assets/HLSMusic126/v4/fe/c6/65/P359428352_default.m3u8",
            "https://a1.mzstatic.com/us/r1000/063/Music/video.mp4",
            "https://is1-ssl.mzstatic.com/image/thumb/video.m3u8",
            "https://aod-ssl.itunes.apple.com/itunes-assets/video.mp4",
        ] {
            assert!(is_allowed_apple_media_url(ok), "expected allowed: {ok}");
        }

        for bad in [
            "http://mvod.itunes.apple.com/video.m3u8",
            "https://apple.com/",
            "https://mzstatic.com/",
            "https://mvod.itunes.apple.com.evil.com/video.m3u8",
            "https://notapple.com/video.m3u8",
            "https://user:pass@mvod.itunes.apple.com/video.m3u8",
            "https://mvod.itunes.apple.com:8443/video.m3u8",
            "https://127.0.0.1/video.m3u8",
            "https://169.254.169.254/latest/meta-data/",
            "file:///C:/Windows/win.ini",
        ] {
            assert!(!is_allowed_apple_media_url(bad), "expected blocked: {bad}");
        }

        assert!(is_valid_byte_range_header("bytes=0-895"));
        assert!(is_valid_byte_range_header("bytes=896-1291581"));
        assert!(is_valid_byte_range_header("bytes=100-"));
        assert!(!is_valid_byte_range_header("bytes=500-100"));
        assert!(!is_valid_byte_range_header("bytes=0-10, 20-30"));
        assert!(!is_valid_byte_range_header("items=0-10"));
        assert!(!is_valid_byte_range_header("bytes=0-10\r\nX-Injected: 1"));
    }
}

#[tauri::command]
pub async fn check_for_update() -> Result<crate::updater::UpdateCheckResult, IpcError> {
    crate::updater::check_for_update().await
}

#[tauri::command]
pub async fn download_and_install_update(app: AppHandle) -> Result<(), IpcError> {
    // No URL parameters on purpose: the updater installs only the last verified check result.
    crate::updater::download_and_install_update(app).await
}
