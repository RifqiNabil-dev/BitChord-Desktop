use thiserror::Error;

/// Unified result type for all `bitchord-core` operations.
pub type CoreResult<T> = Result<T, CoreError>;

/// Structured errors produced by `bitchord-core`.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Network request failed: {0}")]
    Network(#[from] reqwest::Error),

    #[error("InnerTube API error: {0}")]
    InnerTube(String),

    #[error("Spotify API error: {0}")]
    Spotify(String),

    #[error("Add-on protocol error: {0}")]
    Addon(String),

    #[error("{0}")]
    LosslessUnavailable(String),

    #[error("Audio decode error: {0}")]
    AudioDecode(String),

    #[error("Audio output device error: {0}")]
    AudioOutput(String),

    #[error("Storage error: {0}")]
    Storage(#[from] rusqlite::Error),

    #[error("Lyrics error: {0}")]
    Lyrics(String),

    #[error("Palette extraction error: {0}")]
    Palette(String),

    #[error("Invalid input: {0}")]
    InvalidInput(String),
}

impl CoreError {
    /// Deterministic machine-readable error code for IPC boundary mapping.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Network(_) => "NETWORK_ERROR",
            Self::InnerTube(_) => "INNERTUBE_ERROR",
            Self::Spotify(_) => "SPOTIFY_ERROR",
            Self::Addon(_) => "ADDON_ERROR",
            Self::LosslessUnavailable(_) => "LOSSLESS_UNAVAILABLE",
            Self::AudioDecode(_) => "AUDIO_DECODE_ERROR",
            Self::AudioOutput(_) => "AUDIO_OUTPUT_ERROR",
            Self::Storage(_) => "STORAGE_ERROR",
            Self::Lyrics(_) => "LYRICS_ERROR",
            Self::Palette(_) => "PALETTE_ERROR",
            Self::InvalidInput(_) => "INVALID_INPUT",
        }
    }
}
