use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;
use tracing_subscriber::EnvFilter;

use bitchord_core::addons::AddonClient;
use bitchord_core::innertube::SearchFilter;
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
    /// Fetch synced lyrics across configured providers
    Lyrics {
        title: String,
        artist: String,
        #[arg(long)]
        duration_ms: Option<u64>,
    },
    /// Resolve and print a playable audio stream URL for a YouTube Music videoId
    Play { video_id: String },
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
        } => {
            let doc = engine.lyrics.fetch(&title, &artist, duration_ms).await?;
            println!("{}", serde_json::to_string_pretty(&doc).unwrap());
        }
        Commands::Play { video_id } => {
            let resolved = engine.innertube.resolve_stream_detailed(&video_id).await?;
            println!("{}", serde_json::to_string_pretty(&resolved).unwrap());
        }
    }

    Ok(())
}
