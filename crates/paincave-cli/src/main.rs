//! Pure-Rust workspace CLI replacing Node.js/TypeScript/Python operational scripts.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

mod export_contracts;
mod import_archive;
mod sim_e2e;
mod tasks;
mod verify;
mod watch_basement;
mod wrangler;

#[derive(Debug, Parser)]
#[command(name = "paincave-cli", about = "PainCave pure-Rust tooling CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Export TypeScript contracts and JSON Schemas from paincave-core.
    ExportContracts,
    /// Run public-repo secret/PII hygiene, DAG, SQLite migration, clippy, and test verification.
    Verify {
        #[arg(long)]
        strict: bool,
    },
    /// Query automation/tasks.json DAG and next unblocked task.
    NextTask {
        #[arg(long)]
        validate: bool,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        field: Option<String>,
        #[arg(long)]
        milestone: Option<String>,
    },
    /// Print status string for a task ID in automation/tasks.json.
    TaskStatus { task_id: String },
    /// Atomically update a task status in automation/tasks.json and append progress log.
    UpdateTask {
        task_id: String,
        new_status: String,
        #[arg(long, default_value = "")]
        note: String,
        #[arg(long)]
        skip_verify: bool,
    },
    /// Execute verify_cmd for a task ID from automation/tasks.json.
    VerifyTask { task_id: String },
    /// Generate crates/paincave-worker/wrangler.local.jsonc from environment variables.
    PrepareWranglerConfig,
    /// Import historical Strava/Garmin archives locally and upload batches idempotently.
    ImportArchive {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = "")]
        url: String,
        #[arg(long, default_value = "")]
        token: String,
        #[arg(long, default_value_t = 20)]
        batch_size: usize,
        #[arg(long, default_value_t = 250)]
        ftp: u16,
        #[arg(long)]
        threshold_pace: Option<f64>,
        #[arg(long)]
        skip_fit_upload: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Watch trainer-bridge inputs and trigger deploy-basement.sh when edits settle.
    WatchBasement,
    /// Drive the 15-step two-user E2E verification suite against local Worker + Bridge.
    SimE2e {
        #[arg(long, default_value = "http://127.0.0.1:18787")]
        worker_url: String,
        #[arg(long, default_value = "http://127.0.0.1:18765")]
        bridge_url: String,
    },
}

/// Find repository root by walking upwards for `Cargo.toml` and `automation/tasks.json`.
pub fn repo_root() -> anyhow::Result<PathBuf> {
    let mut dir = std::env::current_dir()?;
    loop {
        if dir.join("Cargo.toml").is_file() && dir.join("automation/tasks.json").is_file() {
            return Ok(dir);
        }
        if !dir.pop() {
            anyhow::bail!("Could not locate repository root containing automation/tasks.json");
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let result: Result<i32, anyhow::Error> = match cli.command {
        Commands::ExportContracts => export_contracts::run(),
        Commands::Verify { strict } => verify::run(strict).map(|()| 0),
        Commands::NextTask {
            validate,
            all,
            json,
            field,
            milestone,
        } => tasks::run_next_task(validate, all, json, field.as_deref(), milestone.as_deref()),
        Commands::TaskStatus { task_id } => tasks::run_task_status(&task_id).map(|()| 0),
        Commands::UpdateTask {
            task_id,
            new_status,
            note,
            skip_verify,
        } => tasks::run_update_task(&task_id, &new_status, &note, skip_verify).map(|()| 0),
        Commands::VerifyTask { task_id } => tasks::run_verify_task(&task_id).map(|()| 0),
        Commands::PrepareWranglerConfig => wrangler::run_prepare_wrangler_config().map(|()| 0),
        Commands::ImportArchive {
            dir,
            url,
            token,
            batch_size,
            ftp,
            threshold_pace,
            skip_fit_upload,
            dry_run,
        } => {
            let opts = import_archive::ImportOpts {
                dir,
                url,
                token,
                batch_size,
                ftp_watts: ftp,
                threshold_pace,
                skip_fit_upload,
                dry_run,
            };
            import_archive::run(opts).await.map(|()| 0)
        }
        Commands::WatchBasement => watch_basement::run().map(|()| 0),
        Commands::SimE2e {
            worker_url,
            bridge_url,
        } => sim_e2e::run(&worker_url, &bridge_url).await.map(|()| 0),
    };

    match result {
        Ok(0) => ExitCode::SUCCESS,
        Ok(code) => ExitCode::from(code.clamp(1, 255) as u8),
        Err(err) => {
            eprintln!("Error: {err:#}");
            ExitCode::FAILURE
        }
    }
}
