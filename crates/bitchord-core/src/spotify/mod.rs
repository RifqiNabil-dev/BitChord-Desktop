//! Pure Rust Spotify Web Player session auth, library/playlist API, and local playlist sync.
//!
//! Strictly isolated from GUI, DOM, and OS windowing crates.

pub mod api;
pub mod auth;
pub mod sync;

pub use api::{
    normalize_spotify_playlist_id, parse_pathfinder_liked_page, parse_pathfinder_playlists_page,
    parse_pathfinder_tracks_page, parse_user_profile_json, parse_web_api_playlists_page,
    parse_web_api_tracks_page, remote_browse_id_for_spotify_playlist, SpotifyClient,
    SPOTIFY_LIKED_COVER_URL, SPOTIFY_LIKED_ID, SPOTIFY_LIKED_REMOTE_ID,
    SPOTIFY_PLAYLIST_REMOTE_PREFIX,
};
pub use auth::{
    extract_sp_dc, generate_spotify_totp, parse_app_server_config_client_version,
    parse_client_token_response, parse_embedded_session_token, parse_token_response,
    SpotifyAuthClient, SpotifyAuthTokens, SpotifyTokenResponse,
};
pub use sync::{
    build_spotify_search_queries, match_spotify_tracks, save_synced_spotify_playlist,
    select_best_youtube_match, spotify_track_to_target, MAX_CONCURRENT_SPOTIFY_MATCHES,
};
