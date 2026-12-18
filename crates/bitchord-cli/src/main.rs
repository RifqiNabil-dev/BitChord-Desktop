use std::path::PathBuf;
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;
use tracing_subscriber::EnvFilter;

use bitchord_core::addons::AddonClient;
use bitchord_core::innertube::SearchFilter;
use bitchord_core::lyrics::LyricsQuery;
use bitchord_core::models::PlaybackStatus;
use bitchord_core::storage::Database;
use bitchord_core::{PlayerEngine, CORE_VERSION};

#[derive(Parser)]
#[command(
    name = "bitchord",
    version = CORE_VERSION,
    about = "BitChord Desktop headless diagnostic CLI"
)]
struct Cli {
    /// Optional path to the SQLite database (defaults to %LOCALAPPDATA%\\BitChord\\bitchord.db)
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Print core engine diagnostics and SQLite health
    Info,
    /// Query YouTube Music InnerTube search
    Search {
        query: String,
        #[arg(long, value_enum, default_value_t = CliSearchFilter::All)]
        filter: CliSearchFilter,
    },
    /// Manage and inspect remote HTTP/JSON add-ons
    Addon {
        #[command(subcommand)]
        action: AddonAction,
    },
    /// Fetch synced lyrics across all configured providers (parallel race + 12h SQLite cache)
    Lyrics {
        title: String,
        artist: String,
        #[arg(long)]
        duration_ms: Option<u64>,
        #[arg(long)]
        album: Option<String>,
        #[arg(long)]
        video_id: Option<String>,
        #[arg(long)]
        isrc: Option<String>,
    },
    /// Resolve, decode via Symphonia, and play audio out to Windows speakers via WASAPI
    Play {
        video_id: String,
        /// Optional volume level (0.0 to 1.0)
        #[arg(long, default_value_t = 1.0)]
        volume: f32,
        /// Optional crossfade duration in seconds (0.0 to 12.0)
        #[arg(long, default_value_t = 0.0)]
        crossfade: f32,
    },
    /// Probe YouTube's /player API across multiple InnerTube client profiles (read-only, redacted)
    ProbeStream { video_id: String },
}

#[derive(Subcommand)]
enum AddonAction {
    /// Install an add-on from a manifest.json or base URL into SQLite
    Install { url: String },
    /// List installed add-ons ordered by priority
    List,
    /// Fetch and validate an add-on's manifest.json without installing
    Inspect { manifest_url: String },
    /// Enable or disable an installed add-on by ID
    Toggle {
        id: String,
        #[arg(long)]
        enabled: bool,
    },
    /// Remove an installed add-on by ID
    Remove { id: String },
}

#[derive(Clone, Copy, ValueEnum)]
enum CliSearchFilter {
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

impl From<CliSearchFilter> for SearchFilter {
    fn from(value: CliSearchFilter) -> Self {
        match value {
            CliSearchFilter::All => Self::All,
            CliSearchFilter::Songs => Self::Songs,
            CliSearchFilter::Videos => Self::Videos,
            CliSearchFilter::Albums => Self::Albums,
            CliSearchFilter::Artists => Self::Artists,
            CliSearchFilter::Playlists => Self::Playlists,
        }
    }
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("warn")),
        )
        .init();

    let cli = Cli::parse();
    if let Err(err) = run(cli).await {
        eprintln!("Error [{}]: {}", err.code(), err);
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> bitchord_core::CoreResult<()> {
    let db_path = cli.db.unwrap_or_else(Database::default_db_path);
    let engine = PlayerEngine::new(&db_path)?;

    match cli.command {
        Commands::Info => {
            let state = engine.playback_state();
            let addons = engine.list_addons()?;
            let payload = json!({
                "coreVersion": CORE_VERSION,
                "workspaceIsolation": "pure-rust",
                "databasePath": db_path,
                "journalMode": engine.db.journal_mode()?,
                "schemaVersion": engine.db.schema_version()?,
                "playbackStatus": state.status,
                "installedAddons": addons.len(),
                "innertubeClientVersion": engine.innertube.client_version(),
            });
            println!("{}", serde_json::to_string_pretty(&payload).unwrap());
        }
        Commands::Search { query, filter } => {
            let results = engine.innertube.search(&query, filter.into()).await?;
            println!("{}", serde_json::to_string_pretty(&results).unwrap());
        }
        Commands::Addon { action } => match action {
            AddonAction::Install { url } => {
                let installed = engine.install_addon(&url).await?;
                println!("{}", serde_json::to_string_pretty(&installed).unwrap());
            }
            AddonAction::List => {
                let addons = engine.list_addons()?;
                println!("{}", serde_json::to_string_pretty(&addons).unwrap());
            }
            AddonAction::Inspect { manifest_url } => {
                let client = AddonClient::new(&manifest_url)?;
                let manifest = client.identify().await?;
                let payload = json!({
                    "baseUrl": client.base_url,
                    "manifest": manifest,
                    "capabilities": manifest.capability_flags(),
                });
                println!("{}", serde_json::to_string_pretty(&payload).unwrap());
            }
            AddonAction::Toggle { id, enabled } => {
                let updated = engine.set_addon_enabled(&id, enabled)?;
                let payload = json!({ "id": id, "enabled": enabled, "updated": updated });
                println!("{}", serde_json::to_string_pretty(&payload).unwrap());
            }
            AddonAction::Remove { id } => {
                let removed = engine.remove_addon(&id)?;
                let payload = json!({ "id": id, "removed": removed });
                println!("{}", serde_json::to_string_pretty(&payload).unwrap());
            }
        },
        Commands::Lyrics {
            title,
            artist,
            duration_ms,
            album,
            video_id,
            isrc,
        } => {
            let query = LyricsQuery {
                title,
                artist,
                album,
                duration_ms,
                video_id,
                isrc,
            };
            let doc = engine.fetch_lyrics(&query).await?;
            println!("{}", serde_json::to_string_pretty(&doc).unwrap());
        }
        Commands::Play {
            video_id,
            volume,
            crossfade,
        } => {
            engine.set_volume(volume);
            engine.set_crossfade_seconds(crossfade);

            let (track, format) = engine.play_video_id(&video_id).await?;
            let summary = json!({
                "status": "playing",
                "track": {
                    "videoId": track.video_id,
                    "title": track.title,
                    "artist": track.artist,
                    "durationMs": track.duration_ms,
                },
                "audioTelemetry": format,
                "qualityBadge": format.badge_label(),
            });
            println!("{}", serde_json::to_string_pretty(&summary).unwrap());
            eprintln!("Playing via WASAPI... Press Ctrl+C to stop.");

            let mut ticker = tokio::time::interval(Duration::from_millis(500));
            loop {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {
                        engine.stop();
                        eprintln!("\nPlayback stopped.");
                        break;
                    }
                    _ = ticker.tick() => {
                        let st = engine.playback_state();
                        eprint!(
                            "\r[{:?}] {:02}:{:02} / {:02}:{:02} | frames={}   ",
                            st.status,
                            st.position_ms / 60_000,
                            (st.position_ms / 1000) % 60,
                            st.duration_ms / 60_000,
                            (st.duration_ms / 1000) % 60,
                            engine.audio.played_frames()
                        );
                        if st.status == PlaybackStatus::Stopped {
                            eprintln!("\nTrack finished.");
                            break;
                        }
                    }
                }
            }
        }
        Commands::ProbeStream { video_id } => {
            let report = engine.innertube.probe_player_clients(&video_id).await?;
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
        }
    }

    Ok(())
}
