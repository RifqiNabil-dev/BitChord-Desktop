use clap::{Parser, Subcommand, ValueEnum};
use serde_json::json;
use tracing_subscriber::EnvFilter;

use bitchord_core::addons::AddonClient;
use bitchord_core::innertube::SearchFilter;
use bitchord_core::{CORE_VERSION, PlayerEngine};

#[derive(Parser)]
#[command(name = "bitchord", version = CORE_VERSION, about = "BitChord Desktop headless diagnostic CLI")]
struct Cli {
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
    /// Inspect or query a remote HTTP/JSON add-on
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
    /// Resolve and play a YouTube Music videoId headlessly
    Play { video_id: String },
}

#[derive(Subcommand)]
enum AddonAction {
    /// Fetch and validate an add-on's manifest.json
    Inspect { url: String },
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
    let engine = PlayerEngine::new_in_memory()?;

    match cli.command {
        Commands::Info => {
            let state = engine.playback_state();
            let addons = engine.list_addons()?;
            let payload = json!({
                "coreVersion": CORE_VERSION,
                "workspaceIsolation": "pure-rust",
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
            AddonAction::Inspect { url } => {
                let client = AddonClient::new(&url)?;
                let manifest = client.fetch_manifest().await?;
                let payload = json!({
                    "baseUrl": client.base_url,
                    "manifest": manifest,
                    "capabilities": manifest.capability_flags(),
                });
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
            let url = engine.innertube.resolve_stream(&video_id).await?;
            println!("{url}");
        }
    }

    Ok(())
}
