This file is a merged representation of a subset of the codebase, containing specifically included files, combined into a single document by Repomix.

<file_summary>
This section contains a summary of this file.

<purpose>
This file contains a packed representation of a subset of the repository's contents that is considered the most important context.
It is designed to be easily consumable by AI systems for analysis, code review,
or other automated processes.
</purpose>

<file_format>
The content is organized as follows:
1. This summary section
2. Repository information
3. Directory structure
4. Repository files (if enabled)
5. Multiple file entries, each consisting of:
  - File path as an attribute
  - Full contents of the file
</file_format>

<usage_guidelines>
- This file should be treated as read-only. Any changes should be made to the
  original repository files, not this packed version.
- When processing this file, use the file path to distinguish
  between different files in the repository.
- Be aware that this file may contain sensitive information. Handle it with
  the same level of security as you would the original repository.
</usage_guidelines>

<notes>
- Some files may have been excluded based on .gitignore rules and Repomix's configuration
- Binary files are not included in this packed representation. Please refer to the Repository Structure section for a complete list of file paths, including binary files
- Only files matching these patterns are included: AGENTS.md, .github/**, scripts/**, automation/LOOP_ARCHITECTURE.md, automation/PROMPT_AUTONOMOUS.md, crates/trainer-bridge/src/**, crates/paincave-cli/src/**
- Files matching patterns in .gitignore are excluded
- Files matching default ignore patterns are excluded
- Files are sorted by Git change count (files with more changes are at the bottom)
</notes>

</file_summary>

<directory_structure>
.github/
  workflows/
    deploy.yml
  copilot-instructions.md
automation/
  LOOP_ARCHITECTURE.md
  PROMPT_AUTONOMOUS.md
crates/
  paincave-cli/
    src/
      import_archive.rs
      main.rs
      sim_e2e.rs
      tasks.rs
      verify.rs
      watch_basement.rs
      wrangler.rs
  trainer-bridge/
    src/
      engine/
        erg_guard.rs
        mod.rs
        workout.rs
      fit/
        encoder.rs
        mod.rs
      physiology/
        mod.rs
      server/
        mod.rs
      storage/
        mod.rs
        sqlite.rs
      transport/
        ble_parse.rs
        ble.rs
        mock.rs
        mod.rs
      uploader/
        mod.rs
      lib.rs
      main.rs
      protocol.rs
      route.rs
scripts/
  activate-basement.sh
  autonomous-loop.sh
  deploy-basement.sh
  sim-e2e.sh
  verify-task.sh
  verify.sh
AGENTS.md
</directory_structure>

<files>
This section contains the contents of the repository's files.

<file path=".github/copilot-instructions.md">
When interacting with Cloudflare, use the `cf` CLI unless the project has a Wrangler configuration file.
</file>

<file path="automation/LOOP_ARCHITECTURE.md">
# Autonomous Development & Feedback Loop Architecture

PainCave is engineered so an AI coding agent (or an outer unattended loop) can build, test, and verify the entire stack **without requiring the physical KICKR v5 or Polar H10 plugged in** until final hardware sign-off.

## The 4 Nested Feedback Loops

```text
┌─────────────────────────────────────────────────────────────────────────┐
│ Loop 3: Outer Autonomous Task Loop (scripts/autonomous-loop.sh)         │
│   Pick next unblocked task (tasks.json DAG)                             │
│     ──► Invoke Agent with PROMPT_AUTONOMOUS.md + Task + Progress        │
│     ──► Run verify-task.sh <id> + verify.sh                             │
│     ──► PASS: git commit + mark done in tasks.json                      │
│     ──► FAIL: feed stdout/stderr into next retry (circuit breaker = 3)  │
│                                                                         │
│   ┌──────────────────────────────────────────────────────────────────┐  │
│   │ Loop 2: Vertical Simulation E2E Loop (scripts/sim-e2e.sh)        │  │
│   │   Start local Worker (Miniflare D1/R2) + trainer-bridge --mock   │  │
│   │   MCP creates workout -> Bridge runs 20m ride at 60x speed       │  │
│   │   Injects cadence=0 (ERG guard) + 503 upload failure (retry)     │  │
│   │   Verifies .fit in R2, D1 PMC/intervals, & MCP readback          │  │
│   │                                                                  │  │
│   │   ┌───────────────────────────────────────────────────────────┐  │  │
│   │   │ Loop 1: Inner Fast Verification Loop (scripts/verify.sh)  │  │  │
│   │   │   • Task DAG integrity check                              │  │  │
│   │   │   • TS typecheck + ESLint (no-floating-promises)          │  │  │
│   │   │   • Vitest (packages/shared + Worker Miniflare + Web)     │  │  │
│   │   │   • Rust cargo fmt --check + clippy -D warnings + test    │  │  │
│   │   │   • Golden fixture parity (TS math == Rust math)          │  │  │
│   │   └───────────────────────────────────────────────────────────┘  │  │
│   └──────────────────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────────────────────┐
│ Loop 4: Basement Hardware-in-the-Loop (HIL) Smoke Check (Manual/SSH)    │
│   scripts/deploy-basement.sh -> trainer-bridge probe-ble -> /health     │
└─────────────────────────────────────────────────────────────────────────┘
```

## Key Guardrails Against Runaway Loops

1. **Verified State Transitions (`scripts/update-task.mjs`):**
   - Marking a task `done` **automatically executes** its `verify_cmd` from `automation/tasks.json`. If `verify_cmd` exits non-zero, the task *cannot* transition to `done`.
2. **DAG Enforcement (`scripts/next-task.mjs`):**
   - Validates zero circular dependencies, zero dangling references, and only hands out a task when every `depends_on` task is `done`.
3. **Circuit Breaker (`scripts/autonomous-loop.sh`):**
   - Tracks consecutive failed iterations per task (`MAX_CONSECUTIVE_FAILURES`, default `3`).
   - On failure, captures the failing verification log into `automation/logs/<task-id>-attempt-<n>.log` and passes the tail into the next iteration's context so the agent self-corrects.
   - If a task fails `MAX_CONSECUTIVE_FAILURES` times in a row, the loop halts cleanly, marks the task `blocked`, and preserves git state for human inspection—never burning unbounded tokens.
4. **Cross-Language Golden Parity:**
   - Because ride physiology runs in both TypeScript (`packages/shared`) and Rust (`crates/trainer-bridge`), both test suites assert against the exact same `packages/shared/fixtures/golden-ride.json` test vector so metrics can never drift apart.
5. **Hardware-Free End-to-End Verification:**
   - `MockTransport` inside `crates/trainer-bridge` makes real BLE/ANT+ hardware an implementation detail tested in M6/M7, rather than a blocker for autonomous development of M1–M5.
</file>

<file path="automation/PROMPT_AUTONOMOUS.md">
# PainCave Autonomous Iteration Prompt

You are executing ONE focused iteration of the PainCave autonomous build loop.

## Mandatory Startup Sequence
1. Read `AGENTS.md` and the current target task JSON provided below.
2. Read the relevant specification sections in:
   - `docs/ARCHITECTURE.md`
   - `docs/DATA_MODEL.md`
   - `docs/MCP_SPEC.md`
   - `docs/PLAN.md`
3. Read the last 60 lines of `automation/progress.md` to inherit context from prior iterations.
4. If a previous attempt failure log is attached, diagnose the root cause FIRST before writing code.

## Execution Rules
1. Work ONLY on the single assigned task ID (`TASK_ID`). Do not jump ahead to unrelated milestones.
2. Mark the task `in_progress` before editing:
   ```bash
   node scripts/update-task.mjs "$TASK_ID" in_progress --note "Starting iteration"
   ```
3. Implement clean, minimal, well-tested code matching every item in `acceptance_criteria` and all invariants in `AGENTS.md`.
4. Never weaken assertions, skip tests, suppress clippy/TS errors with `any`/`#[allow(...)]` hacks, or bypass verification gates.
5. Run BOTH verification commands before declaring completion:
   ```bash
   ./scripts/verify-task.sh "$TASK_ID"
   ./scripts/verify.sh
   ```
6. Only when BOTH pass with exit code 0, mark the task `done`:
   ```bash
   node scripts/update-task.mjs "$TASK_ID" done --note "<concise summary of files changed and tests verified>"
   ```
7. If you hit an external blocker you genuinely cannot resolve locally (e.g., missing live Cloudflare credentials or physical KICKR hardware), mark the task `blocked` with exact details of what is needed:
   ```bash
   node scripts/update-task.mjs "$TASK_ID" blocked --note "<exact blocker and required user action>"
   ```

## Output Format at End of Iteration
End your response with a concise structured summary:
- `TASK_ID`: `<id>`
- `STATUS`: `done` | `retry_needed` | `blocked`
- `FILES_CHANGED`: list of paths
- `VERIFICATION`: commands run and pass/fail results
- `NEXT_NOTES`: any subtle context the next iteration needs
</file>

<file path="crates/trainer-bridge/src/engine/mod.rs">
pub mod erg_guard;
pub mod workout;
</file>

<file path="crates/trainer-bridge/src/fit/mod.rs">
pub mod encoder;
</file>

<file path="crates/trainer-bridge/src/storage/mod.rs">
pub mod sqlite;
</file>

<file path="crates/paincave-cli/src/main.rs">
//! Pure-Rust workspace CLI replacing Node.js/TypeScript/Python operational scripts.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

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
        Commands::Verify { strict } => verify::run(strict).map(|()| 0),
        Commands::NextTask {
            validate,
            all,
            json,
            field,
        } => tasks::run_next_task(validate, all, json, field.as_deref()),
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
</file>

<file path="crates/paincave-cli/src/tasks.rs">
//! DAG validation and atomic task management for automation/tasks.json.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::repo_root;

const VALID_STATUSES: [&str; 4] = ["pending", "in_progress", "done", "blocked"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskEntry {
    pub id: String,
    pub title: String,
    pub status: String,
    pub depends_on: Vec<String>,
    pub verify_cmd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TasksFile {
    pub tasks: Vec<TaskEntry>,
    #[serde(flatten)]
    pub extra: HashMap<String, Value>,
}

fn load_tasks_from(path: &Path) -> Result<TasksFile> {
    let raw = fs::read_to_string(path).with_context(|| format!("Reading {}", path.display()))?;
    let parsed: TasksFile =
        serde_json::from_str(&raw).with_context(|| format!("Parsing {}", path.display()))?;
    Ok(parsed)
}

/// Validate DAG invariants (unique IDs, valid statuses, known deps, no cycles).
pub fn validate_dag(tasks: &[TaskEntry]) -> Result<HashMap<String, &TaskEntry>> {
    let mut by_id = HashMap::with_capacity(tasks.len());
    for t in tasks {
        if t.id.is_empty() {
            bail!("Every task must have a non-empty string 'id'");
        }
        if by_id.contains_key(&t.id) {
            bail!("Duplicate task id: {}", t.id);
        }
        if !VALID_STATUSES.contains(&t.status.as_str()) {
            bail!("Invalid status '{}' on task {}", t.status, t.id);
        }
        if t.verify_cmd.is_empty() {
            bail!("Task {} missing non-empty 'verify_cmd'", t.id);
        }
        by_id.insert(t.id.clone(), t);
    }

    for t in tasks {
        for dep in &t.depends_on {
            if !by_id.contains_key(dep) {
                bail!("Task {} depends on unknown task '{dep}'", t.id);
            }
        }
    }

    // 3-color DFS cycle check (0=unvisited, 1=visiting, 2=visited)
    let mut color: HashMap<&str, u8> = HashMap::with_capacity(tasks.len());
    fn dfs<'a>(
        id: &'a str,
        stack: &mut Vec<&'a str>,
        by_id: &HashMap<String, &'a TaskEntry>,
        color: &mut HashMap<&'a str, u8>,
    ) -> Result<()> {
        match color.get(id).copied().unwrap_or(0) {
            1 => {
                let mut cycle: Vec<&str> = stack.clone();
                cycle.push(id);
                bail!("Dependency cycle detected: {}", cycle.join(" -> "));
            }
            2 => return Ok(()),
            _ => {}
        }
        color.insert(id, 1);
        stack.push(id);
        if let Some(task) = by_id.get(id) {
            for dep in &task.depends_on {
                dfs(dep, stack, by_id, color)?;
            }
        }
        stack.pop();
        color.insert(id, 2);
        Ok(())
    }

    for t in tasks {
        let mut stack = Vec::new();
        dfs(&t.id, &mut stack, &by_id, &mut color)?;
    }

    Ok(by_id)
}

/// Convenience DAG check returning `(total_tasks, done_tasks)`.
pub fn validate_dag_at(path: &Path) -> Result<(usize, usize)> {
    let data = load_tasks_from(path)?;
    validate_dag(&data.tasks)?;
    let done = data.tasks.iter().filter(|t| t.status == "done").count();
    Ok((data.tasks.len(), done))
}

fn find_next_task<'a>(
    tasks: &'a [TaskEntry],
    by_id: &HashMap<String, &'a TaskEntry>,
) -> Option<&'a TaskEntry> {
    let candidates = tasks
        .iter()
        .filter(|t| t.status == "in_progress")
        .chain(tasks.iter().filter(|t| t.status == "pending"));
    for task in candidates {
        let ready = task
            .depends_on
            .iter()
            .all(|dep| by_id.get(dep).is_some_and(|d| d.status == "done"));
        if ready {
            return Some(task);
        }
    }
    None
}

pub fn run_next_task(
    validate: bool,
    all: bool,
    json_mode: bool,
    field: Option<&str>,
) -> Result<i32> {
    let root = repo_root()?;
    let data = load_tasks_from(&root.join("automation/tasks.json"))?;
    let by_id = validate_dag(&data.tasks)?;

    if validate {
        let done_count = data.tasks.iter().filter(|t| t.status == "done").count();
        println!("DAG valid: {} tasks ({done_count} done).", data.tasks.len());
        return Ok(0);
    }

    if all {
        for t in &data.tasks {
            let icon = match t.status.as_str() {
                "done" => "✓",
                "in_progress" => "▶",
                "blocked" => "✕",
                _ => "○",
            };
            let ready = t.status == "pending"
                && t.depends_on
                    .iter()
                    .all(|d| by_id.get(d).is_some_and(|dep| dep.status == "done"));
            let tag = if ready { " [READY]" } else { "" };
            println!("{icon} {:<6} {:<11} {}{tag}", t.id, t.status, t.title);
        }
        return Ok(0);
    }

    let next = find_next_task(&data.tasks, &by_id);
    let all_done = data.tasks.iter().all(|t| t.status == "done");
    let blocked: Vec<&TaskEntry> = data
        .tasks
        .iter()
        .filter(|t| t.status == "blocked")
        .collect();

    if let Some(f) = field {
        match f {
            "done" => println!("{}", if all_done { "true" } else { "false" }),
            "id" => println!("{}", next.map(|t| t.id.as_str()).unwrap_or("")),
            other => bail!("Unsupported --field '{other}' (expected 'done' or 'id')"),
        }
        return Ok(0);
    }

    if json_mode {
        if let Some(task) = next {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({ "done": false, "task": task }))?
            );
        } else {
            let blocked_ids: Vec<&str> = blocked.iter().map(|b| b.id.as_str()).collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "done": all_done,
                    "blocked_ids": blocked_ids,
                    "task": null,
                }))?
            );
        }
        return Ok(0);
    }

    if let Some(task) = next {
        println!("Next unblocked task: {} — {}", task.id, task.title);
        println!("  status:     {}", task.status);
        println!(
            "  depends_on: {}",
            if task.depends_on.is_empty() {
                "(none)".to_owned()
            } else {
                task.depends_on.join(", ")
            }
        );
        println!("  verify_cmd: {}", task.verify_cmd);
        return Ok(0);
    }

    if all_done {
        println!("All tasks in automation/tasks.json are done!");
        Ok(0)
    } else {
        println!("No unblocked tasks available.");
        if !blocked.is_empty() {
            let summary: Vec<String> = blocked
                .iter()
                .map(|b| format!("{} ({})", b.id, b.notes.as_deref().unwrap_or("no note")))
                .collect();
            println!("Blocked tasks: {}", summary.join(", "));
        }
        Ok(2)
    }
}

pub fn run_task_status(task_id: &str) -> Result<()> {
    let root = repo_root()?;
    let data = load_tasks_from(&root.join("automation/tasks.json"))?;
    let status = data
        .tasks
        .iter()
        .find(|t| t.id == task_id)
        .map(|t| t.status.as_str())
        .unwrap_or("");
    println!("{status}");
    Ok(())
}

pub fn run_update_task(
    task_id: &str,
    new_status: &str,
    note: &str,
    skip_verify: bool,
) -> Result<()> {
    let valid: HashSet<&str> = VALID_STATUSES.into_iter().collect();
    if !valid.contains(new_status) {
        bail!(
            "Invalid status '{new_status}'. Must be one of: {}",
            VALID_STATUSES.join(", ")
        );
    }

    let root = repo_root()?;
    let tasks_path = root.join("automation/tasks.json");
    let progress_path = root.join("automation/progress.md");
    let mut data = load_tasks_from(&tasks_path)?;

    let idx = data
        .tasks
        .iter()
        .position(|t| t.id == task_id)
        .with_context(|| format!("Task not found: {task_id}"))?;

    if new_status == "in_progress" || new_status == "done" {
        let deps = data.tasks[idx].depends_on.clone();
        let unmet: Vec<String> = deps
            .into_iter()
            .filter(|dep_id| {
                !data
                    .tasks
                    .iter()
                    .find(|t| t.id == *dep_id)
                    .is_some_and(|d| d.status == "done")
            })
            .collect();
        if !unmet.is_empty() {
            bail!(
                "Cannot set {task_id} to '{new_status}'; unmet dependencies: {}",
                unmet.join(", ")
            );
        }
    }

    if new_status == "done" && !skip_verify {
        let cmd = &data.tasks[idx].verify_cmd;
        println!("Running verify_cmd for {task_id}: {cmd}");
        let status = Command::new("bash")
            .args(["-euo", "pipefail", "-c", cmd])
            .current_dir(&root)
            .status()?;
        if !status.success() {
            bail!(
                "Verification failed for {task_id} (exit {:?}). Task NOT marked done.",
                status.code()
            );
        }
    }

    let prev_status = data.tasks[idx].status.clone();
    let title = data.tasks[idx].title.clone();
    data.tasks[idx].status = new_status.to_owned();
    if !note.is_empty() {
        data.tasks[idx].notes = Some(note.to_owned());
    }
    data.tasks[idx].updated_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true));

    let tmp_path = root.join("automation/tasks.json.tmp");
    let mut json_out = serde_json::to_string_pretty(&data)?;
    json_out.push('\n');
    fs::write(&tmp_path, json_out)?;
    fs::rename(&tmp_path, &tasks_path)?;

    if new_status == "done" || new_status == "blocked" {
        let stamp = Utc::now().format("%Y-%m-%d %H:%M");
        let desc = if note.is_empty() { &title } else { note };
        let entry =
            format!("\n## {stamp} UTC — {task_id} (`{prev_status}` -> `{new_status}`)\n- {desc}\n");
        let mut cur = fs::read_to_string(&progress_path).unwrap_or_default();
        cur.push_str(&entry);
        fs::write(&progress_path, cur)?;
    }

    println!("Updated {task_id}: {prev_status} -> {new_status}");
    Ok(())
}

pub fn run_verify_task(task_id: &str) -> Result<()> {
    let root = repo_root()?;
    let data = load_tasks_from(&root.join("automation/tasks.json"))?;
    let task = data
        .tasks
        .iter()
        .find(|t| t.id == task_id)
        .with_context(|| format!("Task not found: {task_id}"))?;

    println!("==> Verifying task {task_id}");
    println!("    Command: {}", task.verify_cmd);
    let status = Command::new("bash")
        .args(["-euo", "pipefail", "-c", &task.verify_cmd])
        .current_dir(&root)
        .status()?;
    if !status.success() {
        bail!(
            "Task {task_id} verification failed (exit {:?})",
            status.code()
        );
    }
    println!("==> Task {task_id} verification PASSED");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_task(id: &str, status: &str, deps: &[&str]) -> TaskEntry {
        TaskEntry {
            id: id.into(),
            title: format!("Title {id}"),
            status: status.into(),
            depends_on: deps.iter().map(|s| (*s).to_owned()).collect(),
            verify_cmd: "true".into(),
            notes: None,
            updated_at: None,
            extra: HashMap::new(),
        }
    }

    #[test]
    fn dag_validation_detects_cycles_and_finds_ready_task() {
        let tasks = vec![mk_task("A", "done", &[]), mk_task("B", "pending", &["A"])];
        let by_id = validate_dag(&tasks).unwrap_or_else(|_| unreachable!());
        assert_eq!(
            find_next_task(&tasks, &by_id).map(|t| t.id.as_str()),
            Some("B")
        );

        let cyclic = vec![
            mk_task("A", "pending", &["B"]),
            mk_task("B", "pending", &["A"]),
        ];
        assert!(validate_dag(&cyclic).is_err());
    }
}
</file>

<file path="crates/paincave-cli/src/verify.rs">
//! Repository verification gate: secret/PII hygiene, DAG, SQLite migrations, Rust workspace, WASM builds.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use regex::Regex;
use rusqlite::Connection;

use crate::repo_root;
use crate::tasks::validate_dag_at;

/// Scan tracked files for forbidden secret paths, personal home paths, and API credentials.
pub fn scan_tracked_files(root: &Path, paths: &[String]) -> Result<Vec<String>> {
    let forbidden_files = Regex::new(
        r"(^|/)(\.dev\.vars(\..*)?|\.env(\..*)?|secrets\.json|wrangler\.local\.jsonc|bridge\.env|.*\.(pem|key|p12))$",
    )?;
    let home_path_re = Regex::new(r"/(home|Users)/[A-Za-z0-9._-]+/")?;

    // Construct credential regex fragments via concat!() so this source file never self-triggers.
    let secret_res = [
        Regex::new(concat!("gh", "p_[A-Za-z0-9]{20,}"))?,
        Regex::new(concat!("gh", "o_[A-Za-z0-9]{20,}"))?,
        Regex::new(concat!("github_", "pat_[A-Za-z0-9_]{20,}"))?,
        Regex::new(concat!("sk-", "live-[A-Za-z0-9]{16,}"))?,
        Regex::new(concat!("sk-", "ant-[A-Za-z0-9_-]{16,}"))?,
        Regex::new(concat!("AK", "IA[0-9A-Z]{16}"))?,
        Regex::new(concat!(
            "-----BEGIN (RSA |EC |OPENSSH )?PRIVATE ",
            "KEY-----"
        ))?,
    ];

    let mut violations = Vec::new();
    for rel in paths {
        if rel == "package-lock.json" || rel == "Cargo.lock" || rel.ends_with(".example") {
            continue;
        }
        if forbidden_files.is_match(rel) {
            violations.push(format!("Forbidden secret file tracked: {rel}"));
            continue;
        }
        let Ok(text) = fs::read_to_string(root.join(rel)) else {
            continue;
        };
        for (idx, line) in text.lines().enumerate() {
            if home_path_re.search(line) {
                violations.push(format!(
                    "{rel}:{}: personal home directory path detected",
                    idx + 1
                ));
            }
            for pat in &secret_res {
                if pat.search(line) {
                    violations.push(format!(
                        "{rel}:{}: credential/key pattern detected",
                        idx + 1
                    ));
                }
            }
        }
    }

    Ok(violations)
}

trait RegexSearch {
    fn search(&self, text: &str) -> bool;
}

impl RegexSearch for Regex {
    fn search(&self, text: &str) -> bool {
        self.is_match(text)
    }
}

fn validate_migrations(migrations_dir: &Path) -> Result<usize> {
    let mut files: Vec<PathBuf> = fs::read_dir(migrations_dir)
        .with_context(|| format!("Reading {}", migrations_dir.display()))?
        .filter_map(|e| e.ok().map(|ent| ent.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "sql"))
        .collect();
    files.sort();
    if files.is_empty() {
        bail!(
            "No SQL migration files found in {}",
            migrations_dir.display()
        );
    }
    let conn = Connection::open_in_memory()?;
    for file in &files {
        let sql = fs::read_to_string(file)?;
        conn.execute_batch(&sql)
            .with_context(|| format!("Executing migration {}", file.display()))?;
    }
    Ok(files.len())
}

/// Build an augmented PATH prepending cached `wasm-bindgen` / `wasm-opt` directories when present.
pub fn augmented_wasm_tool_path() -> OsString {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("HOME") {
        let home_dir = PathBuf::from(home);
        for cache_parent in [
            home_dir.join(".cache/trunk"),
            home_dir.join(".cache/worker-build"),
        ] {
            if let Ok(entries) = fs::read_dir(cache_parent) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        let bin = p.join("bin");
                        if bin.is_dir() {
                            dirs.push(bin);
                        } else {
                            dirs.push(p);
                        }
                    }
                }
            }
        }
    }
    if let Some(cur) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&cur));
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| std::env::var_os("PATH").unwrap_or_default())
}

fn run_cmd(cwd: &Path, bin: &str, args: &[&str], path_override: Option<&OsString>) -> Result<()> {
    let mut cmd = Command::new(bin);
    cmd.args(args).current_dir(cwd);
    if let Some(p) = path_override {
        cmd.env("PATH", p);
    }
    let status = cmd
        .status()
        .with_context(|| format!("Executing {bin} {args:?}"))?;
    if !status.success() {
        bail!(
            "{bin} {} failed with exit {:?}",
            args.join(" "),
            status.code()
        );
    }
    Ok(())
}

fn has_binary(bin: &str) -> bool {
    Command::new(bin)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub fn run(strict: bool) -> Result<()> {
    let root = repo_root()?;

    println!("==> [1/5] Checking public-repo secret & PII hygiene");
    let out = Command::new("git")
        .args(["ls-files"])
        .current_dir(&root)
        .output()?;
    if !out.status.success() {
        bail!("git ls-files failed");
    }
    let tracked: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    let violations = scan_tracked_files(&root, &tracked)?;
    if !violations.is_empty() {
        for v in &violations {
            eprintln!("  - {v}");
        }
        bail!("Public-repo security hygiene violations found");
    }
    println!(
        "    Scanned {} tracked files: zero secrets or PII leaks.",
        tracked.len()
    );

    println!("==> [2/5] Validating autonomous task DAG (automation/tasks.json)");
    let (total_tasks, done_tasks) = validate_dag_at(&root.join("automation/tasks.json"))?;
    println!("DAG valid: {total_tasks} tasks ({done_tasks} done).");

    println!("==> [3/5] Validating D1 SQLite migrations");
    let count = validate_migrations(&root.join("crates/paincave-worker/migrations"))?;
    println!("    Validated {count} migration file(s) cleanly in SQLite.");

    println!("==> [4/5] Checking Rust workspace (fmt, clippy, native tests)");
    run_cmd(&root, "cargo", &["fmt", "--all", "--", "--check"], None)?;
    run_cmd(
        &root,
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
        None,
    )?;
    run_cmd(&root, "cargo", &["test", "--workspace"], None)?;

    println!("==> [5/5] Checking WASM crates (paincave-worker & paincave-web)");
    run_cmd(
        &root,
        "cargo",
        &[
            "clippy",
            "-p",
            "paincave-worker",
            "--target",
            "wasm32-unknown-unknown",
            "--",
            "-D",
            "warnings",
        ],
        None,
    )?;
    run_cmd(
        &root,
        "cargo",
        &[
            "clippy",
            "-p",
            "paincave-web",
            "--target",
            "wasm32-unknown-unknown",
            "--",
            "-D",
            "warnings",
        ],
        None,
    )?;

    let tool_path = augmented_wasm_tool_path();
    let have_builders = has_binary("worker-build") && has_binary("trunk");
    if strict && !have_builders {
        bail!("Both worker-build and trunk are required in --strict mode");
    }
    if strict || have_builders {
        println!("    Building release bundles (trunk + worker-build)...");
        let trunk_args = if root.join("crates/paincave-web/Cargo.toml").exists()
            && std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join(".cache/trunk").exists())
                .unwrap_or(false)
        {
            vec!["build", "--release", "--offline"]
        } else {
            vec!["build", "--release"]
        };
        run_cmd(
            &root.join("crates/paincave-web"),
            "trunk",
            &trunk_args,
            Some(&tool_path),
        )?;
        run_cmd(
            &root.join("crates/paincave-worker"),
            "worker-build",
            &["--release"],
            Some(&tool_path),
        )?;
    }

    println!("==> PainCave verification gate PASSED");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scanner_catches_forbidden_paths_home_paths_and_tokens() {
        let dir = tempdir().unwrap_or_else(|_| unreachable!());
        let p_ok = "src/main.rs".to_owned();
        let p_bad_home = "docs/note.txt".to_owned();
        let p_bad_tok = "docs/tok.txt".to_owned();
        let p_secret_file = ".dev.vars".to_owned();

        fs::create_dir_all(dir.path().join("src")).unwrap_or_else(|_| unreachable!());
        fs::create_dir_all(dir.path().join("docs")).unwrap_or_else(|_| unreachable!());
        fs::write(dir.path().join(&p_ok), "fn main() {}\n").unwrap_or_else(|_| unreachable!());
        fs::write(
            dir.path().join(&p_bad_home),
            concat!("path=/", "home/someone/project\n"),
        )
        .unwrap_or_else(|_| unreachable!());
        fs::write(
            dir.path().join(&p_bad_tok),
            concat!("tok=sk-", "live-1234567890abcdef1234\n"),
        )
        .unwrap_or_else(|_| unreachable!());

        let violations =
            scan_tracked_files(dir.path(), &[p_ok, p_bad_home, p_bad_tok, p_secret_file])
                .unwrap_or_else(|_| unreachable!());
        assert_eq!(violations.len(), 3);
    }
}
</file>

<file path="crates/paincave-cli/src/watch_basement.rs">
//! Watch trainer-bridge inputs and deploy to basement PC after edits settle.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::Result;
use sha2::{Digest, Sha256};
use walkdir::WalkDir;

use crate::repo_root;

fn collect_tree(root: &Path, out: &mut BTreeSet<PathBuf>) {
    if !root.exists() {
        return;
    }
    for entry in WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !(e.file_type().is_dir() && e.file_name() == "target"))
        .flatten()
    {
        if entry.file_type().is_file() {
            out.insert(entry.path().to_path_buf());
        }
    }
}

fn fingerprint(root: &Path) -> io::Result<[u8; 32]> {
    let mut paths = BTreeSet::new();
    paths.insert(root.join("Cargo.toml"));
    paths.insert(root.join("Cargo.lock"));
    collect_tree(&root.join("crates/trainer-bridge"), &mut paths);
    collect_tree(&root.join("crates/paincave-core"), &mut paths);
    collect_tree(&root.join(".cargo"), &mut paths);
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("rust-toolchain") {
                paths.insert(entry.path());
            }
        }
    }
    paths.insert(root.join("scripts/deploy-basement.sh"));
    paths.insert(root.join("scripts/activate-basement.sh"));

    let mut hasher = Sha256::new();
    for path in paths {
        if !path.is_file() {
            continue;
        }
        let rel = path.strip_prefix(root).unwrap_or(&path);
        hasher.update(rel.to_string_lossy().as_bytes());
        hasher.update([0_u8]);
        let bytes = fs::read(&path)?;
        hasher.update(Sha256::digest(&bytes));
    }
    Ok(hasher.finalize().into())
}

pub fn run() -> Result<()> {
    let root = repo_root()?;
    println!("Watching bridge inputs. Press Ctrl-C to stop.");
    let _ = io::stdout().flush();

    let mut deployed: Option<[u8; 32]> = None;
    let mut previous: Option<[u8; 32]> = None;
    let mut retry_at = Instant::now();

    loop {
        let current = fingerprint(&root).ok();
        if current != previous {
            previous = current;
            retry_at = Instant::now();
        } else if let Some(cur) = current
            && Some(cur) != deployed
            && Instant::now() >= retry_at
        {
            let status = Command::new(root.join("scripts/deploy-basement.sh"))
                .current_dir(&root)
                .status();
            match status {
                Ok(s) if s.success() => {
                    deployed = Some(cur);
                }
                _ => {
                    println!("Will retry in 30 seconds or after another edit.");
                    let _ = io::stdout().flush();
                    retry_at = Instant::now() + Duration::from_secs(30);
                }
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}
</file>

<file path="crates/paincave-cli/src/wrangler.rs">
//! Generate gitignored crates/paincave-worker/wrangler.local.jsonc for production CI deploys.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::repo_root;

pub fn prepare_wrangler_config_in(root: &Path, database_id: &str, build_sha: &str) -> Result<()> {
    let trimmed_db = database_id.trim();
    if trimmed_db.is_empty() {
        bail!("PAINCAVE_D1_DATABASE_ID is required");
    }
    let sha = if build_sha.trim().is_empty() {
        "unknown"
    } else {
        build_sha.trim()
    };

    let src = root.join("crates/paincave-worker/wrangler.jsonc");
    let out = root.join("crates/paincave-worker/wrangler.local.jsonc");
    let raw = fs::read_to_string(&src).with_context(|| format!("Reading {}", src.display()))?;
    let mut cfg: Value =
        serde_json::from_str(&raw).with_context(|| format!("Parsing {}", src.display()))?;

    let d1s = cfg
        .get_mut("d1_databases")
        .and_then(Value::as_array_mut)
        .context("wrangler.jsonc missing d1_databases array")?;
    let db = d1s
        .iter_mut()
        .find(|entry| entry.get("binding").and_then(Value::as_str) == Some("DB"))
        .context("crates/paincave-worker/wrangler.jsonc does not define the DB binding")?;
    db["database_id"] = Value::String(trimmed_db.to_owned());

    if !cfg.get("vars").is_some_and(Value::is_object) {
        cfg["vars"] = json!({});
    }
    if let Some(vars) = cfg.get_mut("vars").and_then(Value::as_object_mut) {
        vars.insert("APP_ENV".to_owned(), Value::String("production".to_owned()));
        vars.insert("BUILD_SHA".to_owned(), Value::String(sha.to_owned()));
    }

    let mut rendered = serde_json::to_string_pretty(&cfg)?;
    rendered.push('\n');
    fs::write(&out, rendered).with_context(|| format!("Writing {}", out.display()))?;
    println!("Wrote {}", out.display());
    Ok(())
}

pub fn run_prepare_wrangler_config() -> Result<()> {
    let root = repo_root()?;
    let db_id = std::env::var("PAINCAVE_D1_DATABASE_ID").unwrap_or_default();
    let sha = std::env::var("BUILD_SHA").unwrap_or_default();
    prepare_wrangler_config_in(&root, &db_id, &sha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn prepare_config_sets_db_id_and_production_vars() {
        let dir = tempdir().unwrap_or_else(|_| unreachable!());
        let wdir = dir.path().join("crates/paincave-worker");
        fs::create_dir_all(&wdir).unwrap_or_else(|_| unreachable!());
        fs::write(
            wdir.join("wrangler.jsonc"),
            r#"{"name":"paincave","d1_databases":[{"binding":"DB","database_id":"0000"}],"vars":{"APP_ENV":"development"}}"#,
        )
        .unwrap_or_else(|_| unreachable!());

        prepare_wrangler_config_in(dir.path(), "real-uuid-1234", "abc123")
            .unwrap_or_else(|_| unreachable!());
        let written: Value = serde_json::from_str(
            &fs::read_to_string(wdir.join("wrangler.local.jsonc"))
                .unwrap_or_else(|_| unreachable!()),
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(written["d1_databases"][0]["database_id"], "real-uuid-1234");
        assert_eq!(written["vars"]["APP_ENV"], "production");
        assert_eq!(written["vars"]["BUILD_SHA"], "abc123");
    }
}
</file>

<file path="crates/trainer-bridge/src/engine/erg_guard.rs">
use crate::protocol::WorkoutStepMode;

/// Protects against KICKR ERG "spiral of death":
/// - 3 consecutive seconds at 0 RPM while riding in ERG mode -> AutoPaused & drop target to min(100W, 45% target)
/// - 2 consecutive seconds at >=40 RPM -> smooth 3-second linear ramp back to full target watts
#[derive(Debug, Clone, Default)]
pub struct ErgGuard {
    auto_paused: bool,
    zero_cadence_streak: u32,
    resume_cadence_streak: u32,
    ramp_step: u8, // 0 = no active ramp; 1..=3 = ramping back up
    recovery_watts_at_resume: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErgGuardOutcome {
    Normal { effective_watts: u16 },
    EnterAutoPause { recovery_watts: u16 },
    StayAutoPaused { recovery_watts: u16 },
    ResumedWithRamp { effective_watts: u16 },
}

impl ErgGuard {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_auto_paused(&self) -> bool {
        self.auto_paused
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn recovery_target(desired_watts: u16) -> u16 {
        let forty_five_pct = ((u32::from(desired_watts) * 45) / 100) as u16;
        forty_five_pct.min(100).max(50.min(desired_watts))
    }

    pub fn update(
        &mut self,
        mode: WorkoutStepMode,
        elapsed_s: u32,
        desired_watts: u16,
        cadence_rpm: Option<u8>,
    ) -> ErgGuardOutcome {
        self.update_with_power(mode, elapsed_s, desired_watts, cadence_rpm, None)
    }

    pub fn update_with_power(
        &mut self,
        mode: WorkoutStepMode,
        elapsed_s: u32,
        desired_watts: u16,
        cadence_rpm: Option<u8>,
        watts: Option<u16>,
    ) -> ErgGuardOutcome {
        if mode != WorkoutStepMode::Erg || elapsed_s == 0 {
            self.zero_cadence_streak = 0;
            self.resume_cadence_streak = 0;
            self.ramp_step = 0;
            self.auto_paused = false;
            return ErgGuardOutcome::Normal {
                effective_watts: desired_watts,
            };
        }

        let recovery = Self::recovery_target(desired_watts);
        let (is_stopped, is_resuming) = match cadence_rpm {
            Some(c) => (c == 0, c >= 40),
            None => {
                // Trainers without crank-cadence sensors still report power when pedaling.
                let active_power = watts.is_some_and(|w| w >= 20);
                (!active_power, active_power)
            }
        };

        if self.auto_paused {
            if is_resuming {
                self.resume_cadence_streak += 1;
                if self.resume_cadence_streak >= 2 {
                    self.auto_paused = false;
                    self.zero_cadence_streak = 0;
                    self.resume_cadence_streak = 0;
                    self.recovery_watts_at_resume = recovery;
                    self.ramp_step = 1;
                    let ramped = self.compute_ramped_watts(desired_watts);
                    return ErgGuardOutcome::ResumedWithRamp {
                        effective_watts: ramped,
                    };
                }
            } else {
                self.resume_cadence_streak = 0;
            }
            return ErgGuardOutcome::StayAutoPaused {
                recovery_watts: recovery,
            };
        }

        if is_stopped {
            self.zero_cadence_streak += 1;
            self.ramp_step = 0;
            if self.zero_cadence_streak >= 3 {
                self.auto_paused = true;
                self.resume_cadence_streak = 0;
                return ErgGuardOutcome::EnterAutoPause {
                    recovery_watts: recovery,
                };
            }
        } else {
            self.zero_cadence_streak = 0;
        }

        if self.ramp_step > 0 {
            self.ramp_step += 1;
            if self.ramp_step > 3 {
                self.ramp_step = 0;
                return ErgGuardOutcome::Normal {
                    effective_watts: desired_watts,
                };
            }
            return ErgGuardOutcome::Normal {
                effective_watts: self.compute_ramped_watts(desired_watts),
            };
        }

        ErgGuardOutcome::Normal {
            effective_watts: desired_watts,
        }
    }

    fn compute_ramped_watts(&self, target: u16) -> u16 {
        let start = i32::from(self.recovery_watts_at_resume);
        let end = i32::from(target);
        let step = i32::from(self.ramp_step.min(3));
        (start + ((end - start) * step) / 3).max(0) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erg_guard_triggers_after_3s_zero_and_ramps_over_3s_on_resume() {
        let mut guard = ErgGuard::new();
        // 2 seconds at 0 cadence does not auto-pause
        assert_eq!(
            guard.update(WorkoutStepMode::Erg, 10, 300, Some(0)),
            ErgGuardOutcome::Normal {
                effective_watts: 300
            }
        );
        assert_eq!(
            guard.update(WorkoutStepMode::Erg, 11, 300, Some(0)),
            ErgGuardOutcome::Normal {
                effective_watts: 300
            }
        );
        // 3rd second enters auto-pause and drops target to 100W
        assert_eq!(
            guard.update(WorkoutStepMode::Erg, 12, 300, Some(0)),
            ErgGuardOutcome::EnterAutoPause {
                recovery_watts: 100
            }
        );
        assert!(guard.is_auto_paused());

        // 1st second at 75 RPM stays auto-paused; 2nd second resumes at step 1/3 ramp
        assert_eq!(
            guard.update(WorkoutStepMode::Erg, 12, 300, Some(75)),
            ErgGuardOutcome::StayAutoPaused {
                recovery_watts: 100
            }
        );
        assert_eq!(
            guard.update(WorkoutStepMode::Erg, 12, 300, Some(80)),
            ErgGuardOutcome::ResumedWithRamp {
                effective_watts: 166
            }
        );
        assert!(!guard.is_auto_paused());

        // Step 2/3 -> 233W, Step 3/3 -> 300W
        assert_eq!(
            guard.update(WorkoutStepMode::Erg, 13, 300, Some(85)),
            ErgGuardOutcome::Normal {
                effective_watts: 233
            }
        );
        assert_eq!(
            guard.update(WorkoutStepMode::Erg, 14, 300, Some(88)),
            ErgGuardOutcome::Normal {
                effective_watts: 300
            }
        );
    }

    #[test]
    fn erg_guard_uses_power_fallback_when_cadence_sensor_absent() {
        let mut guard = ErgGuard::new();
        for sec in 10..20 {
            assert_eq!(
                guard.update_with_power(WorkoutStepMode::Erg, sec, 250, None, Some(180)),
                ErgGuardOutcome::Normal {
                    effective_watts: 250
                }
            );
            assert!(!guard.is_auto_paused());
        }

        // Stopping pedaling (0W / None cadence for 3s) enters AutoPause
        guard.update_with_power(WorkoutStepMode::Erg, 21, 250, None, Some(0));
        guard.update_with_power(WorkoutStepMode::Erg, 22, 250, None, Some(0));
        let paused = guard.update_with_power(WorkoutStepMode::Erg, 23, 250, None, Some(0));
        assert!(matches!(paused, ErgGuardOutcome::EnterAutoPause { .. }));
        assert!(guard.is_auto_paused());

        // Resuming >= 20W for 2s ramps back up cleanly
        guard.update_with_power(WorkoutStepMode::Erg, 23, 250, None, Some(120));
        let resumed = guard.update_with_power(WorkoutStepMode::Erg, 23, 250, None, Some(150));
        assert!(matches!(resumed, ErgGuardOutcome::ResumedWithRamp { .. }));
        assert!(!guard.is_auto_paused());
    }
}
</file>

<file path="crates/trainer-bridge/src/physiology/mod.rs">
pub use paincave_core::physiology::*;
</file>

<file path="crates/trainer-bridge/src/main.rs">
use std::path::PathBuf;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

use paincave_bridge::storage::sqlite::SqliteStore;
use paincave_bridge::transport::TrainerTransport;
use paincave_bridge::transport::ble::{BleTransport, probe_ble_devices};
use paincave_bridge::transport::mock::MockTransport;
use paincave_bridge::uploader::UploaderConfig;
use paincave_bridge::{BridgeServiceOptions, start_bridge_service_with_options};

pub const DEFAULT_BRIDGE_PORT: u16 = 8765;

fn derive_allowed_origin(api_url: &str) -> Option<String> {
    let url = reqwest::Url::parse(api_url.trim()).ok()?;
    if matches!(url.scheme(), "http" | "https") {
        Some(url.origin().ascii_serialization())
    } else {
        None
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "trainer-bridge",
    version,
    about = "PainCave Linux hardware bridge daemon"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Start the HTTP/WebSocket daemon & 1Hz workout controller on 127.0.0.1
    Serve {
        /// Use simulated MockTransport instead of Bluetooth LE
        #[arg(long, env = "PAINCAVE_MOCK_TRANSPORT", default_value_t = false)]
        mock: bool,
        /// Simulation clock speedup multiplier (e.g. 60 = 60 simulated seconds/sec)
        #[arg(long, default_value_t = 1)]
        time_scale: u32,
        /// Port to bind on 127.0.0.1
        #[arg(long, env = "PAINCAVE_BRIDGE_PORT", default_value_t = DEFAULT_BRIDGE_PORT)]
        port: u16,
        /// Cloudflare Worker API base URL
        #[arg(long, env = "PAINCAVE_API_URL", default_value = "")]
        api_url: String,
        /// Device token sent in X-Bridge-Token when uploading finished rides
        #[arg(long, env = "PAINCAVE_BRIDGE_TOKEN", default_value = "")]
        bridge_token: String,
        /// Local data directory for SQLite WAL ride log & upload queue
        #[arg(long, env = "PAINCAVE_DATA_DIR", default_value = "./.paincave-local")]
        data_dir: PathBuf,
        /// Optional comma-separated extra allowed WebSocket origins (e.g. Cloudflare Worker URL)
        #[arg(long, env = "PAINCAVE_ALLOWED_ORIGIN")]
        allowed_origin: Option<String>,
        /// Emit synthetic virtual-route GPS/elevation fields in live telemetry and FIT files
        #[arg(long, env = "PAINCAVE_SYNTHETIC_ROUTE", default_value_t = false)]
        synthetic_route: bool,
    },
    /// Scan nearby BLE devices for KICKR v5 (FTMS 0x1826) & Polar H10 (HR 0x180D)
    ProbeBle {
        #[arg(long, default_value_t = 10)]
        seconds: u64,
    },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let cli = Cli::parse();
    match cli.command {
        Commands::Serve {
            mock,
            time_scale,
            port,
            api_url,
            bridge_token,
            data_dir,
            allowed_origin,
            synthetic_route,
        } => {
            let transport: Arc<dyn TrainerTransport> = if mock {
                Arc::new(MockTransport::new())
            } else {
                Arc::new(BleTransport::new())
            };
            let allowed_origin = allowed_origin.or_else(|| derive_allowed_origin(&api_url));
            let db_path = data_dir.join("bridge.db");
            let store = SqliteStore::open(&db_path)?;
            let uploader_cfg = UploaderConfig {
                api_base_url: api_url,
                bridge_token,
                retry_base_seconds: 2,
            };

            let handle = start_bridge_service_with_options(
                transport,
                store,
                uploader_cfg,
                port,
                time_scale,
                allowed_origin,
                BridgeServiceOptions { synthetic_route },
            )
            .await?;

            tracing::info!(
                addr = %handle.local_addr,
                mock,
                time_scale,
                synthetic_route,
                "PainCave trainer-bridge listening"
            );
            #[cfg(unix)]
            {
                use tokio::signal::unix::{SignalKind, signal};
                let mut sigterm = signal(SignalKind::terminate())?;
                tokio::select! {
                    res = tokio::signal::ctrl_c() => { res?; }
                    _ = sigterm.recv() => {}
                }
            }
            #[cfg(not(unix))]
            {
                tokio::signal::ctrl_c().await?;
            }
            tracing::info!("Shutting down trainer-bridge");
            let _ = handle.shutdown_tx.send(());
            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        }
        Commands::ProbeBle { seconds } => {
            tracing::info!(
                seconds,
                "Scanning BlueZ adapters for FTMS trainers & BLE HR straps"
            );
            match probe_ble_devices(seconds).await {
                Ok(devices) if devices.is_empty() => {
                    println!(
                        "No FTMS (0x1826) or Heart Rate (0x180D) BLE devices found after {seconds}s."
                    );
                }
                Ok(devices) => {
                    println!("Discovered BLE cycling devices ({}):", devices.len());
                    for dev in devices {
                        let mut role_parts = Vec::new();
                        if dev.is_ftms {
                            role_parts.push("FTMS");
                        }
                        if dev.is_cps {
                            role_parts.push("CPS");
                        }
                        if dev.is_hr {
                            role_parts.push("HR");
                        }
                        let roles = if role_parts.is_empty() {
                            "OTHER".to_string()
                        } else {
                            role_parts.join("+")
                        };
                        println!(
                            "  - {} [{}] role={} connected={}",
                            dev.name, dev.address, roles, dev.connected
                        );
                    }
                }
                Err(err) => {
                    println!("BLE probe unavailable on this host: {err}");
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_BRIDGE_PORT, derive_allowed_origin};

    #[test]
    fn default_port_matches_architecture_spec() {
        assert_eq!(DEFAULT_BRIDGE_PORT, 8765);
    }

    #[test]
    fn derives_worker_origin_from_api_url() {
        assert_eq!(
            derive_allowed_origin("https://paincave.example.workers.dev"),
            Some("https://paincave.example.workers.dev".to_string())
        );
        assert_eq!(
            derive_allowed_origin("https://paincave.example.workers.dev/api/rides"),
            Some("https://paincave.example.workers.dev".to_string())
        );
    }

    #[test]
    fn rejects_empty_and_non_http_api_urls() {
        assert_eq!(derive_allowed_origin(""), None);
        assert_eq!(derive_allowed_origin("ftp://example.com"), None);
        assert_eq!(derive_allowed_origin("not a url"), None);
    }
}
</file>

<file path="scripts/activate-basement.sh">
# Run by deploy-basement.sh using the SSH login shell, with a tar archive on stdin.
set -eu
umask 077
bin="$HOME/.local/bin/trainer-bridge"
unit="$HOME/.config/systemd/user/paincave-bridge.service"
config="$HOME/.config/paincave/bridge.env"
name=paincave-bridge.service
if [ ! -r "$config" ]; then
  echo "Set up ~/.config/paincave/bridge.env on the trainer PC first (docs/DEPLOYMENT.md)." >&2
  exit 1
fi

# Read just the numeric port. A systemd EnvironmentFile is not a shell script.
port=$(sed -n 's/^PAINCAVE_BRIDGE_PORT=//p' "$config" | tail -1 | tr -d "\"'\r")
case ${port:-8765} in *[!0-9]*) echo "Invalid PAINCAVE_BRIDGE_PORT" >&2; exit 1 ;; esac
health() { curl -fsS --max-time 2 "http://127.0.0.1:${port:-8765}/health"; }
check_available() {
  if systemctl --user is-active --quiet "$name"; then
    state=$(health | python3 -c 'import json,sys; print(json.load(sys.stdin)["workout_state"])')
    if [ "$state" != idle ]; then
      echo "Workout state is $state. Deferring the update." >&2
      exit 75
    fi
  elif health >/dev/null 2>&1; then
    echo "A bridge outside $name already owns the port. Stop it before enabling automatic deployment." >&2
    exit 1
  fi
}
if [ "${1:-}" = preflight ]; then
  check_available
  uname -sm
  getconf LONG_BIT
  exit
fi

mkdir -p "$(dirname "$bin")" "$(dirname "$unit")" "$HOME/.local/share/paincave"
stage=$(mktemp -d "$(dirname "$bin")/.paincave-deploy.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
tar -xf - -C "$stage"
"$stage/trainer-bridge" --version
exec 9>"$(dirname "$bin")/.paincave-deploy.lock"
flock -x 9
was_active=false
if systemctl --user is-active --quiet "$name"; then
  was_active=true
  if cmp -s "$bin" "$stage/trainer-bridge" && cmp -s "$unit" "$stage/$name" && health >/dev/null; then
    systemctl --user enable "$name"
    echo "Bridge already up to date."
    exit 0
  fi
fi

# Preserve the previous files until the new service answers its health check.
if [ -f "$bin" ]; then cp -p "$bin" "$stage/previous-bin"; fi
if [ -f "$unit" ]; then cp -p "$unit" "$stage/previous-unit"; fi
check_available
if mv -f "$stage/trainer-bridge" "$bin" && install -m 644 "$stage/$name" "$unit" &&
   systemctl --user daemon-reload && systemctl --user restart "$name"; then
  for attempt in 1 2 3 4 5; do
    if systemctl --user is-active --quiet "$name" && health >/dev/null 2>&1 &&
       systemctl --user enable "$name"; then
      echo "Bridge installed and healthy."
      exit 0
    fi
    sleep 1
  done
fi
echo "Bridge failed its startup check. Restoring the previous installation." >&2
systemctl --user stop "$name" || true
if [ -f "$stage/previous-bin" ]; then mv -f "$stage/previous-bin" "$bin"; else rm -f "$bin"; fi
if [ -f "$stage/previous-unit" ]; then
  install -m 644 "$stage/previous-unit" "$unit"
else
  rm -f "$unit"
fi
systemctl --user daemon-reload
if "$was_active"; then systemctl --user start "$name"; fi
exit 1
</file>

<file path="scripts/autonomous-loop.sh">
#!/usr/bin/env bash
set -euo pipefail

# PainCave Outer Autonomous Loop (Ralph-style task runner with circuit breaker)
#
# Usage:
#   ./scripts/autonomous-loop.sh --dry-run
#   AGENT_CMD='claude -p' ./scripts/autonomous-loop.sh --max-iterations 10 --auto-commit
#
# AGENT_CMD receives the rendered iteration prompt on stdin and runs in REPO_ROOT.
# Examples:
#   AGENT_CMD='claude --dangerously-skip-permissions -p'
#   AGENT_CMD='codex exec -'

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

MAX_ITERATIONS=25
MAX_CONSECUTIVE_FAILURES=3
DRY_RUN=0
AUTO_COMMIT=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --dry-run) DRY_RUN=1; shift ;;
    --auto-commit) AUTO_COMMIT=1; shift ;;
    --max-iterations) MAX_ITERATIONS="$2"; shift 2 ;;
    --max-failures) MAX_CONSECUTIVE_FAILURES="$2"; shift 2 ;;
    *) echo "Unknown flag: $1" >&2; exit 1 ;;
  esac
done

mkdir -p automation/logs

LAST_TASK_ID=""
CONSECUTIVE_FAILURES=0
LAST_FAIL_LOG=""

for ((iter = 1; iter <= MAX_ITERATIONS; iter++)); do
  echo ""
  echo "========================================================================"
  echo " PainCave Autonomous Loop — Iteration $iter / $MAX_ITERATIONS"
  echo "========================================================================"

  NEXT_JSON="$(cargo run -q -p paincave-cli -- next-task --json)"
  ALL_DONE="$(cargo run -q -p paincave-cli -- next-task --field done)"
  TASK_ID="$(cargo run -q -p paincave-cli -- next-task --field id)"

  if [[ "$ALL_DONE" == "true" ]]; then
    echo "==> All tasks in automation/tasks.json are DONE. Exiting cleanly."
    exit 0
  fi

  if [[ -z "$TASK_ID" ]]; then
    echo "==> No unblocked tasks remain (remaining tasks are blocked). Exiting."
    exit 2
  fi

  if [[ "$TASK_ID" != "$LAST_TASK_ID" ]]; then
    LAST_TASK_ID="$TASK_ID"
    CONSECUTIVE_FAILURES=0
    LAST_FAIL_LOG=""
  fi

  ATTEMPT=$((CONSECUTIVE_FAILURES + 1))
  PROMPT_FILE="automation/logs/prompt-${TASK_ID}-attempt-${ATTEMPT}.md"
  RUN_LOG="automation/logs/run-${TASK_ID}-attempt-${ATTEMPT}.log"

  {
    cat automation/PROMPT_AUTONOMOUS.md
    echo ""
    echo "---"
    echo "## Assigned Task (\`TASK_ID=$TASK_ID\`, Attempt $ATTEMPT/$MAX_CONSECUTIVE_FAILURES)"
    echo '```json'
    echo "$NEXT_JSON"
    echo '```'
    echo ""
    echo "## Recent Progress Log"
    tail -n 60 automation/progress.md
    if [[ -n "$LAST_FAIL_LOG" && -f "$LAST_FAIL_LOG" ]]; then
      echo ""
      echo "## Previous Attempt Failure Output (Fix This Root Cause First)"
      echo '```text'
      tail -n 120 "$LAST_FAIL_LOG"
      echo '```'
    fi
  } > "$PROMPT_FILE"

  echo "==> Next unblocked task: $TASK_ID (attempt $ATTEMPT/$MAX_CONSECUTIVE_FAILURES)"
  echo "    Rendered prompt: $PROMPT_FILE"

  if [[ "$DRY_RUN" -eq 1 ]]; then
    echo "==> --dry-run enabled: skipping agent invocation."
    echo "    To run live, set AGENT_CMD (e.g. AGENT_CMD='claude -p') and remove --dry-run."
    exit 0
  fi

  if [[ -z "${AGENT_CMD:-}" ]]; then
    echo "ERROR: AGENT_CMD is not set. Example: AGENT_CMD='claude -p' ./scripts/autonomous-loop.sh" >&2
    exit 1
  fi

  set +e
  bash -c "$AGENT_CMD" < "$PROMPT_FILE" 2>&1 | tee "$RUN_LOG"
  AGENT_RC=${PIPESTATUS[0]}
  set -e

  echo "==> Running post-iteration verification for $TASK_ID"
  VERIFY_LOG="automation/logs/verify-${TASK_ID}-attempt-${ATTEMPT}.log"
  set +e
  {
    ./scripts/verify-task.sh "$TASK_ID"
    ./scripts/verify.sh
  } 2>&1 | tee "$VERIFY_LOG"
  VERIFY_RC=${PIPESTATUS[0]}
  set -e

  # Check current status in tasks.json
  CUR_STATUS="$(cargo run -q -p paincave-cli -- task-status "$TASK_ID")"

  if [[ "$CUR_STATUS" == "blocked" ]]; then
    echo "==> Agent marked $TASK_ID as BLOCKED. Halting for human input."
    exit 3
  fi

  if [[ "$AGENT_RC" -eq 0 && "$VERIFY_RC" -eq 0 ]]; then
    if [[ "$CUR_STATUS" != "done" ]]; then
      cargo run -q -p paincave-cli -- update-task "$TASK_ID" done --note "Completed and verified by autonomous loop (attempt $ATTEMPT)"
    fi
    if [[ "$AUTO_COMMIT" -eq 1 ]]; then
      git add -A
      if ! git diff --cached --quiet; then
        git commit -m "feat($TASK_ID): complete autonomous task $TASK_ID"
      fi
    fi
    CONSECUTIVE_FAILURES=0
    LAST_FAIL_LOG=""
    echo "==> Task $TASK_ID PASSED and recorded."
  else
    CONSECUTIVE_FAILURES=$((CONSECUTIVE_FAILURES + 1))
    LAST_FAIL_LOG="$VERIFY_LOG"
    echo "==> Attempt $ATTEMPT for $TASK_ID FAILED (agent_rc=$AGENT_RC, verify_rc=$VERIFY_RC)."
    if [[ "$CONSECUTIVE_FAILURES" -ge "$MAX_CONSECUTIVE_FAILURES" ]]; then
      echo "==> CIRCUIT BREAKER TRIPPED after $MAX_CONSECUTIVE_FAILURES consecutive failures on $TASK_ID."
      cargo run -q -p paincave-cli -- update-task "$TASK_ID" blocked --note "Circuit breaker tripped after $MAX_CONSECUTIVE_FAILURES failed attempts. See $VERIFY_LOG"
      exit 4
    fi
  fi
done

echo "==> Reached MAX_ITERATIONS ($MAX_ITERATIONS). Inspect automation/tasks.json to continue."
</file>

<file path="scripts/deploy-basement.sh">
#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
if [[ -z ${BASEMENT_HOST:-} || $BASEMENT_HOST == -* ]]; then
  echo "Set BASEMENT_HOST to the trainer PC's SSH destination." >&2
  exit 1
fi

if [[ ${1:-} == --watch ]]; then
  exec cargo run -q -p paincave-cli -- watch-basement
elif (( $# )); then
  echo "Usage: BASEMENT_HOST=user@trainer-pc scripts/deploy-basement.sh [--watch]" >&2
  exit 1
fi

remote=(ssh -o BatchMode=yes -o ConnectTimeout=5 "$BASEMENT_HOST")
platform=$("${remote[@]}" 'sh -s -- preflight' < scripts/activate-basement.sh)
case "$platform" in
  $'Linux x86_64\n64') target=x86_64-unknown-linux-gnu ;;
  $'Linux aarch64\n64') target=aarch64-unknown-linux-gnu ;;
  $'Linux armv7l\n32'|$'Linux aarch64\n32') target=armv7-unknown-linux-gnueabihf ;;
  *) echo "Unsupported trainer PC platform: $platform" >&2; exit 1 ;;
esac

binary_dir=${CARGO_TARGET_DIR:-target}
args=()
if [[ $target != "$(rustc -vV | sed -n 's/^host: //p')" ]]; then
  case $target in
    aarch64-*) compiler=aarch64-linux-gnu-gcc ;;
    armv7-*) compiler=arm-linux-gnueabihf-gcc ;;
    x86_64-*) compiler=x86_64-linux-gnu-gcc ;;
  esac
  if ! command -v "$compiler" >/dev/null; then
    echo "Cross-build needs $compiler and the Rust target $target on the laptop." >&2
    exit 1
  fi
  target_key=${target//-/_}
  export "CARGO_TARGET_${target_key^^}_LINKER=$compiler"
  args=(--target "$target")
  binary_dir="$binary_dir/$target"
fi

cargo test --locked -p paincave-bridge
cargo build --locked --release --bin trainer-bridge "${args[@]}"

# Stream both artifacts through the same SSH connection while explicitly invoking
# POSIX sh on the remote host (even if the user's login shell is non-POSIX).
activate_b64=$(base64 < scripts/activate-basement.sh | tr -d '\n')
tar -cf - -C "$binary_dir/release" trainer-bridge \
  -C "$PWD/crates/trainer-bridge/systemd" paincave-bridge.service |
  "${remote[@]}" "sh -c 'f=\$(mktemp); trap \"rm -f \$f\" EXIT; printf %s $activate_b64 | base64 -d > \"\$f\" && sh \"\$f\"'"
</file>

<file path="scripts/verify-task.sh">
#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

if [[ $# -lt 1 ]]; then
  echo "Usage: ./scripts/verify-task.sh <TASK_ID>" >&2
  exit 1
fi

exec cargo run -q -p paincave-cli -- verify-task "$1"
</file>

<file path="scripts/verify.sh">
#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

exec cargo run -q -p paincave-cli -- verify "$@"
</file>

<file path="AGENTS.md">
# PainCave — Agent Guide & Engineering Invariants

PainCave is a single-user indoor/outdoor cycling training system built for a **Linux basement trainer PC** (Wahoo KICKR v5 + Polar H10), a **Cloudflare Free Tier hub** (REST API + Stateless MCP Server + D1 + R2 + Hosted PWA), and a **Rust `trainer-bridge` daemon**.

## Architectural Invariants (Never Violate)

1. **Zero Basement Development / Zero LLM Keys in the Basement**
   - The basement Linux PC only runs `trainer-bridge` (a single Rust binary managed by `systemd`) and opens the Cloudflare-hosted Chrome PWA.
   - All LLM interactions happen via the Cloudflare Worker's remote `/mcp` endpoint from any client.

2. **Daemon Owns Real-Time Control & Local Recording**
   - `crates/trainer-bridge` MUST own the 1Hz workout clock, ERG/SIM control loop, ERG spiral-of-death protection, local crash-safe SQLite/JSONL recording, `.fit` encoding, and retryable upload queue.
   - `crates/paincave-web` is strictly a stateless live display, workout/calendar manager, and remote control over `ws://127.0.0.1:8765/ws`. Never move the 1Hz control loop or authoritative ride recorder into browser tab timers (Chrome throttles background tabs).

3. **Hardware Abstraction (`TrainerTransport` Trait)**
   - Every hardware backend in `crates/trainer-bridge` implements `TrainerTransport`:
     - `MockTransport` (mandatory — powers autonomous E2E simulation without physical hardware)
     - `BleTransport` (`btleplug` + `ftms` for KICKR v5 FTMS `0x1826` & Polar H10 HR `0x180D`)
     - `AntTransport` (optional phase-2 ANT+ FE-C + HR backend behind the exact same trait)

4. **Cloudflare Workers Best Practices (Free Tier Safe)**
   - Use `wrangler.jsonc` with current `compatibility_date`, `compatibility_flags: ["nodejs_compat"]`, and `observability.enabled = true`.
   - Never hand-write `Env` interfaces; generate via `wrangler types` and use `satisfies ExportedHandler<Env>`.
   - Respect the **10ms Workers Free Tier CPU limit**: run ride summary + $O(N)$ prefix-sum MMP computation in `trainer-bridge` / browser prior to upload; keep Worker handlers fast, streaming, and stateless.
   - Never store request-scoped state in module-level variables.
   - Never leave floating promises; always `await`, `return`, or pass to `ctx.waitUntil(...)` (never destructure `ctx`).
   - Use Web Crypto (`crypto.randomUUID()`, `crypto.getRandomValues()`, `crypto.subtle.timingSafeEqual` on SHA-256 hashes) for all tokens/secrets. Never commit secrets or `.dev.vars`.
   - Never blanket-wrap `/mcp` or device upload endpoints in Cloudflare Access.

5. **Deterministic Physiology & LLM Guardrails**
   - All physiological metrics (NP, IF, TSS, VI, EF, Pw:HR, MMP, CP/W', CTL/ATL/TSB, interval compliance) are computed deterministically in code—never rely on LLM arithmetic.
   - Every ride upload MUST carry a client-generated `ride_uuid` enforced as `UNIQUE` in D1 for idempotency.
   - Historical rides snapshot `ftp_snapshot` / `lthr_snapshot` from `athlete_thresholds` effective on the ride date.
   - Strava is an **outbound sink only** (upload `.fit` via `POST /api/v3/uploads`); never depend on Strava API streams as source-of-truth for LLM analysis.

6. **Public Repository Security Rules (Repo Is Public)**
   - NEVER commit personal usernames, home directory paths (`/home/<user>`, `/Users/<user>`), email addresses, real athlete ride data, or local timezone/location guesses.
   - NEVER commit real Cloudflare account IDs, real D1 database IDs, `wrangler.local.jsonc`, `.dev.vars`, `secrets.json`, `bridge.env`, or any real API keys/tokens.
   - Worker auth MUST fail closed (503) if auth secrets are unset—never fall back to default secrets.
   - `scripts/verify.sh` enforces a strict tracked-file secret & PII scan on every verification pass.

7. **French-First Localization (`fr-CA` Default, `en` Secondary)**
   - All user-facing UI labels, chart legends, tooltips, status messages, and calendar controls default to Quebec French (`Locale::FrCa`) and provide complete `Locale::En` translations via `crates/paincave-web/src/i18n.rs`. Never ship untranslated English literals in UI views.

## Autonomous Workflow Protocol

When working autonomously on this repository:

   - Look in `crates/paincave-worker/` (`workers-rs` + `wrangler.jsonc` + `wasm32-unknown-unknown`) and `crates/paincave-web/` (Leptos CSR + Trunk + pure CSS WASM PWA) and `crates/paincave-core/` (shared domain core).
   - Check the next unblocked task:
     ```bash
     cargo run -q -p paincave-cli -- next-task
     ```
2. Read the task's `acceptance_criteria`, `files_expected`, and `verify_cmd` in `automation/tasks.json`, plus the relevant sections of `docs/ARCHITECTURE.md`, `docs/DATA_MODEL.md`, and `docs/MCP_SPEC.md`.
3. Mark the task `in_progress`:
   ```bash
   cargo run -q -p paincave-cli -- update-task <TASK_ID> in_progress --note "Starting implementation"
   ```
4. Implement cleanly with tight, focused changes and unit/integration tests.
5. Run both the task verification command and the repo verification gate:
   ```bash
   ./scripts/verify-task.sh <TASK_ID>
   ./scripts/verify.sh
   ```
6. Mark the task `done` (the script automatically re-runs `verify_cmd` before allowing `done`):
   ```bash
   cargo run -q -p paincave-cli -- update-task <TASK_ID> done --note "Concise summary of what was implemented and verified"
   ```
7. Never weaken tests, disable lint rules, or bypass verification gates to make a task pass. If genuinely blocked (e.g., missing credentials or physical hardware), mark `blocked` with a clear explanation in `automation/progress.md`.
</file>

<file path="crates/paincave-cli/src/sim_e2e.rs">
//! 15-step two-user vertical E2E simulation driver exercising Worker <-> Bridge <-> MCP & WebSocket.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::{NaiveDate, SecondsFormat, Utc};
use futures_util::{SinkExt, StreamExt};
use paincave_core::crypto::{generate_uuid_v4, hmac_sha256_base64};
use paincave_core::protocol::{BridgeCommand, BridgeEvent, WorkoutExecutionState};
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};
use tokio::time::{Instant, sleep, timeout};
use tokio_tungstenite::{connect_async, tungstenite::Message};

use crate::repo_root;

fn require_env(name: &str) -> Result<String> {
    std::env::var(name)
        .ok()
        .filter(|s| !s.is_empty())
        .with_context(|| format!("Missing required environment variable: {name}"))
}

fn shift_iso_day(day: &str, delta_days: i64) -> Result<String> {
    let dt = NaiveDate::parse_from_str(day, "%Y-%m-%d")?;
    Ok((dt + chrono::Duration::days(delta_days))
        .format("%Y-%m-%d")
        .to_string())
}

fn escape_sql(v: &str) -> String {
    v.replace('\'', "''")
}

fn pct_encode_cookie_value(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(char::from(*byte));
        } else {
            out.push('%');
            let hi = (byte >> 4) & 0x0f;
            let lo = byte & 0x0f;
            out.push(
                char::from_digit(u32::from(hi), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
            out.push(
                char::from_digit(u32::from(lo), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
        }
    }
    out
}

fn seed_better_auth_session(
    worker_dir: &Path,
    wrangler_state_dir: &str,
    secret: &str,
    name: &str,
    email: &str,
    indoor_trainer: bool,
) -> Result<String> {
    let user_id = generate_uuid_v4();
    let session_id = generate_uuid_v4();
    let session_token = generate_uuid_v4();
    let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    let expires =
        (Utc::now() + chrono::Duration::days(30)).to_rfc3339_opts(SecondsFormat::Millis, true);
    let sports_json = if indoor_trainer {
        "[\"cycling\",\"strength\"]"
    } else {
        "[\"running\",\"strength\"]"
    };
    let features_json = json!({ "indoor_trainer": indoor_trainer }).to_string();

    let sql = format!(
        "INSERT INTO user (id, name, email, emailVerified, image, createdAt, updatedAt) VALUES ('{}', '{}', '{}', 1, NULL, '{}', '{}'); \
         INSERT INTO session (id, expiresAt, token, createdAt, updatedAt, ipAddress, userAgent, userId) VALUES ('{}', '{}', '{}', '{}', '{}', NULL, NULL, '{}'); \
         INSERT OR IGNORE INTO athlete_profile (user_id, display_name, timezone, units, primary_sports_json, features_json) VALUES ('{}', '{}', 'UTC', 'metric', '{}', '{}');",
        escape_sql(&user_id),
        escape_sql(name),
        escape_sql(&email.to_ascii_lowercase()),
        escape_sql(&now),
        escape_sql(&now),
        escape_sql(&session_id),
        escape_sql(&expires),
        escape_sql(&session_token),
        escape_sql(&now),
        escape_sql(&now),
        escape_sql(&user_id),
        escape_sql(&user_id),
        escape_sql(name),
        escape_sql(sports_json),
        escape_sql(&features_json),
    );

    let out = Command::new("wrangler")
        .args([
            "d1",
            "execute",
            "paincave-db",
            "--local",
            "--persist-to",
            wrangler_state_dir,
            "--command",
            &sql,
        ])
        .current_dir(worker_dir)
        .output()?;
    if !out.status.success() {
        bail!(
            "wrangler d1 execute failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // Matches Better Auth signed cookie format: base64(HMAC-SHA256(secret, token))
    let sig = hmac_sha256_base64(secret, &session_token);
    let signed = format!("{session_token}.{sig}");
    Ok(format!(
        "better-auth.session_token={}",
        pct_encode_cookie_value(&signed)
    ))
}

async fn call_mcp_tool(
    client: &reqwest::Client,
    worker_url: &str,
    mcp_token: &str,
    tool_name: &str,
    args: Value,
    expect_error: bool,
) -> Result<Value> {
    let resp = client
        .post(format!("{worker_url}/mcp"))
        .bearer_auth(mcp_token)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": tool_name,
                "arguments": args,
            }
        }))
        .send()
        .await?;
    if resp.status().as_u16() != 200 {
        bail!("MCP HTTP status {} for {tool_name}", resp.status());
    }
    let payload: Value = resp.json().await?;
    let result = payload
        .get("result")
        .with_context(|| format!("Missing MCP result for {tool_name}: {payload}"))?;
    let is_err = result
        .get("isError")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if expect_error {
        if !is_err {
            bail!("Expected MCP tool {tool_name} to return error");
        }
        return Ok(result.clone());
    }
    if is_err {
        bail!("MCP tool {tool_name} returned error: {result}");
    }
    if let Some(sc) = result.get("structuredContent")
        && !sc.is_null()
    {
        return Ok(sc.clone());
    }
    let txt = result["content"][0]["text"]
        .as_str()
        .with_context(|| format!("Missing text content for {tool_name}"))?;
    Ok(serde_json::from_str(txt)?)
}

struct BridgeOutcome {
    ride_uuid: String,
    fit_bytes: usize,
    sent_fault: bool,
    saw_fault_drop: bool,
    saw_post_fault_recovery: bool,
    max_watts: u16,
}

async fn run_bridge_workout_session(
    ws_url: &str,
    flat: &Value,
    planned_session_id: &str,
) -> Result<BridgeOutcome> {
    let (mut ws, _) = connect_async(ws_url).await?;
    let steps = serde_json::from_value(flat["steps"].clone())?;
    let load_cmd = BridgeCommand::LoadWorkout {
        workout_id: flat["workout_id"].as_str().map(ToOwned::to_owned),
        planned_session_id: Some(planned_session_id.to_owned()),
        name: flat["name"].as_str().unwrap_or("E2E Workout").to_owned(),
        ftp_watts: flat["ftp_watts"].as_u64().unwrap_or(250) as u16,
        lthr_bpm: flat["lthr_bpm"].as_u64().map(|n| n as u16),
        hrmax_bpm: flat["hrmax_bpm"].as_u64().map(|n| n as u16),
        weight_kg: flat["weight_kg"].as_f64(),
        steps,
        route: None,
    };

    ws.send(Message::Text(serde_json::to_string(&load_cmd)?.into()))
        .await?;
    ws.send(Message::Text(
        serde_json::to_string(&BridgeCommand::Start)?.into(),
    ))
    .await?;

    let mut saw_running = false;
    let mut sent_fault = false;
    let mut saw_fault_drop = false;
    let mut saw_post_fault_recovery = false;
    let mut sent_stop = false;
    let mut max_watts = 0_u16;

    let deadline = Instant::now() + Duration::from_secs(35);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            bail!(
                "Timed out waiting for bridge workout completion (saw_running={saw_running}, sent_fault={sent_fault}, sent_stop={sent_stop})"
            );
        }
        let msg = timeout(remaining, ws.next())
            .await
            .context("WebSocket receive timeout")?;
        let Some(frame) = msg else {
            bail!("Bridge WebSocket closed unexpectedly");
        };
        let frame = frame?;
        let Message::Text(txt) = frame else {
            continue;
        };
        let Ok(evt) = serde_json::from_str::<BridgeEvent>(&txt) else {
            continue;
        };

        match evt {
            BridgeEvent::Error { code, message } => {
                bail!("Bridge emitted error event {code}: {message}");
            }
            BridgeEvent::Telemetry {
                state,
                elapsed_s,
                watts,
                cadence_rpm,
                ..
            } => {
                if let Some(w) = watts {
                    max_watts = max_watts.max(w);
                }
                if state == WorkoutExecutionState::Running {
                    saw_running = true;
                }
                if saw_running && !sent_fault && elapsed_s >= 120 {
                    sent_fault = true;
                    let fault = BridgeCommand::InjectMockFault {
                        cadence_zero_seconds: 5,
                    };
                    ws.send(Message::Text(serde_json::to_string(&fault)?.into()))
                        .await?;
                }
                if sent_fault
                    && (state == WorkoutExecutionState::AutoPaused || cadence_rpm == Some(0))
                {
                    saw_fault_drop = true;
                }
                if sent_fault
                    && state == WorkoutExecutionState::Running
                    && watts.unwrap_or(0) > 100
                    && elapsed_s >= 220
                {
                    saw_post_fault_recovery = true;
                }
                if !sent_stop && (state == WorkoutExecutionState::Completed || elapsed_s >= 600) {
                    sent_stop = true;
                    let stop = BridgeCommand::StopAndSave {
                        name: None,
                        rpe: Some(7),
                        feel: Some(4),
                        notes: Some("Vertical E2E 60x mock ride".to_owned()),
                        upload_strava: None,
                    };
                    ws.send(Message::Text(serde_json::to_string(&stop)?.into()))
                        .await?;
                }
            }
            BridgeEvent::RideSaved {
                ride_uuid,
                fit_bytes,
                ..
            } => {
                let _ = ws.close(None).await;
                return Ok(BridgeOutcome {
                    ride_uuid,
                    fit_bytes,
                    sent_fault,
                    saw_fault_drop,
                    saw_post_fault_recovery,
                    max_watts,
                });
            }
            BridgeEvent::SessionState { .. }
            | BridgeEvent::RideSummaryPreview { .. }
            | BridgeEvent::UploadStatusUpdate { .. } => {}
        }
    }
}

pub async fn run(worker_url_raw: &str, bridge_url_raw: &str) -> Result<()> {
    let worker_url = worker_url_raw.trim_end_matches('/');
    let bridge_url = bridge_url_raw.trim_end_matches('/');
    let root = repo_root()?;
    let worker_dir = root.join("crates/paincave-worker");

    let better_auth_secret = require_env("E2E_BETTER_AUTH_SECRET")?;
    let wrangler_state_dir = require_env("E2E_WRANGLER_STATE")?;
    let bridge_token = require_env("E2E_BRIDGE_TOKEN")?;
    let mcp_token_a = require_env("E2E_MCP_TOKEN")?;
    let today = Utc::now().format("%Y-%m-%d").to_string();
    let tomorrow = shift_iso_day(&today, 1)?;
    let day_after = shift_iso_day(&today, 2)?;
    let client = reqwest::Client::new();

    println!("[e2e] 1. Verifying Worker & Bridge health endpoints...");
    let (wh, bh) = tokio::try_join!(
        client.get(format!("{worker_url}/api/health")).send(),
        client.get(format!("{bridge_url}/health")).send(),
    )?;
    if wh.status().as_u16() != 200 || bh.status().as_u16() != 200 {
        bail!(
            "Health check failed: worker={} bridge={}",
            wh.status(),
            bh.status()
        );
    }

    println!("[e2e] 2. Verifying Google-only auth endpoints & seeding User A (Cyclist)...");
    let (social_res, legacy_login_res, email_signup_res) = tokio::try_join!(
        client
            .post(format!("{worker_url}/api/auth/sign-in/social"))
            .header("Origin", worker_url)
            .json(&json!({ "provider": "google", "callbackURL": "/", "errorCallbackURL": "/" }))
            .send(),
        client
            .post(format!("{worker_url}/api/auth/login"))
            .json(&json!({ "password": "unused" }))
            .send(),
        client
            .post(format!("{worker_url}/api/auth/sign-up/email"))
            .header("Origin", worker_url)
            .json(
                &json!({ "name": "Test", "email": "test@example.com", "password": "password-123" })
            )
            .send(),
    )?;
    if social_res.status().as_u16() != 200 {
        bail!(
            "Expected Google OAuth initiation 200, got {}",
            social_res.status()
        );
    }
    let social_body: Value = social_res.json().await?;
    if !social_body["url"]
        .as_str()
        .unwrap_or("")
        .contains("accounts.google.com")
    {
        bail!("Expected accounts.google.com in social url: {social_body}");
    }
    if legacy_login_res.status().as_u16() != 404 {
        bail!(
            "Expected /api/auth/login -> 404, got {}",
            legacy_login_res.status()
        );
    }
    let signup_code = email_signup_res.status().as_u16();
    if signup_code != 400 && signup_code != 404 {
        bail!("Expected email signup disabled (400/404), got {signup_code}");
    }

    let cookie_a = seed_better_auth_session(
        &worker_dir,
        &wrangler_state_dir,
        &better_auth_secret,
        "Cyclist E2E",
        "cyclist-e2e@example.com",
        true,
    )?;

    let prof_a_res = client
        .get(format!("{worker_url}/api/athlete/profile"))
        .header("Cookie", &cookie_a)
        .send()
        .await?;
    if prof_a_res.status().as_u16() != 200 {
        bail!("Profile A fetch failed: {}", prof_a_res.status());
    }
    let prof_a: Value = prof_a_res.json().await?;
    if prof_a["profile"]["features"]["indoor_trainer"].as_bool() != Some(true) {
        bail!("Primary user expected indoor_trainer=true, got {prof_a}");
    }

    let th_res = client
        .post(format!("{worker_url}/api/athlete/thresholds"))
        .header("Cookie", &cookie_a)
        .json(&json!({
            "effective_from": today,
            "ftp_watts": 260,
            "lthr_bpm": 172,
            "hrmax_bpm": 190,
            "weight_kg": 72
        }))
        .send()
        .await?;
    if th_res.status().as_u16() != 201 {
        bail!("Threshold POST failed: {}", th_res.status());
    }

    println!("[e2e] 3. Creating & scheduling User A cycling workout via MCP...");
    let created_a = call_mcp_tool(
        &client,
        worker_url,
        &mcp_token_a,
        "create_workout",
        json!({
            "spec": {
                "schema_version": 1,
                "name": "E2E 10m Threshold Test",
                "description": "Compact 600s ride executed at 60x mock speed",
                "category": "threshold",
                "steps": [
                    { "type": "ramp", "duration_s": 180, "start_ftp": 0.5, "end_ftp": 0.7, "label": "Warmup", "cadence_rpm": 88 },
                    { "type": "steady", "duration_s": 240, "target_ftp": 1.0, "label": "Threshold Block", "cadence_rpm": 92 },
                    { "type": "steady", "duration_s": 180, "target_ftp": 0.5, "label": "Cooldown", "cadence_rpm": 85 },
                ],
            },
            "dry_run": false,
        }),
        false,
    )
    .await?;
    let workout_a_id = created_a["workout_id"]
        .as_str()
        .context("Missing workout_id A")?
        .to_owned();

    let scheduled_a = call_mcp_tool(
        &client,
        worker_url,
        &mcp_token_a,
        "schedule_workout",
        json!({
            "scheduled_date": today,
            "workout_id": workout_a_id,
            "coach_rationale": "E2E automated session",
        }),
        false,
    )
    .await?;
    let planned_session_id = scheduled_a["session"]["id"]
        .as_str()
        .or_else(|| scheduled_a["session_id"].as_str())
        .context("Missing planned session ID")?
        .to_owned();

    println!("[e2e] 4. Fetching flattened workout steps for Rust trainer-bridge...");
    let flat_res = client
        .get(format!(
            "{worker_url}/api/workouts/{workout_a_id}/flattened"
        ))
        .header("Cookie", &cookie_a)
        .send()
        .await?;
    if flat_res.status().as_u16() != 200 {
        bail!("Flattened workout failed: {}", flat_res.status());
    }
    let flat: Value = flat_res.json().await?;
    if flat["steps"].as_array().map_or(0, Vec::len) != 3 {
        bail!("Expected 3 flattened steps, got {flat}");
    }

    println!("[e2e] 5. Driving 60x mock ride over WebSocket + injecting 5s cadence=0 fault...");
    let ws_url = format!("{}/ws", bridge_url.replacen("http", "ws", 1));
    let bridge_outcome = run_bridge_workout_session(&ws_url, &flat, &planned_session_id).await?;
    if bridge_outcome.fit_bytes <= 50
        || !bridge_outcome.sent_fault
        || bridge_outcome.max_watts <= 180
    {
        bail!(
            "Bridge outcome invariant failed: fit_bytes={}, sent_fault={}, max_watts={}",
            bridge_outcome.fit_bytes,
            bridge_outcome.sent_fault,
            bridge_outcome.max_watts
        );
    }
    println!(
        "[e2e]    Ride saved locally ({}, {} bytes, saw_fault_drop={}, saw_post_fault_recovery={})",
        bridge_outcome.ride_uuid,
        bridge_outcome.fit_bytes,
        bridge_outcome.saw_fault_drop,
        bridge_outcome.saw_post_fault_recovery
    );

    println!("[e2e] 6. Polling Worker D1/R2 for Rust background upload arrival...");
    let mut detail_a: Option<Value> = None;
    for _ in 0..60 {
        let res = client
            .get(format!(
                "{worker_url}/api/rides/{}",
                bridge_outcome.ride_uuid
            ))
            .header("Cookie", &cookie_a)
            .send()
            .await?;
        if res.status().as_u16() == 200 {
            detail_a = Some(res.json().await?);
            break;
        }
        sleep(Duration::from_millis(250)).await;
    }
    let detail_a = detail_a.context("Timed out waiting for Rust trainer-bridge upload")?;
    if detail_a["ride"]["fit_bytes"].as_u64().unwrap_or(0) <= 50
        || detail_a["ride"]["np_watts"].as_f64().unwrap_or(0.0) <= 100.0
        || detail_a["ride"]["tss"].as_f64().unwrap_or(0.0) <= 0.0
        || detail_a["intervals"].as_array().map_or(0, Vec::len) < 1
        || detail_a["peaks"].as_array().map_or(0, Vec::len) < 1
    {
        bail!("Unexpected detail_a payload: {detail_a}");
    }

    println!("[e2e] 7. Downloading User A .fit binary from R2 and verifying .FIT header...");
    let fit_res = client
        .get(format!(
            "{worker_url}/api/rides/{}/fit",
            bridge_outcome.ride_uuid
        ))
        .header("Cookie", &cookie_a)
        .send()
        .await?;
    if fit_res.status().as_u16() != 200 {
        bail!("FIT download failed: {}", fit_res.status());
    }
    let fit_bytes = fit_res.bytes().await?.to_vec();
    if fit_bytes.len() != detail_a["ride"]["fit_bytes"].as_u64().unwrap_or(0) as usize
        || fit_bytes.get(8..12) != Some(b".FIT")
    {
        bail!("Downloaded FIT binary header/size mismatch");
    }

    println!("[e2e] 8. Verifying idempotent duplicate upload handling...");
    let ride = &detail_a["ride"];
    let pz = if !ride["power_zones"].is_null() {
        ride["power_zones"].clone()
    } else if let Some(s) = ride["power_zones_json"].as_str() {
        serde_json::from_str(s)?
    } else {
        json!({})
    };
    let hrz = if !ride["hr_zones"].is_null() {
        ride["hr_zones"].clone()
    } else if let Some(s) = ride["hr_zones_json"].as_str() {
        serde_json::from_str(s)?
    } else {
        json!({})
    };
    let qf = if !ride["quality_flags"].is_null() {
        ride["quality_flags"].clone()
    } else if let Some(s) = ride["quality_flags_json"].as_str() {
        serde_json::from_str(s)?
    } else {
        json!({})
    };

    let intervals_arr: Vec<Value> = detail_a["intervals"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|iv| {
            let is_work = iv["is_work_interval"]
                .as_bool()
                .unwrap_or_else(|| iv["is_work_interval"].as_i64().unwrap_or(0) != 0);
            json!({
                "step_index": iv["step_index"],
                "label": iv["label"],
                "mode": iv["mode"],
                "is_work_interval": is_work,
                "planned_duration_s": iv["planned_duration_s"],
                "actual_duration_s": iv["actual_duration_s"],
                "target_watts": iv["target_watts"],
                "actual_avg_watts": iv["actual_avg_watts"],
                "pct_of_target": iv["pct_of_target"],
                "avg_hr": iv["avg_hr"],
                "max_hr": iv["max_hr"],
                "hr_drift_bpm": iv["hr_drift_bpm"],
                "avg_cadence": iv["avg_cadence"],
                "erg_bias_pct": iv["erg_bias_pct"],
                "status": iv["status"],
            })
        })
        .collect();
    let peaks_arr: Vec<Value> = detail_a["peaks"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            json!({
                "duration_s": p["duration_s"],
                "watts": p["watts"],
                "w_per_kg": p["w_per_kg"],
            })
        })
        .collect();

    let summary_val = json!({
        "ride_uuid": ride["ride_uuid"],
        "name": ride["name"],
        "source": "indoor_bridge",
        "workout_id": ride["workout_id"],
        "planned_session_id": ride["planned_session_id"],
        "started_at": ride["started_at"],
        "ride_day": ride["ride_day"],
        "duration_s": ride["duration_s"],
        "elapsed_s": ride["elapsed_s"],
        "work_kj": ride["work_kj"],
        "avg_power": ride["avg_power"],
        "np_watts": ride["np_watts"],
        "intensity_factor": ride["intensity_factor"],
        "tss": ride["tss"],
        "variability_index": ride["variability_index"],
        "avg_hr": ride["avg_hr"],
        "max_hr": ride["max_hr"],
        "efficiency_factor": ride["efficiency_factor"],
        "pw_hr_decoupling": ride["pw_hr_decoupling"],
        "hrr_60s": ride["hrr_60s"],
        "time_gt_90_hrmax_s": ride["time_gt_90_hrmax_s"],
        "avg_cadence": ride["avg_cadence"],
        "compliance_pct": ride["compliance_pct"],
        "power_zones": pz,
        "hr_zones": hrz,
        "quality_flags": qf,
        "ftp_snapshot": ride["ftp_snapshot"],
        "lthr_snapshot": ride["lthr_snapshot"],
        "hrmax_snapshot": ride["hrmax_snapshot"],
        "weight_kg_snapshot": ride["weight_kg_snapshot"],
        "rpe": ride["rpe"],
        "feel": ride["feel"],
        "notes": ride["notes"],
        "intervals": intervals_arr,
        "peaks": peaks_arr,
    });

    let dup_form = Form::new()
        .text("summary", serde_json::to_string(&summary_val)?)
        .part(
            "fit",
            Part::bytes(fit_bytes)
                .file_name("ride.fit")
                .mime_str("application/vnd.ant.fit")?,
        );
    let dup_res = client
        .post(format!("{worker_url}/api/rides"))
        .header("X-Bridge-Token", &bridge_token)
        .multipart(dup_form)
        .send()
        .await?;
    let dup_status = dup_res.status().as_u16();
    let dup_txt = dup_res.text().await?;
    if dup_status != 200 {
        bail!("Duplicate POST /api/rides failed ({dup_status}): {dup_txt}");
    }
    let dup_json: Value = serde_json::from_str(&dup_txt)?;
    if dup_json["idempotent"].as_bool() != Some(true) {
        bail!("Expected idempotent=true, got {dup_txt}");
    }

    println!("[e2e] 9. Verifying User A MCP read tools & OAuth 2.1 metadata...");
    let (mcp_ride_a, mcp_ts_a, mcp_fit_a, oauth_meta) = tokio::try_join!(
        call_mcp_tool(
            &client,
            worker_url,
            &mcp_token_a,
            "get_ride_detail",
            json!({ "ride_uuid": bridge_outcome.ride_uuid }),
            false,
        ),
        call_mcp_tool(
            &client,
            worker_url,
            &mcp_token_a,
            "get_ride_timeseries",
            json!({ "ride_uuid": bridge_outcome.ride_uuid, "bucket_seconds": 30 }),
            false,
        ),
        call_mcp_tool(
            &client,
            worker_url,
            &mcp_token_a,
            "get_fitness_overview",
            json!({ "days": 14 }),
            false,
        ),
        async {
            client
                .get(format!("{worker_url}/.well-known/oauth-protected-resource"))
                .send()
                .await
                .map_err(anyhow::Error::from)
        },
    )?;
    if mcp_ride_a["ride"]["ride_uuid"].as_str() != Some(bridge_outcome.ride_uuid.as_str())
        || mcp_ts_a["points"].as_array().map_or(0, Vec::len) < 5
        || mcp_fit_a["current_pmc"]["atl"].as_f64().unwrap_or(0.0) <= 0.0
        || oauth_meta.status().as_u16() != 200
    {
        bail!("MCP Read A assertions failed");
    }

    println!("[e2e] 10. Onboarding User B (Garmin Runner) via Google-style Better Auth session...");
    let cookie_b = seed_better_auth_session(
        &worker_dir,
        &wrangler_state_dir,
        &better_auth_secret,
        "Runner E2E",
        "runner-e2e@example.com",
        false,
    )?;
    let prof_b_res = client
        .get(format!("{worker_url}/api/athlete/profile"))
        .header("Cookie", &cookie_b)
        .send()
        .await?;
    if prof_b_res.status().as_u16() != 200 {
        bail!("Profile B failed: {}", prof_b_res.status());
    }
    let prof_b: Value = prof_b_res.json().await?;
    if prof_b["profile"]["features"]["indoor_trainer"].as_bool() != Some(false) {
        bail!("Secondary user expected indoor_trainer=false, got {prof_b}");
    }

    println!("[e2e] 11. Minting User B per-user importer & MCP device tokens...");
    let (imp_tok_res, mcp_tok_res) = tokio::try_join!(
        client
            .post(format!("{worker_url}/api/auth/tokens"))
            .header("Cookie", &cookie_b)
            .json(&json!({ "label": "Runner Importer", "scope": "importer" }))
            .send(),
        client
            .post(format!("{worker_url}/api/auth/tokens"))
            .header("Cookie", &cookie_b)
            .json(&json!({ "label": "Runner MCP", "scope": "mcp" }))
            .send(),
    )?;
    if imp_tok_res.status().as_u16() != 201 || mcp_tok_res.status().as_u16() != 201 {
        bail!("Token minting failed");
    }
    let importer_token_b = imp_tok_res.json::<Value>().await?["token"]
        .as_str()
        .context("Missing importer token B")?
        .to_owned();
    let mcp_token_b = mcp_tok_res.json::<Value>().await?["token"]
        .as_str()
        .context("Missing MCP token B")?
        .to_owned();

    println!(
        "[e2e] 12. Ingesting User B Garmin run + laps + 7d HRV/sleep biometrics via batch import..."
    );
    let runner_ride_uuid = "550e8400-e29b-41d4-a716-44665544b001";
    let biometrics_b: Vec<Value> = (0_i64..7)
        .map(|idx| {
            Ok(json!({
                "day": shift_iso_day(&today, -idx)?,
                "hrv_rmssd_ms": if idx == 0 { 64 } else { 68 },
                "hrv_status": "BALANCED",
                "resting_hr_bpm": 49,
                "sleep_duration_s": 27900,
                "sleep_score": 84,
                "body_battery_high": 88,
            }))
        })
        .collect::<Result<Vec<Value>>>()?;

    let mut run_summary_b = serde_json::Map::new();
    run_summary_b.insert("ride_uuid".into(), json!(runner_ride_uuid));
    run_summary_b.insert("name".into(), json!("Garmin Morning 10k Tempo"));
    run_summary_b.insert("source".into(), json!("external_sync"));
    run_summary_b.insert("started_at".into(), json!(format!("{today}T06:30:00Z")));
    run_summary_b.insert("ride_day".into(), json!(today));
    run_summary_b.insert("duration_s".into(), json!(2850));
    run_summary_b.insert("elapsed_s".into(), json!(2850));
    run_summary_b.insert("work_kj".into(), json!(0));
    run_summary_b.insert("avg_power".into(), Value::Null);
    run_summary_b.insert("np_watts".into(), Value::Null);
    run_summary_b.insert("intensity_factor".into(), json!(0.94));
    run_summary_b.insert("tss".into(), json!(70));
    run_summary_b.insert("variability_index".into(), Value::Null);
    run_summary_b.insert("avg_hr".into(), json!(161));
    run_summary_b.insert("max_hr".into(), json!(176));
    run_summary_b.insert("efficiency_factor".into(), Value::Null);
    run_summary_b.insert("pw_hr_decoupling".into(), Value::Null);
    run_summary_b.insert("hrr_60s".into(), Value::Null);
    run_summary_b.insert("time_gt_90_hrmax_s".into(), json!(180));
    run_summary_b.insert("avg_cadence".into(), json!(174));
    run_summary_b.insert("compliance_pct".into(), Value::Null);
    run_summary_b.insert(
        "power_zones".into(),
        json!({ "z1": 0, "z2": 0, "z3": 0, "z4": 0, "z5": 0, "z6": 0, "z7": 0 }),
    );
    run_summary_b.insert(
        "hr_zones".into(),
        json!({ "z1": 100, "z2": 600, "z3": 900, "z4": 1100, "z5": 150 }),
    );
    run_summary_b.insert(
        "quality_flags".into(),
        json!({
            "power_dropouts_s": 0,
            "hr_dropouts_s": 0,
            "erg_smoothing_detected": false,
        }),
    );
    run_summary_b.insert("ftp_snapshot".into(), json!(250));
    run_summary_b.insert("notes".into(), json!("Felt smooth on hills"));
    run_summary_b.insert("intervals".into(), json!([]));
    run_summary_b.insert("peaks".into(), json!([]));

    let batch_res = client
        .post(format!("{worker_url}/api/import/batch"))
        .header("X-Importer-Token", &importer_token_b)
        .json(&json!({
            "source": "garmin_archive",
            "activities": [{
                "sport": "running",
                "sub_sport": "street",
                "external_provider": "garmin_archive",
                "external_id": "garmin-run-e2e-1",
                "distance_m": 10000,
                "elevation_gain_m": 85,
                "avg_pace_s_per_km": 285,
                "gap_s_per_km": 279,
                "pa_hr_decoupling": 2.1,
                "threshold_pace_snapshot": 270,
                "laps": [
                    { "lap_index": 0, "duration_s": 1425, "distance_m": 5000, "avg_pace_s_per_km": 285, "avg_hr": 158 },
                    { "lap_index": 1, "duration_s": 1425, "distance_m": 5000, "avg_pace_s_per_km": 285, "avg_hr": 164 },
                ],
                "summary": Value::Object(run_summary_b),
            }],
            "biometrics": biometrics_b,
        }))
        .send()
        .await?;
    if batch_res.status().as_u16() != 200 {
        bail!("Batch import failed: {}", batch_res.status());
    }
    let batch_body: Value = batch_res.json().await?;
    if batch_body["imported"].as_u64() != Some(1)
        || batch_body["biometrics_upserted"].as_u64() != Some(7)
    {
        bail!("Unexpected batch import result: {batch_body}");
    }

    let rebuild_res = client
        .post(format!("{worker_url}/api/import/rebuild-pmc"))
        .header("X-Importer-Token", &importer_token_b)
        .send()
        .await?;
    if rebuild_res.status().as_u16() != 200 {
        bail!("Rebuild PMC failed: {}", rebuild_res.status());
    }

    println!(
        "[e2e] 13. Running User B LLM workflow (memory note, run + strength workouts, unified health brief)..."
    );
    call_mcp_tool(
        &client,
        worker_url,
        &mcp_token_b,
        "save_memory_note",
        json!({
            "category": "injury",
            "sport": "running",
            "content": "Right calf slightly tight on hills; keep warmups easy",
        }),
        false,
    )
    .await?;

    let run_wkt_b = call_mcp_tool(
        &client,
        worker_url,
        &mcp_token_b,
        "create_workout",
        json!({
            "spec": {
                "schema_version": 1,
                "sport": "running",
                "name": "5x1k Threshold Intervals",
                "category": "threshold",
                "steps": [
                    { "type": "warmup", "duration_s": 600, "pace_zone": "easy", "label": "Easy WU" },
                    {
                        "type": "repeat",
                        "count": 5,
                        "steps": [
                            { "type": "interval", "distance_m": 1000, "pace_zone": "threshold", "label": "1k T" },
                            { "type": "recovery", "duration_s": 90, "open_target": true, "label": "Jog" },
                        ],
                    },
                    { "type": "cooldown", "duration_s": 600, "pace_zone": "easy", "label": "Easy CD" },
                ],
            }
        }),
        false,
    )
    .await?;
    let str_wkt_b = call_mcp_tool(
        &client,
        worker_url,
        &mcp_token_b,
        "create_workout",
        json!({
            "spec": {
                "schema_version": 1,
                "sport": "strength",
                "name": "Runner Lower Force",
                "category": "lower_body",
                "blocks": [{
                    "label": "Main",
                    "block_type": "main",
                    "exercises": [{
                        "name": "Trap Bar Deadlift",
                        "movement_pattern": "hinge",
                        "sets": 4,
                        "reps": 5,
                        "target_rpe_or_rir": "2 RIR",
                        "rest_s": 180,
                    }],
                }],
            }
        }),
        false,
    )
    .await?;
    let run_id = run_wkt_b["workout_id"]
        .as_str()
        .context("Missing run workout_id")?;
    let str_id = str_wkt_b["workout_id"]
        .as_str()
        .context("Missing strength workout_id")?;

    call_mcp_tool(
        &client,
        worker_url,
        &mcp_token_b,
        "schedule_workout",
        json!({ "scheduled_date": tomorrow, "workout_id": run_id }),
        false,
    )
    .await?;
    let sched_str_b = call_mcp_tool(
        &client,
        worker_url,
        &mcp_token_b,
        "schedule_workout",
        json!({ "scheduled_date": day_after, "workout_id": str_id }),
        false,
    )
    .await?;
    let has_interference_warn = sched_str_b["warnings"].as_array().is_some_and(|ws| {
        ws.iter().any(|w| {
            w.as_str()
                .unwrap_or("")
                .contains("Heavy lower-body strength")
        })
    });
    if !has_interference_warn {
        bail!("Expected lower-body interference warning, got {sched_str_b}");
    }

    let (brief_b, act_detail_b) = tokio::try_join!(
        call_mcp_tool(
            &client,
            worker_url,
            &mcp_token_b,
            "get_health_and_training_brief",
            json!({ "days": 14 }),
            false,
        ),
        call_mcp_tool(
            &client,
            worker_url,
            &mcp_token_b,
            "get_activity_detail",
            json!({ "activity_uuid": runner_ride_uuid }),
            false,
        ),
    )?;
    if brief_b["readiness"]["biometrics_days_available"].as_u64() != Some(7)
        || brief_b["readiness"]["hrv_7d_avg"].as_f64().unwrap_or(0.0) <= 60.0
        || (brief_b["training_load"]["running_7d_km"]
            .as_f64()
            .unwrap_or(0.0)
            - 10.0)
            .abs()
            > 0.01
        || brief_b["active_memory_notes"]
            .as_array()
            .map_or(0, Vec::len)
            != 1
        || brief_b["upcoming_calendar"].as_array().map_or(0, Vec::len) != 2
        || act_detail_b["laps"].as_array().map_or(0, Vec::len) != 2
    {
        bail!("User B brief/detail checks failed: brief={brief_b}, detail={act_detail_b}");
    }

    println!(
        "[e2e] 14. Downloading Garmin binary .FIT workout files for User B (run & strength)..."
    );
    for w_id in [run_id, str_id] {
        let res = client
            .get(format!("{worker_url}/api/workouts/{w_id}/export.fit"))
            .header("Cookie", &cookie_b)
            .send()
            .await?;
        if res.status().as_u16() != 200 {
            bail!("Workout FIT export failed for {w_id}: {}", res.status());
        }
        let ctype = res
            .headers()
            .get("Content-Type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !ctype.contains("application/vnd.ant.fit") {
            bail!("Unexpected FIT Content-Type: {ctype}");
        }
        let bytes = res.bytes().await?;
        if bytes.len() <= 60 || bytes.get(8..12) != Some(b".FIT") {
            bail!("Invalid exported FIT workout binary for {w_id}");
        }
    }

    println!("[e2e] 15. Asserting strict zero cross-user leakage across REST and MCP...");
    let (b_sees_a_ride, b_sees_a_workout, brief_a) = tokio::try_join!(
        async {
            client
                .get(format!(
                    "{worker_url}/api/rides/{}",
                    bridge_outcome.ride_uuid
                ))
                .header("Cookie", &cookie_b)
                .send()
                .await
                .map_err(anyhow::Error::from)
        },
        async {
            client
                .get(format!(
                    "{worker_url}/api/workouts/{workout_a_id}/export.fit"
                ))
                .header("Cookie", &cookie_b)
                .send()
                .await
                .map_err(anyhow::Error::from)
        },
        call_mcp_tool(
            &client,
            worker_url,
            &mcp_token_a,
            "get_health_and_training_brief",
            json!({ "days": 14 }),
            false,
        ),
    )?;
    if b_sees_a_ride.status().as_u16() != 404 {
        bail!("User B must NOT access User A ride");
    }
    if b_sees_a_workout.status().as_u16() != 404 {
        bail!("User B must NOT export User A workout");
    }
    if brief_a["readiness"]["biometrics_days_available"].as_u64() != Some(0)
        || !brief_a["active_memory_notes"]
            .as_array()
            .is_some_and(Vec::is_empty)
    {
        bail!("User A saw User B biometrics/memory notes");
    }
    if brief_a["recent_activities"]
        .as_array()
        .is_some_and(|arr| arr.iter().any(|a| a["ride_uuid"] == runner_ride_uuid))
    {
        bail!("User A saw User B running activity");
    }
    if brief_b["recent_activities"].as_array().is_some_and(|arr| {
        arr.iter()
            .any(|a| a["ride_uuid"] == bridge_outcome.ride_uuid)
    }) {
        bail!("User B saw User A cycling activity");
    }
    call_mcp_tool(
        &client,
        worker_url,
        &mcp_token_b,
        "get_activity_detail",
        json!({ "activity_uuid": bridge_outcome.ride_uuid }),
        true,
    )
    .await?;

    println!("[e2e] All 15 two-user vertical E2E assertions PASSED!");
    Ok(())
}
</file>

<file path="crates/trainer-bridge/src/fit/encoder.rs">
pub use paincave_core::fit::activity_encoder::encode_cycling_fit;

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::physiology::compute_ride_metrics;
    use crate::protocol::TelemetrySample;

    #[test]
    fn round_trip_fit_file_decodes_cleanly_with_fitparser() -> anyhow::Result<()> {
        let samples: Vec<TelemetrySample> = (0..60)
            .map(|t| TelemetrySample {
                t_s: t,
                watts: Some(220 + ((t % 5) as u16) * 3),
                hr_bpm: Some(145 + (t % 4) as u8),
                cadence_rpm: Some(90),
                speed_kph: Some(32.4),
                target_watts: Some(225),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: None,
                grade_pct: None,
            })
            .collect();

        let metrics = compute_ride_metrics(&samples, 260, Some(172), Some(190), Some(72.0), None);
        let started = Utc::now();
        let fit_bytes = encode_cycling_fit(started, &samples, &metrics);

        let parsed = fitparser::from_bytes(&fit_bytes)?;
        let record_count = parsed
            .iter()
            .filter(|m| m.kind() == fitparser::profile::MesgNum::Record)
            .count();
        let has_session = parsed
            .iter()
            .any(|m| m.kind() == fitparser::profile::MesgNum::Session);
        let has_activity = parsed
            .iter()
            .any(|m| m.kind() == fitparser::profile::MesgNum::Activity);

        assert_eq!(record_count, 60);
        assert!(has_session);
        assert!(has_activity);

        let first_record = parsed
            .iter()
            .find(|m| m.kind() == fitparser::profile::MesgNum::Record)
            .ok_or_else(|| anyhow::anyhow!("missing record"))?;
        let field_names: Vec<&str> = first_record.fields().iter().map(|f| f.name()).collect();
        assert!(!field_names.contains(&"position_lat"));
        assert!(!field_names.contains(&"position_long"));
        Ok(())
    }

    #[test]
    fn encodes_synthetic_route_position_elevation_distance_and_speed() -> anyhow::Result<()> {
        let samples = vec![
            TelemetrySample {
                t_s: 0,
                watts: Some(200),
                hr_bpm: Some(145),
                cadence_rpm: Some(90),
                speed_kph: Some(26.0),
                target_watts: Some(200),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: true,
                lat_deg: Some(0.01),
                lon_deg: Some(0.01),
                elevation_m: Some(100.0),
                distance_m: Some(0.0),
                grade_pct: Some(3.6),
            },
            TelemetrySample {
                t_s: 1,
                watts: Some(200),
                hr_bpm: Some(145),
                cadence_rpm: Some(90),
                speed_kph: Some(26.0),
                target_watts: Some(200),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: true,
                lat_deg: Some(0.011),
                lon_deg: Some(0.01),
                elevation_m: Some(104.0),
                distance_m: Some(125.0),
                grade_pct: Some(3.6),
            },
            TelemetrySample {
                t_s: 2,
                watts: Some(200),
                hr_bpm: Some(145),
                cadence_rpm: Some(90),
                speed_kph: Some(26.0),
                target_watts: Some(200),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: true,
                lat_deg: Some(0.012),
                lon_deg: Some(0.01),
                elevation_m: Some(102.0),
                distance_m: Some(250.0),
                grade_pct: Some(-2.0),
            },
        ];

        let metrics = compute_ride_metrics(&samples, 260, Some(172), Some(190), Some(72.0), None);
        let fit_bytes = encode_cycling_fit(Utc::now(), &samples, &metrics);
        let parsed = fitparser::from_bytes(&fit_bytes)?;

        let file_id = parsed
            .iter()
            .find(|message| message.kind() == fitparser::profile::MesgNum::FileId)
            .ok_or_else(|| anyhow::anyhow!("FIT file_id is present"))?;
        let product = file_id
            .fields()
            .iter()
            .find(|field| field.name() == "product")
            .ok_or_else(|| anyhow::anyhow!("FIT file_id product is present"))?;
        assert_eq!(product.value().to_string(), "65001");

        let record = parsed
            .iter()
            .find(|message| message.kind() == fitparser::profile::MesgNum::Record)
            .ok_or_else(|| anyhow::anyhow!("synthetic route record is present"))?;
        let field_names: Vec<&str> = record.fields().iter().map(|field| field.name()).collect();
        assert!(field_names.contains(&"position_lat"));
        assert!(field_names.contains(&"position_long"));
        assert!(field_names.contains(&"enhanced_altitude"));
        assert!(field_names.contains(&"distance"));
        assert!(field_names.contains(&"enhanced_speed"));

        let session = parsed
            .iter()
            .find(|message| message.kind() == fitparser::profile::MesgNum::Session)
            .ok_or_else(|| anyhow::anyhow!("session message is present"))?;
        let sub_sport = session
            .fields()
            .iter()
            .find(|field| field.name() == "sub_sport")
            .ok_or_else(|| anyhow::anyhow!("session sub_sport is present"))?;
        assert_eq!(sub_sport.value().to_string(), "virtual_activity");
        let ascent = session
            .fields()
            .iter()
            .find(|field| field.name() == "total_ascent")
            .ok_or_else(|| anyhow::anyhow!("session total_ascent is present"))?;
        assert_eq!(ascent.value().to_string(), "4");
        let descent = session
            .fields()
            .iter()
            .find(|field| field.name() == "total_descent")
            .ok_or_else(|| anyhow::anyhow!("session total_descent is present"))?;
        assert_eq!(descent.value().to_string(), "2");
        Ok(())
    }

    #[test]
    fn encodes_one_lap_per_interval_and_integrates_distance_over_real_dt() -> anyhow::Result<()> {
        use crate::protocol::{FlattenedStep, WorkoutStepMode};

        let samples: Vec<TelemetrySample> = (0..120)
            .map(|t| TelemetrySample {
                t_s: t,
                watts: Some(200),
                hr_bpm: Some(140),
                cadence_rpm: Some(90),
                speed_kph: Some(36.0),
                target_watts: Some(200),
                step_index: Some(usize::from(t >= 60)),
                erg_bias_pct: Some(100),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: None,
                grade_pct: None,
            })
            .collect();
        let steps: Vec<FlattenedStep> = (0..2)
            .map(|i| FlattenedStep {
                step_index: i,
                label: format!("Step {i}"),
                start_offset_s: (i as u32) * 60,
                duration_s: 60,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(200),
                watts_end: Some(200),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: None,
                text_cue: None,
                is_work_interval: true,
            })
            .collect();
        let metrics = compute_ride_metrics(
            &samples,
            260,
            Some(172),
            Some(190),
            Some(72.0),
            Some(&steps),
        );
        assert_eq!(metrics.intervals.len(), 2);

        let parsed = fitparser::from_bytes(&encode_cycling_fit(Utc::now(), &samples, &metrics))?;
        let laps = parsed
            .iter()
            .filter(|m| m.kind() == fitparser::profile::MesgNum::Lap)
            .count();
        assert_eq!(laps, 2);

        let session = parsed
            .iter()
            .find(|m| m.kind() == fitparser::profile::MesgNum::Session)
            .ok_or_else(|| anyhow::anyhow!("session message is present"))?;
        let num_laps = session
            .fields()
            .iter()
            .find(|f| f.name() == "num_laps")
            .ok_or_else(|| anyhow::anyhow!("num_laps is present"))?;
        assert_eq!(num_laps.value().to_string(), "2");

        let last_distance = parsed
            .iter()
            .rfind(|m| m.kind() == fitparser::profile::MesgNum::Record)
            .and_then(|m| m.fields().iter().find(|f| f.name() == "distance"))
            .ok_or_else(|| anyhow::anyhow!("record distance is present"))?
            .value()
            .to_string()
            .parse::<f64>()?;
        assert!((last_distance - 1190.0).abs() < 0.5);
        Ok(())
    }
}
</file>

<file path="crates/trainer-bridge/src/uploader/mod.rs">
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use reqwest::multipart::{Form, Part};
use tokio::sync::{Notify, broadcast};

use crate::protocol::{BridgeEvent, UploadStatus};
use crate::storage::sqlite::SqliteStore;

#[derive(Debug, Clone)]
pub struct UploaderConfig {
    pub api_base_url: String,
    pub bridge_token: String,
    pub retry_base_seconds: u64,
}

pub async fn process_pending_uploads_once(
    client: &reqwest::Client,
    store: &SqliteStore,
    config: &UploaderConfig,
    event_tx: Option<&broadcast::Sender<BridgeEvent>>,
) -> anyhow::Result<usize> {
    if config.api_base_url.trim().is_empty() || config.bridge_token.trim().is_empty() {
        return Ok(0);
    }

    let mut uploaded = 0usize;
    let url = format!("{}/api/rides", config.api_base_url.trim_end_matches('/'));

    loop {
        let now_unix = Utc::now().timestamp();
        let Some(row) = store.next_due_upload(now_unix)? else {
            break;
        };

        let fit_part = Part::bytes(row.fit_bytes)
            .file_name(format!("{}.fit", row.ride_uuid))
            .mime_str("application/vnd.ant.fit")?;

        let form = Form::new()
            .text("summary", row.summary_json)
            .part("fit", fit_part);

        let result = client
            .post(&url)
            .header("X-Bridge-Token", &config.bridge_token)
            .multipart(form)
            .send()
            .await;

        match result {
            Ok(resp) if resp.status().is_success() => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                let strava_upload_status = serde_json::from_str::<serde_json::Value>(&body)
                    .ok()
                    .and_then(|v| {
                        v.get("strava_upload_status")
                            .and_then(|s| s.as_str())
                            .map(ToOwned::to_owned)
                    });
                store.mark_uploaded(&row.ride_uuid)?;
                uploaded += 1;
                let pending_uploads = store.pending_upload_count().unwrap_or(0);
                if let Some(tx) = event_tx {
                    let _ = tx.send(BridgeEvent::UploadStatusUpdate {
                        ride_uuid: row.ride_uuid.clone(),
                        upload_status: UploadStatus::Uploaded,
                        error: None,
                        strava_upload_status,
                        pending_uploads,
                    });
                }
                tracing::info!(ride_uuid = %row.ride_uuid, status = %status, "Uploaded ride to Cloudflare");
            }
            Ok(resp) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                let exp = row.attempts.clamp(0, 6) as u32;
                let backoff = (config.retry_base_seconds.saturating_mul(1u64 << exp)).min(300);
                let next_retry = now_unix + (backoff as i64);
                let msg = format!("HTTP {status}: {body}");
                store.mark_upload_retry(&row.ride_uuid, next_retry, &msg)?;
                let pending_uploads = store.pending_upload_count().unwrap_or(1);
                if let Some(tx) = event_tx {
                    let _ = tx.send(BridgeEvent::UploadStatusUpdate {
                        ride_uuid: row.ride_uuid.clone(),
                        upload_status: UploadStatus::Failed,
                        error: Some(msg.clone()),
                        strava_upload_status: None,
                        pending_uploads,
                    });
                }
                tracing::warn!(ride_uuid = %row.ride_uuid, backoff_s = backoff, error = %msg, "Upload failed, scheduled retry");
                break;
            }
            Err(err) => {
                let exp = row.attempts.clamp(0, 6) as u32;
                let backoff = (config.retry_base_seconds.saturating_mul(1u64 << exp)).min(300);
                let next_retry = now_unix + (backoff as i64);
                let msg = err.to_string();
                store.mark_upload_retry(&row.ride_uuid, next_retry, &msg)?;
                let pending_uploads = store.pending_upload_count().unwrap_or(1);
                if let Some(tx) = event_tx {
                    let _ = tx.send(BridgeEvent::UploadStatusUpdate {
                        ride_uuid: row.ride_uuid.clone(),
                        upload_status: UploadStatus::Failed,
                        error: Some(msg.clone()),
                        strava_upload_status: None,
                        pending_uploads,
                    });
                }
                tracing::warn!(ride_uuid = %row.ride_uuid, backoff_s = backoff, error = %msg, "Upload network error, scheduled retry");
                break;
            }
        }
    }

    Ok(uploaded)
}

pub async fn run_uploader_loop(
    store: SqliteStore,
    config: UploaderConfig,
    notify: Arc<Notify>,
    event_tx: broadcast::Sender<BridgeEvent>,
) {
    let (_tx, rx) = tokio::sync::watch::channel(false);
    run_uploader_loop_with_shutdown(store, config, notify, event_tx, rx).await;
}

pub async fn run_uploader_loop_with_shutdown(
    store: SqliteStore,
    config: UploaderConfig,
    notify: Arc<Notify>,
    event_tx: broadcast::Sender<BridgeEvent>,
    mut shutdown_rx: tokio::sync::watch::Receiver<bool>,
) {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
    {
        Ok(c) => c,
        Err(err) => {
            tracing::error!(error = %err, "Failed to initialize HTTP client for uploader");
            return;
        }
    };

    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        if let Err(err) =
            process_pending_uploads_once(&client, &store, &config, Some(&event_tx)).await
        {
            tracing::error!(error = %err, "Uploader pass error");
        }
        tokio::select! {
            _ = notify.notified() => {}
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    break;
                }
            }
        }
    }
}
</file>

<file path="crates/trainer-bridge/src/protocol.rs">
pub use paincave_core::protocol::*;
</file>

<file path="crates/trainer-bridge/src/route.rs">
pub use paincave_core::protocol::{RoutePayload, RoutePoint};

const BIKE_MASS_KG: f64 = 8.0;
const DEFAULT_RIDER_MASS_KG: f64 = 75.0;
const CDA_M2: f64 = 0.32;
const CRR: f64 = 0.004;
const AIR_DENSITY_KG_M3: f64 = 1.225;
const GRAVITY_M_S2: f64 = 9.80665;
const DRIVETRAIN_EFFICIENCY: f64 = 0.97;
const MAX_SPEED_KPH: f64 = 75.0;
const MIN_GRADE_PCT: f64 = -15.0;
const MAX_GRADE_PCT: f64 = 22.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntheticRoutePosition {
    pub synthetic_route: bool,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub elevation_m: f64,
    pub distance_m: f64,
    pub grade_pct: f64,
    pub speed_kph: f64,
}

#[derive(Debug, Clone)]
struct RouteSegment {
    start: RoutePoint,
    end: RoutePoint,
    start_distance_m: f64,
    end_distance_m: f64,
    grade_pct: f64,
}

/// Virtual or GPX-imported cycling route with steady-state cycling physics
/// (gravity, rolling resistance, aerodynamic drag, and coasting inertia).
#[derive(Debug, Clone)]
pub struct SyntheticRoute {
    points: Vec<RoutePoint>,
    segments: Vec<RouteSegment>,
    total_distance_m: f64,
    cumulative_distance_m: f64,
    current_speed_ms: f64,
    loop_route: bool,
}

impl Default for SyntheticRoute {
    fn default() -> Self {
        // Slightly offset from exact (0.0, 0.0) so GPS parsers do not discard coordinates
        // as an uninitialized Null Island fix, while staying in neutral open ocean away
        // from any real cycling segments or personal locations.
        let points = vec![
            RoutePoint {
                lat_deg: 0.01,
                lon_deg: 0.01,
                elevation_m: 100.0,
            },
            RoutePoint {
                lat_deg: 0.0145,
                lon_deg: 0.01,
                elevation_m: 118.0,
            },
            RoutePoint {
                lat_deg: 0.0145,
                lon_deg: 0.0145,
                elevation_m: 128.0,
            },
            RoutePoint {
                lat_deg: 0.01,
                lon_deg: 0.0145,
                elevation_m: 112.0,
            },
            RoutePoint {
                lat_deg: 0.01,
                lon_deg: 0.01,
                elevation_m: 100.0,
            },
        ];

        Self::build_segments(points, true)
    }
}

impl SyntheticRoute {
    /// Constructs a route from user-supplied GPS/elevation points, applying duplicate-point
    /// filtering and 3-point weighted elevation smoothing for clean SIM-mode grades.
    pub fn from_points(
        raw_points: Vec<RoutePoint>,
        loop_route: bool,
    ) -> Result<Self, &'static str> {
        if raw_points.len() < 2 {
            return Err("Route must contain at least 2 points");
        }

        let mut filtered: Vec<RoutePoint> = Vec::with_capacity(raw_points.len());
        for pt in raw_points {
            if !pt.lat_deg.is_finite()
                || !pt.lon_deg.is_finite()
                || !pt.elevation_m.is_finite()
                || !(-90.0..=90.0).contains(&pt.lat_deg)
                || !(-180.0..=180.0).contains(&pt.lon_deg)
                || !(-500.0..=9000.0).contains(&pt.elevation_m)
            {
                return Err("Route contains invalid coordinates or elevation");
            }
            if let Some(&prev) = filtered.last()
                && haversine_m(prev, pt) < 0.5
            {
                continue;
            }
            filtered.push(pt);
        }

        if filtered.len() < 2 {
            return Err("Route must span a non-zero horizontal distance");
        }

        let smoothed = smooth_elevations(&filtered);
        let route = Self::build_segments(smoothed, loop_route);
        if route.total_distance_m <= 0.0 {
            return Err("Route must have positive total distance");
        }
        Ok(route)
    }

    fn build_segments(points: Vec<RoutePoint>, loop_route: bool) -> Self {
        let mut segments = Vec::with_capacity(points.len().saturating_sub(1));
        let mut cumulative = 0.0;
        for pair in points.windows(2) {
            let length = haversine_m(pair[0], pair[1]);
            if length < 0.5 {
                continue;
            }
            let raw_grade = ((pair[1].elevation_m - pair[0].elevation_m) / length) * 100.0;
            let grade_pct = raw_grade.clamp(MIN_GRADE_PCT, MAX_GRADE_PCT);
            segments.push(RouteSegment {
                start: pair[0],
                end: pair[1],
                start_distance_m: cumulative,
                end_distance_m: cumulative + length,
                grade_pct,
            });
            cumulative += length;
        }

        Self {
            points,
            segments,
            total_distance_m: cumulative,
            cumulative_distance_m: 0.0,
            current_speed_ms: 0.0,
            loop_route,
        }
    }

    pub fn reset(&mut self) {
        self.cumulative_distance_m = 0.0;
        self.current_speed_ms = 0.0;
    }

    pub fn restore_distance_m(&mut self, distance_m: f64) {
        if !distance_m.is_finite() {
            self.reset();
            return;
        }
        self.cumulative_distance_m = if self.loop_route {
            distance_m.max(0.0).rem_euclid(self.total_distance_m)
        } else {
            distance_m.clamp(0.0, self.total_distance_m)
        };
        self.current_speed_ms = 0.0;
    }

    pub fn total_distance_m(&self) -> f64 {
        self.total_distance_m
    }

    pub fn distance_m(&self) -> f64 {
        self.cumulative_distance_m
    }

    /// Solves steady-state road cycling speed (kph) from measured power, road grade,
    /// and rider weight using gravity, rolling resistance, and aerodynamic drag.
    /// Returns 0.0 kph when no pedaling power is measured.
    pub fn estimate_speed_kph_with_weight(
        measured_watts: Option<u16>,
        grade_pct: f64,
        rider_weight_kg: f64,
    ) -> f64 {
        let Some(watts) = measured_watts.filter(|&w| w > 0) else {
            return 0.0;
        };
        let total_mass_kg = rider_weight_kg.clamp(35.0, 200.0) + BIKE_MASS_KG;
        let wheel_power_w = f64::from(watts) * DRIVETRAIN_EFFICIENCY;
        let grade = (grade_pct / 100.0).clamp(-0.20, 0.25);
        let theta = grade.atan();
        let linear_force_n = total_mass_kg * GRAVITY_M_S2 * (theta.sin() + CRR * theta.cos());
        let aero_k = 0.5 * AIR_DENSITY_KG_M3 * CDA_M2;

        // P(v) = v * (linear_force_n + aero_k * v^2) is strictly increasing for v >= v_min
        let mut lo = if linear_force_n < 0.0 {
            (-linear_force_n / aero_k).sqrt()
        } else {
            0.0
        };
        let mut hi = (MAX_SPEED_KPH / 3.6).max(lo + 1.0);

        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            let p_mid = mid * (linear_force_n + aero_k * mid * mid);
            if p_mid < wheel_power_w {
                lo = mid;
            } else {
                hi = mid;
            }
        }

        (0.5 * (lo + hi) * 3.6).clamp(1.0, MAX_SPEED_KPH)
    }

    /// Estimates route speed deterministically using default 75 kg rider mass.
    pub fn estimate_speed_kph(measured_watts: Option<u16>, grade_pct: f64) -> f64 {
        Self::estimate_speed_kph_with_weight(measured_watts, grade_pct, DEFAULT_RIDER_MASS_KG)
    }

    pub fn position_at(&self, cumulative_distance_m: f64) -> SyntheticRoutePosition {
        let mapped_distance = if self.total_distance_m > 0.0 {
            if self.loop_route {
                cumulative_distance_m.rem_euclid(self.total_distance_m)
            } else {
                cumulative_distance_m.clamp(0.0, self.total_distance_m)
            }
        } else {
            0.0
        };

        let segment = self
            .segments
            .iter()
            .find(|segment| mapped_distance < segment.end_distance_m)
            .or_else(|| self.segments.last());
        let Some(segment) = segment else {
            return SyntheticRoutePosition {
                synthetic_route: true,
                lat_deg: 0.01,
                lon_deg: 0.01,
                elevation_m: 100.0,
                distance_m: cumulative_distance_m,
                grade_pct: 0.0,
                speed_kph: 0.0,
            };
        };

        let segment_length = (segment.end_distance_m - segment.start_distance_m).max(1.0);
        let fraction =
            ((mapped_distance - segment.start_distance_m) / segment_length).clamp(0.0, 1.0);

        let lat_deg =
            segment.start.lat_deg + (segment.end.lat_deg - segment.start.lat_deg) * fraction;
        let lon_deg =
            segment.start.lon_deg + (segment.end.lon_deg - segment.start.lon_deg) * fraction;
        let elevation_m = segment.start.elevation_m
            + (segment.end.elevation_m - segment.start.elevation_m) * fraction;

        SyntheticRoutePosition {
            synthetic_route: true,
            lat_deg,
            lon_deg,
            elevation_m,
            distance_m: cumulative_distance_m,
            grade_pct: segment.grade_pct,
            speed_kph: self.current_speed_ms * 3.6,
        }
    }

    /// Advances one workout second of route distance with physics, rider weight, and optional grade override.
    pub fn advance_one_second_with_grade_override(
        &mut self,
        measured_watts: Option<u16>,
        rider_weight_kg: f64,
        grade_override_pct: Option<f64>,
    ) -> SyntheticRoutePosition {
        let route_grade = self.position_at(self.cumulative_distance_m).grade_pct;
        let grade_pct = grade_override_pct
            .unwrap_or(route_grade)
            .clamp(MIN_GRADE_PCT, MAX_GRADE_PCT);
        let total_mass_kg = rider_weight_kg.clamp(35.0, 200.0) + BIKE_MASS_KG;
        let max_speed_ms = MAX_SPEED_KPH / 3.6;

        let next_speed_ms = if let Some(watts) = measured_watts.filter(|&w| w > 0) {
            let target_ms =
                Self::estimate_speed_kph_with_weight(Some(watts), grade_pct, rider_weight_kg) / 3.6;
            // Smooth first-order inertia (~3s response) when already rolling; jump cleanly on start
            if self.current_speed_ms < 0.1 {
                target_ms
            } else {
                (self.current_speed_ms + (target_ms - self.current_speed_ms) * 0.45)
                    .clamp(0.0, max_speed_ms)
            }
        } else if self.current_speed_ms <= 0.3 {
            0.0
        } else {
            // Realistic coasting deceleration under gravity + rolling resistance + air drag
            let grade = (grade_pct / 100.0).clamp(-0.20, 0.25);
            let theta = grade.atan();
            let aero_k = 0.5 * AIR_DENSITY_KG_M3 * CDA_M2;
            let resist_force_n = total_mass_kg * GRAVITY_M_S2 * (theta.sin() + CRR * theta.cos())
                + aero_k * self.current_speed_ms * self.current_speed_ms;
            let accel_ms2 = -resist_force_n / total_mass_kg;
            let coasted = (self.current_speed_ms + accel_ms2).clamp(0.0, max_speed_ms);
            if coasted < 0.3 { 0.0 } else { coasted }
        };

        self.current_speed_ms = next_speed_ms;
        if self.loop_route || self.cumulative_distance_m < self.total_distance_m {
            self.cumulative_distance_m += next_speed_ms;
            if !self.loop_route && self.cumulative_distance_m > self.total_distance_m {
                self.cumulative_distance_m = self.total_distance_m;
            }
        }

        let mut position = self.position_at(self.cumulative_distance_m);
        position.grade_pct = grade_pct;
        position.speed_kph = next_speed_ms * 3.6;
        position
    }

    /// Advances exactly one workout second of route distance with physics and rider weight.
    pub fn advance_one_second_with_weight(
        &mut self,
        measured_watts: Option<u16>,
        rider_weight_kg: f64,
    ) -> SyntheticRoutePosition {
        self.advance_one_second_with_grade_override(measured_watts, rider_weight_kg, None)
    }

    /// Advances exactly one workout second using default 75 kg rider mass.
    pub fn advance_one_second(&mut self, measured_watts: Option<u16>) -> SyntheticRoutePosition {
        self.advance_one_second_with_weight(measured_watts, DEFAULT_RIDER_MASS_KG)
    }

    #[allow(dead_code)]
    pub fn points(&self) -> &[RoutePoint] {
        &self.points
    }
}

fn smooth_elevations(points: &[RoutePoint]) -> Vec<RoutePoint> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut out = points.to_vec();
    for i in 1..(points.len() - 1) {
        out[i].elevation_m = 0.25 * points[i - 1].elevation_m
            + 0.5 * points[i].elevation_m
            + 0.25 * points[i + 1].elevation_m;
    }
    out
}

fn haversine_m(start: RoutePoint, end: RoutePoint) -> f64 {
    const EARTH_RADIUS_M: f64 = 6_371_000.0;
    let lat1 = start.lat_deg.to_radians();
    let lat2 = end.lat_deg.to_radians();
    let delta_lat = (end.lat_deg - start.lat_deg).to_radians();
    let delta_lon = (end.lon_deg - start.lon_deg).to_radians();
    let a =
        (delta_lat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (delta_lon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * a.sqrt().min(1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_has_deterministic_cumulative_loop_distance() {
        let route = SyntheticRoute::default();
        assert!(route.total_distance_m() > 1_900.0);
        assert!(route.total_distance_m() < 2_300.0);
    }

    #[test]
    fn route_can_restore_cumulative_distance_for_crash_recovery() {
        let mut route = SyntheticRoute::default();
        route.restore_distance_m(750.0);
        assert_eq!(route.distance_m(), 750.0);
        let position = route.position_at(route.distance_m());
        assert!(position.lat_deg.is_finite());
        assert!(position.lon_deg.is_finite());
    }

    #[test]
    fn route_interpolates_position_elevation_and_grade() {
        let route = SyntheticRoute::default();
        let start = route.position_at(0.0);
        assert_eq!(start.lat_deg, 0.01);
        assert_eq!(start.lon_deg, 0.01);
        assert_eq!(start.elevation_m, 100.0);

        let first_segment_end = route.segments[0].end_distance_m;
        let end = route.position_at(first_segment_end);
        assert!((end.lat_deg - 0.0145).abs() < 1e-12);
        assert_eq!(end.lon_deg, 0.01);
        assert!((end.elevation_m - 118.0).abs() < 1e-9);

        let mid = route.position_at(first_segment_end / 2.0);
        assert!((mid.elevation_m - 109.0).abs() < 1e-9);
        assert!(mid.grade_pct > 3.0);
    }

    #[test]
    fn cycling_physics_produces_realistic_flat_climb_descent_and_coasting_speeds() {
        assert_eq!(SyntheticRoute::estimate_speed_kph(None, 0.0), 0.0);
        assert_eq!(SyntheticRoute::estimate_speed_kph(Some(0), 5.0), 0.0);

        // 200W at 75kg on flat road should be ~33-35 kph
        let flat = SyntheticRoute::estimate_speed_kph_with_weight(Some(200), 0.0, 75.0);
        assert!((32.0..=36.0).contains(&flat), "flat speed was {flat}");

        // 200W at 75kg on an 8% climb should be ~9-12 kph
        let climb = SyntheticRoute::estimate_speed_kph_with_weight(Some(200), 8.0, 75.0);
        assert!((8.5..=12.0).contains(&climb), "climb speed was {climb}");

        // Lighter rider climbs faster at identical power
        let light_climb = SyntheticRoute::estimate_speed_kph_with_weight(Some(200), 8.0, 60.0);
        assert!(light_climb > climb);

        // Descent is faster than flat
        let descent = SyntheticRoute::estimate_speed_kph_with_weight(Some(200), -5.0, 75.0);
        assert!(descent > flat + 12.0);

        // From rest, 0W stays stopped
        let mut route = SyntheticRoute::default();
        let stopped = route.advance_one_second(Some(0));
        assert_eq!(stopped.distance_m, 0.0);
        assert_eq!(stopped.speed_kph, 0.0);

        // Pedal up to speed, then coast -> speed decelerates smoothly on uphill/flat
        let rolling = route.advance_one_second(Some(250));
        assert!(rolling.speed_kph > 12.0);
        let coast1 = route.advance_one_second(Some(0));
        assert!(coast1.speed_kph < rolling.speed_kph);
        for _ in 0..40 {
            route.advance_one_second(Some(0));
        }
        assert_eq!(route.advance_one_second(Some(0)).speed_kph, 0.0);
    }

    #[test]
    fn custom_points_smooth_noisy_elevation_and_support_non_looping_finish() -> anyhow::Result<()> {
        let raw = vec![
            RoutePoint {
                lat_deg: 45.0,
                lon_deg: 6.0,
                elevation_m: 1000.0,
            },
            RoutePoint {
                lat_deg: 45.001,
                lon_deg: 6.0,
                elevation_m: 1020.0, // noisy spike
            },
            RoutePoint {
                lat_deg: 45.002,
                lon_deg: 6.0,
                elevation_m: 1012.0,
            },
        ];
        let route =
            SyntheticRoute::from_points(raw, false).map_err(|err| anyhow::anyhow!("{err}"))?;
        // Smoothed middle point: 0.25*1000 + 0.5*1020 + 0.25*1012 = 1013.0
        assert!((route.points()[1].elevation_m - 1013.0).abs() < 1e-6);

        let beyond_end = route.position_at(route.total_distance_m() + 500.0);
        assert!((beyond_end.lat_deg - 45.002).abs() < 1e-9);
        Ok(())
    }
}
</file>

<file path="crates/paincave-cli/src/import_archive.rs">
//! Local Bulk Archive Importer for Strava Account Exports & Garmin Account Exports.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, SecondsFormat, Utc};
use flate2::read::GzDecoder;
use paincave_core::crypto::generate_uuid_v4;
use paincave_core::import::archive::{
    ArchiveActivityParams, ArchiveBiometricsRow, ArchiveExternalProvider, ArchiveSport,
    NormalizedArchiveBatchItem, build_archive_activity_item, parse_garmin_wellness_export_json,
    parse_strava_activities_csv_checked,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct ImportOpts {
    pub dir: PathBuf,
    pub url: String,
    pub token: String,
    pub batch_size: usize,
    pub ftp_watts: u16,
    pub threshold_pace: Option<f64>,
    pub skip_fit_upload: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchUploadItem {
    #[serde(flatten)]
    item: NormalizedArchiveBatchItem,
    #[serde(skip_serializing_if = "Option::is_none")]
    fit_base64: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BatchResp {
    imported: usize,
    skipped: usize,
    #[serde(default)]
    failed: Vec<BatchFailed>,
}

#[derive(Debug, Deserialize)]
struct BatchFailed {
    index: usize,
    external_id: String,
    error: String,
}

#[derive(Debug, Deserialize)]
struct RebuildPmcResp {
    days_computed: usize,
    earliest_day: Option<String>,
}

const MAX_ARCHIVE_FILE_BYTES: usize = 16 * 1024 * 1024;

fn resolve_safe_archive_path(base_dir: &Path, rel: &str) -> Option<PathBuf> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return None;
    }
    let rel_path = Path::new(trimmed);
    for comp in rel_path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let joined = base_dir.join(rel_path);
    let canon_base = fs::canonicalize(base_dir).ok()?;
    let canon_target = fs::canonicalize(&joined).ok()?;
    if !canon_target.starts_with(&canon_base) {
        return None;
    }
    Some(canon_target)
}

fn read_maybe_gzipped(path: &Path) -> Result<Vec<u8>> {
    let raw = fs::read(path).with_context(|| format!("Reading {}", path.display()))?;
    let lower = path.to_string_lossy().to_ascii_lowercase();
    if lower.ends_with(".gz") || (raw.len() >= 2 && raw[0] == 0x1f && raw[1] == 0x8b) {
        let mut decoder = GzDecoder::new(&raw[..]).take((MAX_ARCHIVE_FILE_BYTES as u64) + 1);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out)?;
        if out.len() > MAX_ARCHIVE_FILE_BYTES {
            bail!(
                "Decompressed archive file {} exceeds {} MiB limit",
                path.display(),
                MAX_ARCHIVE_FILE_BYTES / (1024 * 1024)
            );
        }
        return Ok(out);
    }
    if raw.len() > MAX_ARCHIVE_FILE_BYTES {
        bail!(
            "Archive file {} exceeds {} MiB limit",
            path.display(),
            MAX_ARCHIVE_FILE_BYTES / (1024 * 1024)
        );
    }
    Ok(raw)
}

pub fn prepare_archive_items(
    opts: &ImportOpts,
) -> Result<(Vec<BatchUploadItem>, Vec<ArchiveBiometricsRow>, bool)> {
    let strava_csv_path = opts.dir.join("activities.csv");
    let mut items = Vec::new();
    let mut biometrics = Vec::new();
    let is_strava = strava_csv_path.is_file();

    if is_strava {
        println!("Detected Strava archive at {}", opts.dir.display());
        let csv_text = fs::read_to_string(&strava_csv_path)?;
        let parsed = parse_strava_activities_csv_checked(&csv_text);
        for error in &parsed.errors {
            println!(
                "Skipping Strava CSV row {} (external_id={}): unparseable date {:?}",
                error.row_number, error.external_id, error.raw_date
            );
        }
        let csv_rows = parsed.rows;
        println!(
            "Found {} activities in activities.csv ({} skipped for invalid dates)",
            csv_rows.len(),
            parsed.errors.len()
        );

        for row in csv_rows {
            let mut fit_bytes: Option<Vec<u8>> = None;
            let mut gpx_xml: Option<String> = None;

            if let Some(ref rel) = row.filename
                && let Some(candidate) = resolve_safe_archive_path(&opts.dir, rel)
                && candidate.is_file()
                && let Ok(bytes) = read_maybe_gzipped(&candidate)
            {
                let lower = candidate.to_string_lossy().to_ascii_lowercase();
                if lower.contains(".fit") {
                    fit_bytes = Some(bytes);
                } else if lower.contains(".gpx") {
                    gpx_xml = Some(String::from_utf8_lossy(&bytes).into_owned());
                }
            }

            if let Ok(item) = build_archive_activity_item(ArchiveActivityParams {
                ride_uuid: generate_uuid_v4(),
                external_provider: ArchiveExternalProvider::StravaArchive,
                external_id: row.external_id,
                name: row.name,
                started_at: row.started_at,
                sport: row.sport,
                sub_sport: row.sub_sport,
                duration_s: Some(row.duration_s),
                elapsed_s: Some(row.elapsed_s),
                distance_m: row.distance_m,
                elevation_gain_m: row.elevation_gain_m,
                avg_hr: row.avg_hr,
                max_hr: row.max_hr,
                avg_power: row.avg_power,
                notes: Some(row.description),
                ftp_watts: Some(opts.ftp_watts),
                threshold_pace_s_per_km: opts.threshold_pace,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: None,
                fit_bytes: fit_bytes.as_deref(),
                gpx_xml: gpx_xml.as_deref(),
            }) {
                let fit_b64 = fit_bytes
                    .filter(|b| !opts.skip_fit_upload && b.len() <= 2_500_000)
                    .map(|b| STANDARD.encode(&b));
                items.push(BatchUploadItem {
                    item,
                    fit_base64: fit_b64,
                });
            }
        }
    } else {
        println!(
            "Scanning directory {} for Garmin .fit and wellness .json files...",
            opts.dir.display()
        );
        for entry in WalkDir::new(&opts.dir).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let path = entry.path();
            let lower = path.to_string_lossy().to_ascii_lowercase();
            if lower.ends_with(".fit") || lower.ends_with(".fit.gz") {
                let Ok(fit_bytes) = read_maybe_gzipped(path) else {
                    continue;
                };
                let rel_id = path
                    .strip_prefix(&opts.dir)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("activity")
                    .to_owned();
                let name = fname
                    .strip_suffix(".fit.gz")
                    .or_else(|| fname.strip_suffix(".fit"))
                    .or_else(|| fname.strip_suffix(".FIT"))
                    .unwrap_or(&fname)
                    .to_owned();
                let mtime_iso = fs::metadata(path)
                    .and_then(|m| m.modified())
                    .map(|st| {
                        let dt: DateTime<Utc> = st.into();
                        dt.to_rfc3339_opts(SecondsFormat::Secs, true)
                    })
                    .unwrap_or_else(|_| Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));

                if let Ok(item) = build_archive_activity_item(ArchiveActivityParams {
                    ride_uuid: generate_uuid_v4(),
                    external_provider: ArchiveExternalProvider::GarminArchive,
                    external_id: rel_id,
                    name,
                    started_at: mtime_iso,
                    sport: ArchiveSport::Other,
                    sub_sport: None,
                    duration_s: None,
                    elapsed_s: None,
                    distance_m: None,
                    elevation_gain_m: None,
                    avg_hr: None,
                    max_hr: None,
                    avg_power: None,
                    notes: None,
                    ftp_watts: Some(opts.ftp_watts),
                    threshold_pace_s_per_km: opts.threshold_pace,
                    lthr_bpm: None,
                    hrmax_bpm: None,
                    weight_kg: None,
                    fit_bytes: Some(&fit_bytes),
                    gpx_xml: None,
                }) {
                    let fit_b64 = if fit_bytes.len() <= 2_500_000 && !opts.skip_fit_upload {
                        Some(STANDARD.encode(&fit_bytes))
                    } else {
                        None
                    };
                    items.push(BatchUploadItem {
                        item,
                        fit_base64: fit_b64,
                    });
                }
            } else if lower.ends_with(".json")
                && (lower.contains("wellness")
                    || lower.contains("sleep")
                    || lower.contains("hrv")
                    || lower.contains("udsfile"))
                && let Ok(text) = fs::read_to_string(path)
                && let Ok(parsed) = serde_json::from_str::<Value>(&text)
            {
                biometrics.extend(parse_garmin_wellness_export_json(&parsed));
            }
        }
    }

    Ok((items, biometrics, is_strava))
}

async fn post_json<R: for<'de> Deserialize<'de>>(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    body: &Value,
) -> Result<R> {
    let resp = client
        .post(url)
        .header("X-Importer-Token", token)
        .json(body)
        .send()
        .await?;
    let status = resp.status();
    let txt = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        let snippet: String = txt.chars().take(300).collect();
        bail!("HTTP {} from {url}: {}", status.as_u16(), snippet);
    }
    Ok(serde_json::from_str(&txt)?)
}

pub async fn run(mut opts: ImportOpts) -> Result<()> {
    opts.url = opts.url.trim_end_matches('/').to_owned();
    opts.batch_size = opts.batch_size.clamp(1, 50);
    if !opts.dry_run && (opts.url.is_empty() || opts.token.is_empty()) {
        bail!("Non-dry-run mode requires --url <worker-url> and --token <importer-token>");
    }

    let (items, biometrics, is_strava) = prepare_archive_items(&opts)?;
    println!(
        "Prepared {} activities and {} daily biometric rows.",
        items.len(),
        biometrics.len()
    );
    if opts.dry_run {
        println!("Dry-run complete (no network requests sent).");
        return Ok(());
    }

    let source = if is_strava {
        "strava_archive"
    } else {
        "garmin_archive"
    };
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()?;
    let mut total_imported = 0_usize;
    let mut total_skipped = 0_usize;
    let total_batches = items.len().div_ceil(opts.batch_size);

    let mut bio_chunks = biometrics.chunks(100);
    for (batch_idx, slice) in items.chunks(opts.batch_size).enumerate() {
        let bio_slice: &[ArchiveBiometricsRow] = bio_chunks.next().unwrap_or(&[]);
        let body = json!({
            "activities": slice,
            "biometrics": bio_slice,
            "source": source,
        });
        let res: BatchResp = post_json(
            &client,
            &format!("{}/api/import/batch", opts.url),
            &opts.token,
            &body,
        )
        .await?;
        total_imported += res.imported;
        total_skipped += res.skipped;
        for failure in &res.failed {
            println!(
                "Batch {}/{} failed activity index {} (external_id={}): {}",
                batch_idx + 1,
                total_batches,
                failure.index,
                failure.external_id,
                failure.error
            );
        }
        println!(
            "Batch {}/{total_batches}: +{} imported, {} skipped",
            batch_idx + 1,
            res.imported,
            res.skipped
        );
    }

    for bio_chunk in bio_chunks {
        let body = json!({
            "activities": [],
            "biometrics": bio_chunk,
            "source": source,
        });
        let _: Value = post_json(
            &client,
            &format!("{}/api/import/batch", opts.url),
            &opts.token,
            &body,
        )
        .await?;
    }

    let pmc: RebuildPmcResp = post_json(
        &client,
        &format!("{}/api/import/rebuild-pmc", opts.url),
        &opts.token,
        &json!({}),
    )
    .await?;
    println!(
        "Done! Imported {total_imported}, skipped {total_skipped} duplicates. Rebuilt PMC ({} days from {}).",
        pmc.days_computed,
        pmc.earliest_day.as_deref().unwrap_or("n/a")
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn dry_run_prepares_strava_csv_and_garmin_wellness() {
        let dir = tempdir().unwrap_or_else(|_| unreachable!());
        fs::write(
            dir.path().join("activities.csv"),
            "Activity ID,Activity Date,Activity Name,Activity Type,Elapsed Time,Moving Time,Distance,Elevation Gain,Average Heart Rate,Max Heart Rate,Average Watts,Filename,Activity Description\n\
             12345,\"Apr 12, 2026, 8:00:00 AM\",Morning Spin,Ride,3600,3500,40.0,320,148,176,220,,Steady ride\n",
        )
        .unwrap_or_else(|_| unreachable!());

        let opts = ImportOpts {
            dir: dir.path().to_path_buf(),
            url: String::new(),
            token: String::new(),
            batch_size: 20,
            ftp_watts: 250,
            threshold_pace: None,
            skip_fit_upload: true,
            dry_run: true,
        };
        let (items, _bios, is_strava) =
            prepare_archive_items(&opts).unwrap_or_else(|_| unreachable!());
        assert!(is_strava);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].item.sport, ArchiveSport::Cycling);
    }

    #[test]
    fn rejects_path_traversal_and_oversized_gzip() {
        let dir = tempdir().unwrap_or_else(|_| unreachable!());
        let parent_secret = dir.path().join("outside.txt");
        fs::write(&parent_secret, b"secret").unwrap_or_else(|_| unreachable!());
        let sub = dir.path().join("archive");
        fs::create_dir_all(&sub).unwrap_or_else(|_| unreachable!());

        assert!(resolve_safe_archive_path(&sub, "../outside.txt").is_none());
        assert!(resolve_safe_archive_path(&sub, "/etc/passwd").is_none());

        fs::write(sub.join("ok.fit"), b"valid").unwrap_or_else(|_| unreachable!());
        assert!(resolve_safe_archive_path(&sub, "ok.fit").is_some());

        // Over-limit gzip stream (>16 MiB) must bail instead of exhausting memory
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use std::io::Write;
        let gz_path = sub.join("bomb.fit.gz");
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        let chunk = vec![0u8; 64 * 1024];
        for _ in 0..260 {
            enc.write_all(&chunk).unwrap_or_else(|_| unreachable!());
        }
        let compressed = enc.finish().unwrap_or_else(|_| unreachable!());
        fs::write(&gz_path, compressed).unwrap_or_else(|_| unreachable!());
        assert!(read_maybe_gzipped(&gz_path).is_err());
    }
}
</file>

<file path="crates/trainer-bridge/src/storage/sqlite.rs">
use std::path::Path;
use std::sync::{Arc, Mutex};

use anyhow::Context;
use rusqlite::{Connection, OptionalExtension, params};

use crate::protocol::TelemetrySample;

#[derive(Debug, Clone)]
pub struct PendingUploadRow {
    pub ride_uuid: String,
    pub summary_json: String,
    pub fit_bytes: Vec<u8>,
    pub attempts: i64,
    pub next_retry_at: i64,
}

#[derive(Debug, Clone)]
pub struct RecoveredActiveRide {
    pub ride_uuid: String,
    pub name: String,
    pub started_at: String,
    pub sample_count: i64,
}

#[derive(Clone)]
pub struct SqliteStore {
    conn: Arc<Mutex<Connection>>,
}

impl SqliteStore {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS active_rides (
               ride_uuid TEXT PRIMARY KEY,
               name TEXT NOT NULL,
               started_at TEXT NOT NULL,
               meta_json TEXT NOT NULL,
               finished INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS ride_samples (
               ride_uuid TEXT NOT NULL,
               t_s INTEGER NOT NULL,
               sample_json TEXT NOT NULL,
               PRIMARY KEY (ride_uuid, t_s)
             );
             CREATE TABLE IF NOT EXISTS pending_uploads (
               ride_uuid TEXT PRIMARY KEY,
               summary_json TEXT NOT NULL,
               fit_bytes BLOB NOT NULL,
               attempts INTEGER NOT NULL DEFAULT 0,
               next_retry_at INTEGER NOT NULL DEFAULT 0,
               last_error TEXT,
               created_at INTEGER NOT NULL
             );",
        )?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> anyhow::Result<Self> {
        Self::open(Path::new(":memory:"))
    }

    fn lock_conn(&self) -> anyhow::Result<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|e| anyhow::anyhow!("SQLite mutex poisoned: {e}"))
    }

    #[cfg(test)]
    pub(crate) fn drop_pending_uploads_for_test(&self) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch("DROP TABLE IF EXISTS pending_uploads;")?;
        Ok(())
    }

    pub fn begin_ride(
        &self,
        ride_uuid: &str,
        name: &str,
        started_at: &str,
        meta_json: &str,
    ) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO active_rides (ride_uuid, name, started_at, meta_json, finished)
             VALUES (?, ?, ?, ?, 0)",
            params![ride_uuid, name, started_at, meta_json],
        )?;
        Ok(())
    }

    pub fn update_ride_metadata(&self, ride_uuid: &str, meta_json: &str) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        let updated = conn.execute(
            "UPDATE active_rides SET meta_json = ? WHERE ride_uuid = ? AND finished = 0",
            params![meta_json, ride_uuid],
        )?;
        if updated == 0 {
            anyhow::bail!("unfinished ride {ride_uuid} no longer exists");
        }
        Ok(())
    }

    pub fn load_ride_metadata(&self, ride_uuid: &str) -> anyhow::Result<Option<String>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT meta_json FROM active_rides WHERE ride_uuid = ? AND finished = 0",
            params![ride_uuid],
            |row| row.get(0),
        )
        .optional()
        .context("loading active ride metadata")
    }

    pub fn load_ride_samples(&self, ride_uuid: &str) -> anyhow::Result<Vec<TelemetrySample>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT sample_json FROM ride_samples WHERE ride_uuid = ? ORDER BY t_s ASC")?;
        let rows = stmt
            .query_map(params![ride_uuid], |row| {
                let json: String = row.get(0)?;
                Ok(json)
            })?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter()
            .map(|json| serde_json::from_str(&json).context("deserializing recovered ride sample"))
            .collect()
    }

    pub fn append_sample(&self, ride_uuid: &str, sample: &TelemetrySample) -> anyhow::Result<()> {
        let json = serde_json::to_string(sample)?;
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO ride_samples (ride_uuid, t_s, sample_json) VALUES (?, ?, ?)",
            params![ride_uuid, sample.t_s, json],
        )?;
        Ok(())
    }

    pub fn finish_and_queue_upload(
        &self,
        ride_uuid: &str,
        summary_json: &str,
        fit_bytes: &[u8],
        now_unix: i64,
    ) -> anyhow::Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "UPDATE active_rides SET finished = 1 WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO pending_uploads
               (ride_uuid, summary_json, fit_bytes, attempts, next_retry_at, last_error, created_at)
             VALUES (?, ?, ?, 0, ?, NULL, ?)",
            params![ride_uuid, summary_json, fit_bytes, now_unix, now_unix],
        )?;
        tx.execute(
            "DELETE FROM ride_samples WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn discard_ride(&self, ride_uuid: &str) -> anyhow::Result<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM ride_samples WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        tx.execute(
            "DELETE FROM active_rides WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn detect_unfinished_rides(&self) -> anyhow::Result<Vec<RecoveredActiveRide>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT ar.ride_uuid, ar.name, ar.started_at, COUNT(rs.t_s) AS cnt
             FROM active_rides ar
             LEFT JOIN ride_samples rs ON rs.ride_uuid = ar.ride_uuid
             WHERE ar.finished = 0
             GROUP BY ar.ride_uuid",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(RecoveredActiveRide {
                    ride_uuid: r.get(0)?,
                    name: r.get(1)?,
                    started_at: r.get(2)?,
                    sample_count: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn pending_upload_count(&self) -> anyhow::Result<usize> {
        let conn = self.lock_conn()?;
        let cnt: i64 = conn
            .query_row("SELECT COUNT(*) FROM pending_uploads", [], |r| r.get(0))
            .context("counting pending uploads")?;
        Ok(cnt.max(0) as usize)
    }

    pub fn next_due_upload(&self, now_unix: i64) -> anyhow::Result<Option<PendingUploadRow>> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT ride_uuid, summary_json, fit_bytes, attempts, next_retry_at
                 FROM pending_uploads
                 WHERE next_retry_at <= ?
                 ORDER BY created_at ASC
                 LIMIT 1",
                params![now_unix],
                |r| {
                    Ok(PendingUploadRow {
                        ride_uuid: r.get(0)?,
                        summary_json: r.get(1)?,
                        fit_bytes: r.get(2)?,
                        attempts: r.get(3)?,
                        next_retry_at: r.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn mark_uploaded(&self, ride_uuid: &str) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM pending_uploads WHERE ride_uuid = ?",
            params![ride_uuid],
        )?;
        Ok(())
    }

    pub fn mark_upload_retry(
        &self,
        ride_uuid: &str,
        next_retry_at: i64,
        error: &str,
    ) -> anyhow::Result<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE pending_uploads
             SET attempts = attempts + 1, next_retry_at = ?, last_error = ?
             WHERE ride_uuid = ?",
            params![next_retry_at, error, ride_uuid],
        )?;
        Ok(())
    }

    pub fn reset_retry_timers(&self) -> anyhow::Result<usize> {
        let conn = self.lock_conn()?;
        let changed = conn.execute("UPDATE pending_uploads SET next_retry_at = 0", [])?;
        Ok(changed)
    }

    pub fn latest_upload_error(&self) -> anyhow::Result<Option<String>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT last_error FROM pending_uploads
             WHERE last_error IS NOT NULL AND trim(last_error) != ''
             ORDER BY created_at DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .context("loading latest upload error")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_crash_recovery_and_upload_queue_state() -> anyhow::Result<()> {
        let store = SqliteStore::open_in_memory()?;
        store.begin_ride("uuid-1", "Test Ride", "2026-11-26T10:00:00Z", "{}")?;
        store.append_sample(
            "uuid-1",
            &TelemetrySample {
                t_s: 0,
                watts: Some(200),
                hr_bpm: Some(135),
                cadence_rpm: Some(90),
                speed_kph: Some(30.0),
                target_watts: Some(200),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: None,
                grade_pct: None,
            },
        )?;

        let unfinished = store.detect_unfinished_rides()?;
        assert_eq!(unfinished.len(), 1);
        assert_eq!(unfinished[0].sample_count, 1);

        store.update_ride_metadata("uuid-1", "{\"elapsed_s\":1}")?;
        assert_eq!(
            store.load_ride_metadata("uuid-1")?.as_deref(),
            Some("{\"elapsed_s\":1}")
        );
        let recovered_samples = store.load_ride_samples("uuid-1")?;
        assert_eq!(recovered_samples.len(), 1);
        assert_eq!(recovered_samples[0].t_s, 0);

        store.finish_and_queue_upload("uuid-1", "{\"ride_uuid\":\"uuid-1\"}", &[1, 2, 3], 1000)?;
        assert_eq!(store.detect_unfinished_rides()?.len(), 0);
        assert_eq!(store.pending_upload_count()?, 1);

        let due = store.next_due_upload(1000)?;
        assert!(due.is_some());
        store.mark_upload_retry("uuid-1", 1010, "503")?;
        assert!(store.next_due_upload(1005)?.is_none());
        assert!(store.next_due_upload(1010)?.is_some());

        store.mark_uploaded("uuid-1")?;
        assert_eq!(store.pending_upload_count()?, 0);
        Ok(())
    }
}
</file>

<file path="crates/trainer-bridge/src/transport/mod.rs">
pub mod ble;
pub mod ble_parse;
pub mod mock;

use async_trait::async_trait;

use crate::protocol::{HrvMeasurementStatus, LiveStreamKind, SensorStatus};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RawSensorSample {
    pub watts: Option<u16>,
    pub hr_bpm: Option<u8>,
    pub cadence_rpm: Option<u8>,
    pub speed_kph: Option<f64>,
}

#[async_trait]
pub trait TrainerTransport: Send + Sync {
    fn transport_name(&self) -> &'static str;

    async fn read_sample(&self) -> (RawSensorSample, SensorStatus);

    async fn set_erg_watts(&self, watts: u16) -> anyhow::Result<()>;

    async fn set_slope_grade(&self, grade_pct: f64) -> anyhow::Result<()>;

    async fn set_resistance_pct(&self, pct: f64) -> anyhow::Result<()>;

    async fn scan_sensors(&self) -> anyhow::Result<()>;

    async fn start_hrv_measurement(&self, _duration_s: u32) -> anyhow::Result<()> {
        Ok(())
    }

    async fn cancel_hrv_measurement(&self) -> anyhow::Result<()> {
        Ok(())
    }

    async fn read_hrv_status(&self) -> HrvMeasurementStatus {
        HrvMeasurementStatus::default()
    }

    async fn start_live_streams(&self, _streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        Ok(())
    }

    async fn stop_live_streams(&self, _streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        Ok(())
    }

    async fn inject_fault_cadence_zero(&self, _seconds: u32) -> anyhow::Result<()> {
        Ok(())
    }

    async fn advance_simulated_second(&self) {}
}
</file>

<file path="scripts/sim-e2e.sh">
#!/usr/bin/env bash
set -euo pipefail

# Vertical E2E Simulation Loop (Pure Rust Worker + Leptos Web + Trainer Bridge + CLI)
# Exercises Cloudflare Worker (local D1 + R2) <-> Rust trainer-bridge (60x mock) <-> MCP & WebSocket
# across two isolated users (User A: indoor cycling bridge, User B: Garmin runner + strength + .FIT export).

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

# Use isolated high ports by default so E2E never collides with a live local trainer-bridge (8765) or dev worker (8787).
E2E_WORKER_PORT="${E2E_WORKER_PORT:-18787}"
E2E_BRIDGE_PORT="${E2E_BRIDGE_PORT:-18765}"
E2E_WORKER_URL="http://127.0.0.1:${E2E_WORKER_PORT}"
E2E_BRIDGE_URL="http://127.0.0.1:${E2E_BRIDGE_PORT}"

WORKER_PID=""
BRIDGE_PID=""
TMP_DIR="$(mktemp -d)"
export XDG_CONFIG_HOME="$TMP_DIR/xdg-config"
export WRANGLER_LOG_PATH="$TMP_DIR/wrangler.log"

cleanup() {
  local exit_code=$?
  if [[ "$exit_code" -ne 0 ]]; then
    echo "=== E2E FAILED (exit $exit_code) ===" >&2
    if [[ -f "$TMP_DIR/worker.log" ]]; then
      echo "--- worker.log tail ---" >&2
      tail -n 60 "$TMP_DIR/worker.log" >&2 || true
    fi
    if [[ -f "$TMP_DIR/bridge.log" ]]; then
      echo "--- bridge.log tail ---" >&2
      tail -n 60 "$TMP_DIR/bridge.log" >&2 || true
    fi
  fi
  [[ -n "$BRIDGE_PID" ]] && kill "$BRIDGE_PID" 2>/dev/null || true
  if [[ -n "$WORKER_PID" ]]; then
    pkill -TERM -P "$WORKER_PID" 2>/dev/null || true
    kill "$WORKER_PID" 2>/dev/null || true
  fi
  wait "$BRIDGE_PID" 2>/dev/null || true
  wait "$WORKER_PID" 2>/dev/null || true
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT

wait_for_http() {
  local url="$1"
  local label="$2"
  local max_tries="$3"
  for ((i = 1; i <= max_tries; i++)); do
    if curl -fsS "$url" >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.5
  done
  echo "Timed out waiting for $label at $url" >&2
  return 1
}

# Prepend cached trunk / worker-build binaries if present
for cache_dir in "$HOME"/.cache/trunk/* "$HOME"/.cache/worker-build/*; do
  if [[ -d "${cache_dir}/bin" ]]; then
    export PATH="${cache_dir}/bin:${PATH}"
  elif [[ -d "$cache_dir" ]]; then
    export PATH="${cache_dir}:${PATH}"
  fi
done

echo "==> [sim-e2e] Building paincave-web assets, trainer-bridge, and paincave-cli"
TRUNK_FLAGS=(build --release)
if [[ -d "$HOME/.cache/trunk" ]]; then
  TRUNK_FLAGS+=(--offline)
fi
(cd crates/paincave-web && trunk "${TRUNK_FLAGS[@]}" >/dev/null)
cargo build -p paincave-bridge -p paincave-cli

E2E_SESSION_SECRET="$(openssl rand -hex 24)"
E2E_BETTER_AUTH_SECRET="$(openssl rand -hex 24)"
E2E_BRIDGE_TOKEN="$(openssl rand -hex 24)"
E2E_MCP_TOKEN="$(openssl rand -hex 24)"

echo "==> [sim-e2e] Applying local D1 migrations & starting Cloudflare Worker on :${E2E_WORKER_PORT}"
(
  cd crates/paincave-worker
  CI=1 wrangler d1 migrations apply paincave-db --local --persist-to "$TMP_DIR/wrangler-state" </dev/null >/dev/null
)

(
  cd crates/paincave-worker
  exec env CI=1 wrangler dev --local --ip 127.0.0.1 --port "$E2E_WORKER_PORT" \
    --persist-to "$TMP_DIR/wrangler-state" \
    --var "SESSION_SIGNING_SECRET:$E2E_SESSION_SECRET" \
    --var "BETTER_AUTH_SECRET:$E2E_BETTER_AUTH_SECRET" \
    --var "GOOGLE_CLIENT_ID:e2e-google-client-id" \
    --var "GOOGLE_CLIENT_SECRET:e2e-google-client-secret" \
    --var "ALLOWED_USER_EMAILS:cyclist-e2e@example.com,runner-e2e@example.com" \
    --var "BRIDGE_DEVICE_TOKEN:$E2E_BRIDGE_TOKEN" \
    --var "MCP_BEARER_TOKEN:$E2E_MCP_TOKEN" \
    </dev/null
) >"$TMP_DIR/worker.log" 2>&1 &
WORKER_PID=$!

wait_for_http "${E2E_WORKER_URL}/api/health" "Cloudflare Worker" 60

# Browser navigations must reach the OAuth handlers through the assets router.
# A signed-out connect returns 401 and a callback without an OAuth code returns 400.
for route in connect callback; do
  expected=401
  if [[ "$route" == callback ]]; then expected=400; fi
  response=$(curl -sS -o /dev/null -w '%{http_code}' -H 'Sec-Fetch-Mode: navigate' \
    -H 'Accept: text/html' "${E2E_WORKER_URL}/api/strava/$route")
  if [[ "$response" != "$expected" ]]; then
    echo "Strava $route navigation returned $response, expected $expected" >&2
    exit 1
  fi
done

echo "==> [sim-e2e] Starting trainer-bridge in accelerated mock mode (60x) on :${E2E_BRIDGE_PORT}"
PAINCAVE_API_URL="$E2E_WORKER_URL" \
PAINCAVE_BRIDGE_PORT="$E2E_BRIDGE_PORT" \
PAINCAVE_BRIDGE_TOKEN="$E2E_BRIDGE_TOKEN" \
PAINCAVE_DATA_DIR="$TMP_DIR/bridge-data" \
  ./target/debug/trainer-bridge serve --mock --time-scale 60 >"$TMP_DIR/bridge.log" 2>&1 &
BRIDGE_PID=$!

wait_for_http "${E2E_BRIDGE_URL}/health" "Rust trainer-bridge" 30

echo "==> [sim-e2e] Running two-user E2E simulation driver"
E2E_BETTER_AUTH_SECRET="$E2E_BETTER_AUTH_SECRET" \
E2E_WRANGLER_STATE="$TMP_DIR/wrangler-state" \
E2E_BRIDGE_TOKEN="$E2E_BRIDGE_TOKEN" \
E2E_MCP_TOKEN="$E2E_MCP_TOKEN" \
  ./target/debug/paincave-cli sim-e2e --worker-url "$E2E_WORKER_URL" --bridge-url "$E2E_BRIDGE_URL"

echo "==> [sim-e2e] Vertical E2E simulation PASSED"
</file>

<file path=".github/workflows/deploy.yml">
name: Deploy to Cloudflare

on:
  push:
    branches:
      - main
  workflow_dispatch:

permissions:
  contents: read

concurrency:
  group: paincave-production
  cancel-in-progress: false

jobs:
  deploy:
    runs-on: ubuntu-latest
    timeout-minutes: 60

    steps:
      - name: Checkout
        uses: actions/checkout@v6

      - name: Preflight Cloudflare secrets and D1 access
        env:
          CLOUDFLARE_API_TOKEN: ${{ secrets.CLOUDFLARE_API_TOKEN }}
          CLOUDFLARE_ACCOUNT_ID: ${{ secrets.CLOUDFLARE_ACCOUNT_ID }}
          PAINCAVE_D1_DATABASE_ID: ${{ secrets.PAINCAVE_D1_DATABASE_ID }}
        run: |
          missing=0
          for name in CLOUDFLARE_API_TOKEN CLOUDFLARE_ACCOUNT_ID PAINCAVE_D1_DATABASE_ID; do
            if [ -z "${!name}" ]; then
              echo "::error::Missing required GitHub Actions secret: ${name}"
              missing=1
            fi
          done
          if [ "$missing" -ne 0 ]; then
            exit 1
          fi

          response=$(curl --silent --show-error --max-time 20 \
            -w $'\n%{http_code}' \
            -X POST "https://api.cloudflare.com/client/v4/accounts/${CLOUDFLARE_ACCOUNT_ID}/d1/database/${PAINCAVE_D1_DATABASE_ID}/query" \
            -H "Authorization: Bearer ${CLOUDFLARE_API_TOKEN}" \
            -H "Content-Type: application/json" \
            --data '{"sql":"SELECT 1"}')
          http_code="${response##*$'\n'}"
          body="${response%$'\n'*}"

          if [ "$http_code" != "200" ] || ! printf '%s' "$body" | grep -q '"success":true'; then
            echo "::error::Cloudflare D1 preflight failed (HTTP ${http_code}). Ensure CLOUDFLARE_API_TOKEN is a Custom Token scoped to CLOUDFLARE_ACCOUNT_ID with Account -> D1: Edit, Workers Scripts: Edit, Workers R2 Storage: Edit, and Account Settings: Read."
            printf '%s\n' "$body"
            exit 1
          fi
          echo "Cloudflare D1 preflight check passed."

      - name: Set up Node.js (for Wrangler CLI)
        uses: actions/setup-node@v4
        with:
          node-version: "22"

      - name: Set up Rust
        uses: dtolnay/rust-toolchain@stable
        with:
          targets: wasm32-unknown-unknown
          components: rustfmt, clippy

      - name: Install Rust WASM & Wrangler tools
        run: |
          npm install -g wrangler@4
          cargo install --locked worker-build trunk

      - name: Verify
        run: ./scripts/verify.sh --strict

      - name: Build web frontend
        working-directory: crates/paincave-web
        run: trunk build --release

      - name: Prepare production Worker config
        env:
          PAINCAVE_D1_DATABASE_ID: ${{ secrets.PAINCAVE_D1_DATABASE_ID }}
          BUILD_SHA: ${{ github.sha }}
        run: cargo run -q -p paincave-cli -- prepare-wrangler-config

      - name: Apply D1 migrations
        working-directory: crates/paincave-worker
        env:
          CLOUDFLARE_API_TOKEN: ${{ secrets.CLOUDFLARE_API_TOKEN }}
          CLOUDFLARE_ACCOUNT_ID: ${{ secrets.CLOUDFLARE_ACCOUNT_ID }}
        run: wrangler d1 migrations apply paincave-db --remote -y --config wrangler.local.jsonc

      - name: Deploy Worker
        uses: cloudflare/wrangler-action@v4
        with:
          apiToken: ${{ secrets.CLOUDFLARE_API_TOKEN }}
          accountId: ${{ secrets.CLOUDFLARE_ACCOUNT_ID }}
          workingDirectory: crates/paincave-worker
          command: deploy --config wrangler.local.jsonc --keep-vars --var APP_ENV:production --var BUILD_SHA:${{ github.sha }} --message "Deploy ${{ github.sha }}"

      - name: Verify deployment
        env:
          EXPECTED_SHA: ${{ github.sha }}
          APP_URL: ${{ vars.PAINCAVE_APP_URL || secrets.PAINCAVE_APP_URL }}
        run: |
          base_url="${APP_URL%/}"
          if [ -z "$base_url" ]; then
            echo "::warning::PAINCAVE_APP_URL is not configured in repository variables or secrets; skipping live /api/version verification."
            exit 0
          fi
          for attempt in $(seq 1 10); do
            response=$(curl --fail --silent --show-error --max-time 20 "${base_url}/api/version" || true)
            if printf '%s' "$response" | grep -qF "\"build_sha\":\"${EXPECTED_SHA}\""; then
              curl --fail --silent --show-error --max-time 20 "${base_url}/" -o /dev/null
              printf 'Deployed %s successfully\n' "$EXPECTED_SHA"
              exit 0
            fi
            sleep 3
          done
          echo "Deployment did not report the expected build SHA: ${EXPECTED_SHA}"
          exit 1
</file>

<file path="crates/trainer-bridge/src/server/mod.rs">
use std::sync::Arc;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::sync::{broadcast, mpsc};
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::protocol::{BridgeCommand, BridgeEvent, SensorStatus, WorkoutExecutionState};
use crate::storage::sqlite::SqliteStore;
use crate::transport::TrainerTransport;

#[derive(Clone)]
pub struct BridgeServerState {
    pub command_tx: mpsc::Sender<BridgeCommand>,
    pub event_tx: broadcast::Sender<BridgeEvent>,
    pub transport: Arc<dyn TrainerTransport>,
    pub store: SqliteStore,
    pub allowed_origin: Option<String>,
    pub current_state: Arc<tokio::sync::RwLock<WorkoutExecutionState>>,
    pub latest_session: Arc<tokio::sync::RwLock<BridgeEvent>>,
    pub latest_telemetry: Arc<tokio::sync::RwLock<Option<BridgeEvent>>>,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    version: &'static str,
    transport: String,
    trainer: crate::protocol::SensorConnectionState,
    hr: crate::protocol::SensorConnectionState,
    workout_state: WorkoutExecutionState,
    pending_uploads: usize,
    last_upload_error: Option<String>,
    unfinished_rides: Vec<RecoveredRideSummary>,
}

#[derive(Serialize)]
struct RecoveredRideSummary {
    ride_uuid: String,
    name: String,
    started_at: String,
    sample_count: i64,
}

fn canonical_http_origin(raw: &str) -> Option<String> {
    let url = reqwest::Url::parse(raw.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    url.host_str()?;
    Some(url.origin().ascii_serialization())
}

fn is_loopback_host(host: &str) -> bool {
    let bare = host.trim_matches(['[', ']']).to_ascii_lowercase();
    matches!(bare.as_str(), "localhost" | "127.0.0.1" | "::1")
}

fn is_origin_allowed(origin: Option<&str>, extra_allowed: Option<&str>) -> bool {
    let Some(raw) = origin else {
        // Non-browser local clients (CLI / automated drivers) may omit Origin
        return true;
    };
    let Ok(url) = reqwest::Url::parse(raw.trim()) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if let Some(host) = url.host_str()
        && is_loopback_host(host)
    {
        return true;
    }
    let Some(req_origin) = canonical_http_origin(raw) else {
        return false;
    };
    if let Some(allowed) = extra_allowed
        && !allowed.trim().is_empty()
    {
        return allowed
            .split(',')
            .filter_map(canonical_http_origin)
            .any(|item| item == req_origin);
    }
    false
}

fn is_host_allowed(host: Option<&str>) -> bool {
    let Some(raw) = host else {
        return true;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    let Ok(url) = reqwest::Url::parse(&format!("http://{trimmed}")) else {
        return false;
    };
    if url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    url.host_str().is_some_and(is_loopback_host)
}

pub fn build_router(state: BridgeServerState) -> Router {
    let allowed_origin = state.allowed_origin.clone();
    let cors = CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _req| {
            origin
                .to_str()
                .ok()
                .is_some_and(|raw| is_origin_allowed(Some(raw), allowed_origin.as_deref()))
        }))
        .allow_methods([Method::GET, Method::OPTIONS]);
    Router::new()
        .route("/health", get(health_handler))
        .route("/ws", get(ws_handler))
        .layer(cors)
        .with_state(state)
}

async fn health_handler(State(state): State<BridgeServerState>) -> Json<HealthResponse> {
    let (_, sensors): (_, SensorStatus) = state.transport.read_sample().await;
    let workout_state = *state.current_state.read().await;
    let pending_uploads = state.store.pending_upload_count().unwrap_or(0);
    let last_upload_error = state.store.latest_upload_error().ok().flatten();
    let unfinished_rides = state
        .store
        .detect_unfinished_rides()
        .unwrap_or_default()
        .into_iter()
        .map(|ride| RecoveredRideSummary {
            ride_uuid: ride.ride_uuid,
            name: ride.name,
            started_at: ride.started_at,
            sample_count: ride.sample_count,
        })
        .collect();

    Json(HealthResponse {
        status: "ok",
        version: env!("CARGO_PKG_VERSION"),
        transport: sensors.transport,
        trainer: sensors.trainer,
        hr: sensors.hr,
        workout_state,
        pending_uploads,
        last_upload_error,
        unfinished_rides,
    })
}

async fn ws_handler(
    headers: HeaderMap,
    State(state): State<BridgeServerState>,
    ws: WebSocketUpgrade,
) -> Response {
    let origin = headers
        .get(axum::http::header::ORIGIN)
        .and_then(|v| v.to_str().ok());
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok());
    if !is_origin_allowed(origin, state.allowed_origin.as_deref()) || !is_host_allowed(host) {
        return (StatusCode::FORBIDDEN, "Origin or Host not allowed").into_response();
    }
    ws.max_message_size(256 * 1024)
        .max_frame_size(256 * 1024)
        .on_upgrade(move |socket| handle_ws_connection(socket, state))
}

async fn handle_ws_connection(socket: WebSocket, state: BridgeServerState) {
    let (mut ws_tx, mut ws_rx) = socket.split();
    let mut event_rx = state.event_tx.subscribe();
    let (local_tx, mut local_rx) = mpsc::channel::<BridgeEvent>(16);
    let initial_session = state.latest_session.read().await.clone();
    let initial_telemetry = state.latest_telemetry.read().await.clone();
    let latest_session = Arc::clone(&state.latest_session);
    let latest_telemetry = Arc::clone(&state.latest_telemetry);

    let send_task = tokio::spawn(async move {
        if let Ok(text) = serde_json::to_string(&initial_session)
            && ws_tx.send(Message::Text(text.into())).await.is_err()
        {
            return;
        }
        if let Some(tel) = initial_telemetry
            && let Ok(text) = serde_json::to_string(&tel)
            && ws_tx.send(Message::Text(text.into())).await.is_err()
        {
            return;
        }
        loop {
            tokio::select! {
                local_ev = local_rx.recv() => {
                    let Some(ev) = local_ev else { break; };
                    if let Ok(text) = serde_json::to_string(&ev)
                        && ws_tx.send(Message::Text(text.into())).await.is_err()
                    {
                        break;
                    }
                }
                res = event_rx.recv() => {
                    match res {
                        Ok(ev) => {
                            let Ok(text) = serde_json::to_string(&ev) else {
                                continue;
                            };
                            if ws_tx.send(Message::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            tracing::warn!(skipped, "WebSocket client lagged behind bridge event broadcast");
                            let sess = latest_session.read().await.clone();
                            if let Ok(text) = serde_json::to_string(&sess)
                                && ws_tx.send(Message::Text(text.into())).await.is_err()
                            {
                                break;
                            }
                            if let Some(tel) = latest_telemetry.read().await.clone()
                                && let Ok(text) = serde_json::to_string(&tel)
                                && ws_tx.send(Message::Text(text.into())).await.is_err()
                            {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        }
    });

    while let Some(Ok(msg)) = ws_rx.next().await {
        match msg {
            Message::Text(text) => match serde_json::from_str::<BridgeCommand>(&text) {
                Ok(cmd) => {
                    if let Err(err) = cmd.validate() {
                        let _ = local_tx.try_send(BridgeEvent::Error {
                            code: "INVALID_COMMAND".to_string(),
                            message: err,
                        });
                        continue;
                    }
                    if state.command_tx.send(cmd).await.is_err() {
                        break;
                    }
                }
                Err(err) => {
                    let _ = local_tx.try_send(BridgeEvent::Error {
                        code: "INVALID_COMMAND".to_string(),
                        message: err.to_string(),
                    });
                }
            },
            Message::Close(_) => break,
            _ => {}
        }
    }

    send_task.abort();
}

#[cfg(test)]
mod tests {
    use super::{is_host_allowed, is_origin_allowed};

    #[test]
    fn origin_and_host_validation_blocks_spoofing_and_dns_rebinding() {
        assert!(is_origin_allowed(None, None));
        assert!(is_origin_allowed(Some("http://localhost:8787"), None));
        assert!(is_origin_allowed(Some("http://127.0.0.1:8787"), None));
        assert!(is_origin_allowed(Some("http://[::1]:8787"), None));
        assert!(is_origin_allowed(
            Some("https://paincave.example.workers.dev"),
            Some("https://paincave.example.workers.dev")
        ));

        // Prefix spoofing / credentials / non-allowed origins must be rejected
        assert!(!is_origin_allowed(Some("http://localhost.evil.com"), None));
        assert!(!is_origin_allowed(Some("http://127.0.0.1.evil.com"), None));
        assert!(!is_origin_allowed(
            Some("http://user:pass@localhost:8787"),
            None
        ));
        assert!(!is_origin_allowed(Some("https://evil.example"), None));
        assert!(!is_origin_allowed(
            Some("https://paincave.example.workers.dev.evil.com"),
            Some("https://paincave.example.workers.dev")
        ));

        assert!(is_host_allowed(None));
        assert!(is_host_allowed(Some("127.0.0.1:8765")));
        assert!(is_host_allowed(Some("localhost:18765")));
        assert!(is_host_allowed(Some("[::1]:8765")));
        assert!(!is_host_allowed(Some("")));
        assert!(!is_host_allowed(Some("evil.example:8765")));
        assert!(!is_host_allowed(Some("127.0.0.1.evil.com:8765")));
    }
}
</file>

<file path="crates/trainer-bridge/src/transport/ble_parse.rs">
use ftms::measurement::{
    MeasurementField, MeasurementKind, MeasurementOptions, decode_measurement,
};
use ftms::{
    ControlOptions, ControlRequest, ControlResponse, ResistanceControlFormat,
    decode_control_response, encode_control_request,
};

pub const FTMS_SERVICE_UUID: &str = "00001826-0000-1000-8000-00805f9b34fb";
pub const FTMS_INDOOR_BIKE_DATA_UUID: &str = "00002ad2-0000-1000-8000-00805f9b34fb";
pub const FTMS_CONTROL_POINT_UUID: &str = "00002ad9-0000-1000-8000-00805f9b34fb";

pub const CYCLING_POWER_SERVICE_UUID: &str = "00001818-0000-1000-8000-00805f9b34fb";
pub const CYCLING_POWER_MEASUREMENT_UUID: &str = "00002a63-0000-1000-8000-00805f9b34fb";

pub const HR_SERVICE_UUID: &str = "0000180d-0000-1000-8000-00805f9b34fb";
pub const HR_MEASUREMENT_UUID: &str = "00002a37-0000-1000-8000-00805f9b34fb";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CyclingPowerSample {
    pub watts: u16,
    pub crank_revolutions: Option<u16>,
    pub crank_event_time: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct IndoorBikeSample {
    pub watts: Option<u16>,
    pub hr_bpm: Option<u8>,
    pub cadence_rpm: Option<u8>,
    pub speed_kph: Option<f64>,
}

fn has_valid_field(present: u32, unavailable: u32, field: MeasurementField) -> bool {
    let mask = field.mask();
    (present & mask) != 0 && (unavailable & mask) == 0
}

pub fn parse_indoor_bike_data(bytes: &[u8]) -> Result<IndoorBikeSample, ftms::Error> {
    let decoded = decode_measurement(
        MeasurementKind::IndoorBike,
        bytes,
        MeasurementOptions::default(),
    )?;

    let speed_kph = if has_valid_field(
        decoded.present,
        decoded.unavailable,
        MeasurementField::Speed,
    ) {
        let raw_speed = decoded.values[MeasurementField::Speed.index()];
        Some((raw_speed.max(0) as f64) / 100.0)
    } else {
        None
    };

    let cadence_rpm = if has_valid_field(
        decoded.present,
        decoded.unavailable,
        MeasurementField::Cadence,
    ) {
        let raw_cadence = decoded.values[MeasurementField::Cadence.index()];
        Some(((raw_cadence.max(0) / 2).clamp(0, i32::from(u8::MAX))) as u8)
    } else {
        None
    };

    let watts = if has_valid_field(
        decoded.present,
        decoded.unavailable,
        MeasurementField::Power,
    ) {
        let raw_power = decoded.values[MeasurementField::Power.index()];
        Some((raw_power.clamp(0, i32::from(u16::MAX))) as u16)
    } else {
        None
    };

    let hr_bpm = if has_valid_field(
        decoded.present,
        decoded.unavailable,
        MeasurementField::HeartRate,
    ) {
        let raw_hr = decoded.values[MeasurementField::HeartRate.index()];
        Some((raw_hr.clamp(0, i32::from(u8::MAX))) as u8)
    } else {
        None
    };

    Ok(IndoorBikeSample {
        watts,
        hr_bpm,
        cadence_rpm,
        speed_kph,
    })
}

pub fn parse_cycling_power_measurement(bytes: &[u8]) -> Option<CyclingPowerSample> {
    let flags = u16::from_le_bytes([*bytes.first()?, *bytes.get(1)?]);
    let power = i16::from_le_bytes([*bytes.get(2)?, *bytes.get(3)?]);
    let mut offset: usize = 4;

    for (flag, field_len) in [(0, 1), (2, 2), (4, 6)] {
        if flags & (1 << flag) != 0 {
            offset = offset.checked_add(field_len)?;
            bytes.get(4..offset)?;
        }
    }

    let (crank_revolutions, crank_event_time) = if flags & (1 << 5) != 0 {
        let revs = u16::from_le_bytes([*bytes.get(offset)?, *bytes.get(offset + 1)?]);
        let event_time = u16::from_le_bytes([*bytes.get(offset + 2)?, *bytes.get(offset + 3)?]);
        (Some(revs), Some(event_time))
    } else {
        (None, None)
    };

    Some(CyclingPowerSample {
        watts: power.max(0) as u16,
        crank_revolutions,
        crank_event_time,
    })
}

pub fn cadence_from_crank_events(previous: (u16, u16), current: (u16, u16)) -> Option<u8> {
    if current == previous {
        return None;
    }
    let revolutions = current.0.wrapping_sub(previous.0);
    let event_ticks = current.1.wrapping_sub(previous.1);
    if event_ticks == 0 {
        return None;
    }
    let rpm =
        (u32::from(revolutions) * 60 * 1024 + u32::from(event_ticks) / 2) / u32::from(event_ticks);
    Some(rpm.min(u32::from(u8::MAX)) as u8)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeartRateMeasurement {
    pub bpm: u8,
    pub rr_intervals_ms: Vec<u16>,
}

pub fn parse_heart_rate_measurement_with_rr(bytes: &[u8]) -> Option<HeartRateMeasurement> {
    let flags = *bytes.first()?;
    let is_u16 = (flags & 0x01) != 0;
    let has_energy = (flags & 0x08) != 0;
    let has_rr_intervals = (flags & 0x10) != 0;
    let mut offset = 1usize;

    let bpm = if !is_u16 {
        let value = *bytes.get(offset)?;
        offset += 1;
        value
    } else {
        let lo = *bytes.get(offset)?;
        let hi = *bytes.get(offset + 1)?;
        offset += 2;
        u16::from_le_bytes([lo, hi]).min(u16::from(u8::MAX)) as u8
    };

    if has_energy {
        if bytes.len() < offset + 2 {
            return Some(HeartRateMeasurement {
                bpm,
                rr_intervals_ms: Vec::new(),
            });
        }
        offset += 2;
    }

    let mut rr_intervals_ms = Vec::new();
    if has_rr_intervals {
        while offset + 1 < bytes.len() {
            let lo = bytes[offset];
            let hi = bytes[offset + 1];
            offset += 2;
            let rr_units = u16::from_le_bytes([lo, hi]);
            if rr_units == 0 {
                continue;
            }
            let rr_ms = (u32::from(rr_units) * 1000u32 / 1024u32).clamp(300, 2000) as u16;
            rr_intervals_ms.push(rr_ms);
        }
    }

    Some(HeartRateMeasurement {
        bpm,
        rr_intervals_ms,
    })
}

pub fn parse_heart_rate_measurement(bytes: &[u8]) -> Option<u8> {
    parse_heart_rate_measurement_with_rr(bytes).map(|measurement| measurement.bpm)
}

pub fn parse_polar_ecg_frame(bytes: &[u8]) -> Option<Vec<i32>> {
    if bytes.len() < 10 {
        return None;
    }
    if (bytes[0] & 0x3f) != 0 {
        return None;
    }
    let frame_type = bytes[9];
    if (frame_type & 0x80) != 0 || (frame_type & 0x7f) != 0 {
        return None;
    }
    let content = &bytes[10..];
    if !content.len().is_multiple_of(3) {
        return None;
    }
    let mut samples = Vec::with_capacity(content.len() / 3);
    for chunk in content.as_chunks::<3>().0 {
        let mut raw = [0u8; 4];
        raw[..3].copy_from_slice(chunk);
        if (chunk[2] & 0x80) != 0 {
            raw[3] = 0xff;
        }
        samples.push(i32::from_le_bytes(raw));
    }
    Some(samples)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolarAccelerometerSample {
    pub x_mg: i16,
    pub y_mg: i16,
    pub z_mg: i16,
}

pub fn parse_polar_acc_frame(bytes: &[u8]) -> Option<Vec<PolarAccelerometerSample>> {
    if bytes.len() < 10 {
        return None;
    }
    if (bytes[0] & 0x3f) != 0x02 {
        return None;
    }
    let frame_type = bytes[9];
    if (frame_type & 0x80) != 0 {
        return None;
    }
    let content = &bytes[10..];
    match frame_type & 0x7f {
        0x00 => {
            if !content.len().is_multiple_of(3) {
                return None;
            }
            let mut samples = Vec::with_capacity(content.len() / 3);
            for chunk in content.as_chunks::<3>().0 {
                samples.push(PolarAccelerometerSample {
                    x_mg: i16::from(chunk[0] as i8),
                    y_mg: i16::from(chunk[1] as i8),
                    z_mg: i16::from(chunk[2] as i8),
                });
            }
            Some(samples)
        }
        0x01 => {
            if !content.len().is_multiple_of(6) {
                return None;
            }
            let mut samples = Vec::with_capacity(content.len() / 6);
            for chunk in content.as_chunks::<6>().0 {
                samples.push(PolarAccelerometerSample {
                    x_mg: i16::from_le_bytes([chunk[0], chunk[1]]),
                    y_mg: i16::from_le_bytes([chunk[2], chunk[3]]),
                    z_mg: i16::from_le_bytes([chunk[4], chunk[5]]),
                });
            }
            Some(samples)
        }
        0x02 => {
            if !content.len().is_multiple_of(9) {
                return None;
            }
            let mut samples = Vec::with_capacity(content.len() / 9);
            for chunk in content.as_chunks::<9>().0 {
                samples.push(PolarAccelerometerSample {
                    x_mg: i24_mg_to_i16(&chunk[0..3])?,
                    y_mg: i24_mg_to_i16(&chunk[3..6])?,
                    z_mg: i24_mg_to_i16(&chunk[6..9])?,
                });
            }
            Some(samples)
        }
        _ => None,
    }
}

fn i24_mg_to_i16(bytes: &[u8]) -> Option<i16> {
    if bytes.len() != 3 {
        return None;
    }
    let mut raw = [0u8; 4];
    raw[..3].copy_from_slice(bytes);
    if (bytes[2] & 0x80) != 0 {
        raw[3] = 0xff;
    }
    let value = i32::from_le_bytes(raw).clamp(i32::from(i16::MIN), i32::from(i16::MAX));
    Some(value as i16)
}

fn encode_control_payload(
    req: ControlRequest,
    options: ControlOptions,
) -> Result<Vec<u8>, ftms::Error> {
    let mut buf = [0u8; 16];
    let len = encode_control_request(req, options, &mut buf)?;
    Ok(buf[..len].to_vec())
}

pub fn encode_request_control() -> Result<Vec<u8>, ftms::Error> {
    encode_control_payload(
        ControlRequest {
            opcode: 0x00,
            operands: [0; 5],
            operand_count: 0,
        },
        ControlOptions::default(),
    )
}

pub fn encode_start_or_resume() -> Result<Vec<u8>, ftms::Error> {
    encode_control_payload(
        ControlRequest {
            opcode: 0x07,
            operands: [0; 5],
            operand_count: 0,
        },
        ControlOptions::default(),
    )
}

pub fn encode_set_target_power(watts: u16) -> Result<Vec<u8>, ftms::Error> {
    let clamped = i32::from(watts.min(i16::MAX as u16));
    encode_control_payload(
        ControlRequest {
            opcode: 0x05,
            operands: [clamped, 0, 0, 0, 0],
            operand_count: 1,
        },
        ControlOptions::default(),
    )
}

pub fn encode_set_resistance_pct(pct: f64) -> Result<Vec<u8>, ftms::Error> {
    let clamped = pct.clamp(0.0, 100.0).round() as i32;
    encode_control_payload(
        ControlRequest {
            opcode: 0x04,
            operands: [clamped, 0, 0, 0, 0],
            operand_count: 1,
        },
        ControlOptions {
            resistance_format: ResistanceControlFormat::Uint8Tenths,
        },
    )
}

pub fn encode_set_indoor_bike_simulation(grade_pct: f64) -> Result<Vec<u8>, ftms::Error> {
    // Wire units: wind speed = 0 m/s, grade = 0.01% signed16, crr = 0.0040 (40 * 1e-4), cw = 0.51 kg/m (51 * 1e-2)
    let grade_hundredths = (grade_pct.clamp(-40.0, 40.0) * 100.0).round() as i32;
    encode_control_payload(
        ControlRequest {
            opcode: 0x11,
            operands: [0, grade_hundredths, 40, 51, 0],
            operand_count: 4,
        },
        ControlOptions::default(),
    )
}

pub fn parse_control_point_response(bytes: &[u8]) -> Result<ControlResponse, ftms::Error> {
    decode_control_response(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ftms::decode_control_request;
    use ftms::measurement::{RawMeasurement, encode_measurement};

    #[test]
    fn parses_kickr_indoor_bike_data_with_speed_cadence_power_hr() -> anyhow::Result<()> {
        let mut raw = RawMeasurement::new(MeasurementKind::IndoorBike);
        raw.flags = (1 << 2) | (1 << 6) | (1 << 9); // More Data = 0 => Speed present, plus Cadence, Power, HR
        raw.present = MeasurementField::Speed.mask()
            | MeasurementField::Cadence.mask()
            | MeasurementField::Power.mask()
            | MeasurementField::HeartRate.mask();
        raw.values[MeasurementField::Speed.index()] = 3425; // 34.25 km/h
        raw.values[MeasurementField::Cadence.index()] = 180; // 90 rpm
        raw.values[MeasurementField::Power.index()] = 265; // 265 W
        raw.values[MeasurementField::HeartRate.index()] = 158; // 158 bpm

        let mut wire = [0u8; 16];
        let n = encode_measurement(&raw, MeasurementOptions::default(), &mut wire)?;
        let parsed = parse_indoor_bike_data(&wire[..n])?;

        assert_eq!(parsed.watts, Some(265));
        assert_eq!(parsed.cadence_rpm, Some(90));
        assert_eq!(parsed.hr_bpm, Some(158));
        assert_eq!(parsed.speed_kph, Some(34.25));
        Ok(())
    }

    #[test]
    fn parses_absent_fields_without_fabricating_zeroes() -> anyhow::Result<()> {
        // More Data = 1 (bit 0 set -> no Speed), Cadence present (bit 2), Power absent
        let wire = [0b0000_0101, 0x00, 170, 0]; // cadence raw 170 = 85 rpm
        let parsed = parse_indoor_bike_data(&wire)?;
        assert_eq!(parsed.speed_kph, None);
        assert_eq!(parsed.cadence_rpm, Some(85));
        assert_eq!(parsed.watts, None);
        assert_eq!(parsed.hr_bpm, None);
        Ok(())
    }

    #[test]
    fn parses_heart_rate_8bit_and_16bit_payloads() {
        assert_eq!(
            parse_heart_rate_measurement(&[0x06, 152, 0x30, 0x03]),
            Some(152)
        );
        assert_eq!(parse_heart_rate_measurement(&[0x01, 188, 0x00]), Some(188));
        assert_eq!(parse_heart_rate_measurement(&[0x01, 0x10]), None);
        assert_eq!(parse_heart_rate_measurement(&[]), None);
    }

    #[test]
    fn parses_polar_rr_intervals_from_heart_rate_measurement() {
        let parsed = parse_heart_rate_measurement_with_rr(&[
            0x16, // 8-bit HR + RR-interval flag
            152,  // bpm
            0x00, 0x04, // 1024 units = 1000 ms
            0x00, 0x02, // 512 units = 500 ms
        ]);
        assert_eq!(
            parsed,
            Some(HeartRateMeasurement {
                bpm: 152,
                rr_intervals_ms: vec![1000, 500],
            })
        );
    }

    #[test]
    fn parses_polar_ecg_samples_in_microvolts() {
        let mut frame = vec![0u8; 10];
        frame.extend_from_slice(&[
            0xe8, 0x03, 0x00, // 1000 uV
            0xff, 0xff, 0xff, // -1 uV
            0xd0, 0x07, 0x00, // 2000 uV
        ]);
        assert_eq!(parse_polar_ecg_frame(&frame), Some(vec![1000, -1, 2000]));
    }

    #[test]
    fn parses_polar_acc_xyz_in_milligravity() {
        let mut frame = vec![0u8; 10];
        frame[0] = 0x02;
        frame[9] = 0x01;
        frame.extend_from_slice(&[
            0xe8, 0xfc, // x = -800
            0xd0, 0x07, // y = 2000
            0x64, 0x00, // z = 100
        ]);
        assert_eq!(
            parse_polar_acc_frame(&frame),
            Some(vec![PolarAccelerometerSample {
                x_mg: -792,
                y_mg: 2000,
                z_mg: 100,
            }])
        );
    }

    #[test]
    fn parses_cycling_power_and_crank_revolution_data() -> anyhow::Result<()> {
        let parsed = parse_cycling_power_measurement(&[
            0x20, 0x00, 0xfa, 0x00, // crank revolutions present, 250 W
            10, 0, 0, 4, // 10 revolutions, event time 1024
        ])
        .ok_or_else(|| anyhow::anyhow!("expected valid cycling power measurement"))?;
        assert_eq!(parsed.watts, 250);
        assert_eq!(parsed.crank_revolutions, Some(10));
        assert_eq!(parsed.crank_event_time, Some(1024));
        assert_eq!(cadence_from_crank_events((9, 0), (10, 1024)), Some(60));
        assert_eq!(
            cadence_from_crank_events((u16::MAX, 0), (0, 1024)),
            Some(60)
        );
        assert_eq!(cadence_from_crank_events((10, 1024), (10, 1024)), None);
        Ok(())
    }

    #[test]
    fn skips_optional_cycling_power_fields_and_rejects_truncated_data() -> anyhow::Result<()> {
        let parsed = parse_cycling_power_measurement(&[
            0x35, 0x00, 0xc8, 0x00, // balance, torque, wheel and crank data
            50, 100, 0, // balance and accumulated torque
            1, 0, 0, 0, 0, 0, // wheel data
            22, 0, 0, 4, // crank data
        ])
        .ok_or_else(|| anyhow::anyhow!("expected valid cycling power measurement"))?;
        assert_eq!(parsed.watts, 200);
        assert_eq!(parsed.crank_revolutions, Some(22));
        assert_eq!(parsed.crank_event_time, Some(1024));
        assert_eq!(parse_cycling_power_measurement(&[0x20, 0, 100, 0]), None);
        Ok(())
    }

    #[test]
    fn round_trips_control_point_commands_and_responses() -> anyhow::Result<()> {
        let req_ctrl = encode_request_control()?;
        assert_eq!(req_ctrl, vec![0x00]);

        let start = encode_start_or_resume()?;
        assert_eq!(start, vec![0x07]);

        let erg = encode_set_target_power(275)?;
        let decoded_erg = decode_control_request(&erg, ControlOptions::default())?;
        assert_eq!(decoded_erg.opcode, 0x05);
        assert_eq!(decoded_erg.operands[0], 275);

        let res = encode_set_resistance_pct(65.0)?;
        let decoded_res = decode_control_request(
            &res,
            ControlOptions {
                resistance_format: ResistanceControlFormat::Uint8Tenths,
            },
        )?;
        assert_eq!(decoded_res.opcode, 0x04);
        assert_eq!(decoded_res.operands[0], 65);

        let slope_pos = encode_set_indoor_bike_simulation(6.5)?;
        let decoded_pos = decode_control_request(&slope_pos, ControlOptions::default())?;
        assert_eq!(decoded_pos.opcode, 0x11);
        assert_eq!(decoded_pos.operands[1], 650);

        let slope_neg = encode_set_indoor_bike_simulation(-3.25)?;
        let decoded_neg = decode_control_request(&slope_neg, ControlOptions::default())?;
        assert_eq!(decoded_neg.opcode, 0x11);
        assert_eq!(decoded_neg.operands[1], -325);

        let ok_resp = parse_control_point_response(&[0x80, 0x05, 0x01])?;
        assert_eq!(ok_resp.request_opcode, 0x05);
        assert_eq!(ok_resp.result_code, 0x01);

        let rej_resp = parse_control_point_response(&[0x80, 0x11, 0x04])?;
        assert_eq!(rej_resp.request_opcode, 0x11);
        assert_eq!(rej_resp.result_code, 0x04);
        Ok(())
    }
}
</file>

<file path="crates/trainer-bridge/src/transport/mock.rs">
use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::Mutex;

use crate::protocol::{
    HrvMeasurementPhase, HrvMeasurementStatus, LiveStreamKind, LiveStreamStatus,
    PolarAccelerometerSample, SensorConnectionState, SensorStatus, WorkoutStepMode,
};
use crate::transport::{RawSensorSample, TrainerTransport};

#[derive(Debug)]
struct MockState {
    mode: WorkoutStepMode,
    target_watts: u16,
    target_grade_pct: f64,
    resistance_pct: f64,
    current_watts: f64,
    current_hr: f64,
    tick: u32,
    cadence_zero_ticks_remaining: u32,
    hrv_phase: HrvMeasurementPhase,
    hrv_elapsed_s: u32,
    hrv_duration_s: u32,
    hrv_rr_count: u32,
    hrv_hr_history_bpm: Vec<u8>,
    hrv_rr_history_ms: Vec<u16>,
    hrv_ecg_samples_uv: Vec<i32>,
    live_hr_requested: bool,
    live_rr_requested: bool,
    live_ecg_requested: bool,
    live_acc_requested: bool,
    live_hr_history_bpm: Vec<u8>,
    live_rr_history_ms: Vec<u16>,
    live_ecg_samples_uv: Vec<i32>,
    live_acc_samples: Vec<PolarAccelerometerSample>,
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            mode: WorkoutStepMode::Erg,
            target_watts: 140,
            target_grade_pct: 0.0,
            resistance_pct: 20.0,
            current_watts: 130.0,
            current_hr: 112.0,
            tick: 0,
            cadence_zero_ticks_remaining: 0,
            hrv_phase: HrvMeasurementPhase::Idle,
            hrv_elapsed_s: 0,
            hrv_duration_s: 0,
            hrv_rr_count: 0,
            hrv_hr_history_bpm: Vec::new(),
            hrv_rr_history_ms: Vec::new(),
            hrv_ecg_samples_uv: Vec::new(),
            live_hr_requested: false,
            live_rr_requested: false,
            live_ecg_requested: false,
            live_acc_requested: false,
            live_hr_history_bpm: Vec::new(),
            live_rr_history_ms: Vec::new(),
            live_ecg_samples_uv: Vec::new(),
            live_acc_samples: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct MockTransport {
    state: Arc<Mutex<MockState>>,
}

impl MockTransport {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub async fn last_slope_grade_pct(&self) -> (WorkoutStepMode, f64) {
        let guard = self.state.lock().await;
        (guard.mode, guard.target_grade_pct)
    }
}

#[async_trait]
impl TrainerTransport for MockTransport {
    fn transport_name(&self) -> &'static str {
        "mock"
    }

    async fn read_sample(&self) -> (RawSensorSample, SensorStatus) {
        let guard = self.state.lock().await;
        let cadence = if guard.cadence_zero_ticks_remaining > 0 {
            0
        } else {
            let wobble = ((guard.tick % 5) as i16 - 2) as i16;
            (90 + wobble).clamp(60, 120) as u8
        };

        let watts = if cadence == 0 {
            0
        } else {
            let noise = ((guard.tick * 7) % 9) as f64 - 4.0;
            (guard.current_watts + noise).max(0.0).round() as u16
        };

        let hr = guard.current_hr.clamp(55.0, 205.0).round() as u8;
        let speed_kph = if cadence == 0 {
            0.0
        } else {
            ((20.0 + (f64::from(watts) / 280.0) * 18.0) * 10.0).round() / 10.0
        };

        let sample = RawSensorSample {
            watts: Some(watts),
            hr_bpm: Some(hr),
            cadence_rpm: Some(cadence),
            speed_kph: Some(speed_kph),
        };
        let status = SensorStatus {
            trainer: SensorConnectionState::Connected,
            hr: SensorConnectionState::Connected,
            transport: "mock".to_string(),
            hrv: HrvMeasurementStatus {
                phase: guard.hrv_phase,
                elapsed_s: guard.hrv_elapsed_s,
                remaining_s: guard.hrv_duration_s.saturating_sub(guard.hrv_elapsed_s),
                rr_count: guard.hrv_rr_count,
                rmssd_ms: (guard.hrv_phase == HrvMeasurementPhase::Complete).then_some(52),
                average_hr_bpm: (guard.hrv_phase == HrvMeasurementPhase::Complete).then_some(58),
                recent_hr_bpm: guard.hrv_hr_history_bpm.clone(),
                recent_rr_ms: guard.hrv_rr_history_ms.clone(),
                recent_ecg_uv: guard.hrv_ecg_samples_uv.clone(),
                ecg_available: guard.hrv_phase == HrvMeasurementPhase::Measuring
                    || guard.hrv_phase == HrvMeasurementPhase::Complete,
                ecg_running: guard.hrv_phase == HrvMeasurementPhase::Measuring,
            },
            live_stream: LiveStreamStatus {
                hr_running: guard.live_hr_requested,
                rr_running: guard.live_rr_requested,
                ecg_running: guard.live_ecg_requested,
                acc_running: guard.live_acc_requested,
                battery_pct: Some(80),
                recent_hr_bpm: guard.live_hr_history_bpm.clone(),
                recent_rr_ms: guard.live_rr_history_ms.clone(),
                recent_ecg_uv: guard.live_ecg_samples_uv.clone(),
                recent_acc: guard.live_acc_samples.clone(),
            },
        };
        (sample, status)
    }

    async fn set_erg_watts(&self, watts: u16) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.mode = WorkoutStepMode::Erg;
        guard.target_watts = watts;
        Ok(())
    }

    async fn set_slope_grade(&self, grade_pct: f64) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.mode = WorkoutStepMode::Slope;
        guard.target_grade_pct = grade_pct;
        Ok(())
    }

    async fn set_resistance_pct(&self, pct: f64) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.mode = WorkoutStepMode::Resistance;
        guard.resistance_pct = pct;
        Ok(())
    }

    async fn scan_sensors(&self) -> anyhow::Result<()> {
        Ok(())
    }

    async fn inject_fault_cadence_zero(&self, seconds: u32) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.cadence_zero_ticks_remaining = seconds;
        Ok(())
    }

    async fn start_hrv_measurement(&self, duration_s: u32) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.hrv_phase = HrvMeasurementPhase::Measuring;
        guard.hrv_elapsed_s = 0;
        guard.hrv_duration_s = duration_s;
        guard.hrv_rr_count = 0;
        guard.hrv_hr_history_bpm.clear();
        guard.hrv_rr_history_ms.clear();
        guard.hrv_ecg_samples_uv.clear();
        Ok(())
    }

    async fn cancel_hrv_measurement(&self) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        guard.hrv_phase = HrvMeasurementPhase::Cancelled;
        guard.hrv_elapsed_s = 0;
        guard.hrv_rr_count = 0;
        guard.hrv_hr_history_bpm.clear();
        guard.hrv_rr_history_ms.clear();
        guard.hrv_ecg_samples_uv.clear();
        Ok(())
    }

    async fn start_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        for stream in streams {
            match stream {
                LiveStreamKind::HeartRate => guard.live_hr_requested = true,
                LiveStreamKind::RrIntervals => guard.live_rr_requested = true,
                LiveStreamKind::Ecg => guard.live_ecg_requested = true,
                LiveStreamKind::Accelerometer => guard.live_acc_requested = true,
            }
        }
        Ok(())
    }

    async fn stop_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let mut guard = self.state.lock().await;
        for stream in streams {
            match stream {
                LiveStreamKind::HeartRate => guard.live_hr_requested = false,
                LiveStreamKind::RrIntervals => guard.live_rr_requested = false,
                LiveStreamKind::Ecg => guard.live_ecg_requested = false,
                LiveStreamKind::Accelerometer => guard.live_acc_requested = false,
            }
        }
        Ok(())
    }

    async fn read_hrv_status(&self) -> HrvMeasurementStatus {
        let guard = self.state.lock().await;
        HrvMeasurementStatus {
            phase: guard.hrv_phase,
            elapsed_s: guard.hrv_elapsed_s,
            remaining_s: guard.hrv_duration_s.saturating_sub(guard.hrv_elapsed_s),
            rr_count: guard.hrv_rr_count,
            rmssd_ms: (guard.hrv_phase == HrvMeasurementPhase::Complete).then_some(52),
            average_hr_bpm: (guard.hrv_phase == HrvMeasurementPhase::Complete).then_some(58),
            recent_hr_bpm: guard.hrv_hr_history_bpm.clone(),
            recent_rr_ms: guard.hrv_rr_history_ms.clone(),
            recent_ecg_uv: guard.hrv_ecg_samples_uv.clone(),
            ecg_available: guard.hrv_phase == HrvMeasurementPhase::Measuring
                || guard.hrv_phase == HrvMeasurementPhase::Complete,
            ecg_running: guard.hrv_phase == HrvMeasurementPhase::Measuring,
        }
    }

    async fn advance_simulated_second(&self) {
        let mut guard = self.state.lock().await;
        guard.tick = guard.tick.saturating_add(1);

        if guard.hrv_phase == HrvMeasurementPhase::Measuring {
            guard.hrv_elapsed_s = guard.hrv_elapsed_s.saturating_add(1);
            guard.hrv_rr_count = guard.hrv_rr_count.saturating_add(1);
            if guard.hrv_elapsed_s >= guard.hrv_duration_s {
                guard.hrv_phase = if guard.hrv_rr_count >= 120 {
                    HrvMeasurementPhase::Complete
                } else {
                    HrvMeasurementPhase::InsufficientData
                };
            }
        }

        let desired_watts = if guard.cadence_zero_ticks_remaining > 0 {
            guard.cadence_zero_ticks_remaining -= 1;
            0.0
        } else {
            match guard.mode {
                WorkoutStepMode::Erg => f64::from(guard.target_watts),
                WorkoutStepMode::Slope => (180.0 + guard.target_grade_pct * 18.0).max(80.0),
                WorkoutStepMode::Resistance => (80.0 + guard.resistance_pct * 3.0).max(60.0),
            }
        };

        // First-order KICKR flywheel lag (~2s tau)
        guard.current_watts += (desired_watts - guard.current_watts) * 0.55;

        // First-order HR kinetics
        let target_hr = 96.0 + (guard.current_watts / 260.0) * 68.0;
        let hr_alpha = if target_hr > guard.current_hr {
            1.0 / 26.0
        } else {
            1.0 / 32.0
        };
        guard.current_hr += (target_hr - guard.current_hr) * hr_alpha;

        if guard.live_hr_requested {
            let hr_sample = guard.current_hr.round().clamp(55.0, 205.0) as u8;
            guard.live_hr_history_bpm.push(hr_sample);
            if guard.live_hr_history_bpm.len() > 240 {
                let excess = guard.live_hr_history_bpm.len() - 240;
                guard.live_hr_history_bpm.drain(0..excess);
            }
        }
        if guard.live_rr_requested {
            let rr_sample = 900 + (guard.tick % 201) as u16;
            guard.live_rr_history_ms.push(rr_sample);
            if guard.live_rr_history_ms.len() > 300 {
                let excess = guard.live_rr_history_ms.len() - 300;
                guard.live_rr_history_ms.drain(0..excess);
            }
        }
        if guard.live_ecg_requested {
            let mut ecg_samples = Vec::with_capacity(130);
            for sample_index in 0..130usize {
                let angle = (sample_index as f64 / 130.0) * std::f64::consts::TAU;
                let baseline = (angle * 1.0).sin() * 35.0;
                let beat_phase = sample_index % 65;
                let spike = if beat_phase == 10 {
                    900.0
                } else if beat_phase == 11 {
                    -300.0
                } else if (38..=42).contains(&beat_phase) {
                    180.0
                } else {
                    0.0
                };
                ecg_samples.push((baseline + spike).round() as i32);
            }
            guard.live_ecg_samples_uv.extend(ecg_samples);
            if guard.live_ecg_samples_uv.len() > 2600 {
                let excess = guard.live_ecg_samples_uv.len() - 2600;
                guard.live_ecg_samples_uv.drain(0..excess);
            }
        }
        if guard.live_acc_requested {
            let tick = guard.tick as f64;
            let sample = PolarAccelerometerSample {
                x_mg: ((tick.sin() * 500.0).round() as i16),
                y_mg: ((tick.cos() * 300.0).round() as i16),
                z_mg: 1000,
            };
            guard.live_acc_samples.push(sample);
            if guard.live_acc_samples.len() > 300 {
                let excess = guard.live_acc_samples.len() - 300;
                guard.live_acc_samples.drain(0..excess);
            }
        }

        if guard.hrv_phase == HrvMeasurementPhase::Measuring {
            let hr_sample = guard.current_hr.round().clamp(55.0, 205.0) as u8;
            let rr_sample = 900 + (guard.tick % 201) as u16;
            let mut ecg_samples = Vec::with_capacity(130);
            for sample_index in 0..130usize {
                let angle = (sample_index as f64 / 130.0) * std::f64::consts::TAU;
                let baseline = (angle * 1.0).sin() * 35.0;
                let beat_phase = sample_index % 65;
                let spike = if beat_phase == 10 {
                    900.0
                } else if beat_phase == 11 {
                    -300.0
                } else if (38..=42).contains(&beat_phase) {
                    180.0
                } else {
                    0.0
                };
                ecg_samples.push((baseline + spike).round() as i32);
            }

            guard.hrv_hr_history_bpm.push(hr_sample);
            if guard.hrv_hr_history_bpm.len() > 240 {
                let excess = guard.hrv_hr_history_bpm.len() - 240;
                guard.hrv_hr_history_bpm.drain(0..excess);
            }
            guard.hrv_rr_history_ms.push(rr_sample);
            if guard.hrv_rr_history_ms.len() > 300 {
                let excess = guard.hrv_rr_history_ms.len() - 300;
                guard.hrv_rr_history_ms.drain(0..excess);
            }
            guard.hrv_ecg_samples_uv.extend(ecg_samples);
            if guard.hrv_ecg_samples_uv.len() > 2600 {
                let excess = guard.hrv_ecg_samples_uv.len() - 2600;
                guard.hrv_ecg_samples_uv.drain(0..excess);
            }
        }
    }
}
</file>

<file path="crates/trainer-bridge/src/lib.rs">
pub mod engine;
pub mod fit;
pub mod physiology;
pub mod protocol;
pub mod route;
pub mod server;
pub mod storage;
pub mod transport;
pub mod uploader;

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{Notify, RwLock, broadcast, mpsc};

use crate::engine::workout::WorkoutEngine;
use crate::protocol::{BridgeCommand, BridgeEvent, WorkoutExecutionState};
use crate::server::{BridgeServerState, build_router};
use crate::storage::sqlite::SqliteStore;
use crate::transport::TrainerTransport;
use crate::uploader::{UploaderConfig, run_uploader_loop_with_shutdown};

pub struct RunningBridgeHandle {
    pub local_addr: std::net::SocketAddr,
    pub shutdown_tx: tokio::sync::oneshot::Sender<()>,
}

#[derive(Debug, Clone, Default)]
pub struct BridgeServiceOptions {
    pub synthetic_route: bool,
}

pub async fn start_bridge_service(
    transport: Arc<dyn TrainerTransport>,
    store: SqliteStore,
    uploader_config: UploaderConfig,
    port: u16,
    time_scale: u32,
    allowed_origin: Option<String>,
) -> anyhow::Result<RunningBridgeHandle> {
    start_bridge_service_with_options(
        transport,
        store,
        uploader_config,
        port,
        time_scale,
        allowed_origin,
        BridgeServiceOptions::default(),
    )
    .await
}

pub async fn start_bridge_service_with_options(
    transport: Arc<dyn TrainerTransport>,
    store: SqliteStore,
    uploader_config: UploaderConfig,
    port: u16,
    time_scale: u32,
    allowed_origin: Option<String>,
    options: BridgeServiceOptions,
) -> anyhow::Result<RunningBridgeHandle> {
    let unfinished = store.detect_unfinished_rides()?;
    for ride in &unfinished {
        tracing::warn!(
            ride_uuid = %ride.ride_uuid,
            name = %ride.name,
            samples = ride.sample_count,
            "Detected unfinished ride in local crash-recovery DB"
        );
    }

    let (cmd_tx, mut cmd_rx) = mpsc::channel::<BridgeCommand>(64);
    let (event_tx, _) = broadcast::channel::<BridgeEvent>(128);
    let upload_notify = Arc::new(Notify::new());

    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let (shutdown_watch_tx, shutdown_watch_rx) = tokio::sync::watch::channel(false);

    let uploader_store = store.clone();
    let uploader_notify = Arc::clone(&upload_notify);
    let uploader_event_tx = event_tx.clone();
    let uploader_shutdown = shutdown_watch_rx.clone();
    tokio::spawn(async move {
        run_uploader_loop_with_shutdown(
            uploader_store,
            uploader_config,
            uploader_notify,
            uploader_event_tx,
            uploader_shutdown,
        )
        .await;
    });

    let mut engine = WorkoutEngine::new(Arc::clone(&transport), store.clone(), upload_notify)
        .with_synthetic_route(options.synthetic_route);
    if let Some(recovered) = unfinished
        .iter()
        .max_by(|left, right| left.started_at.cmp(&right.started_at))
    {
        match (
            store.load_ride_metadata(&recovered.ride_uuid),
            store.load_ride_samples(&recovered.ride_uuid),
        ) {
            (Ok(meta_json), Ok(samples)) => {
                tracing::info!(
                    ride_uuid = %recovered.ride_uuid,
                    name = %recovered.name,
                    samples = samples.len(),
                    "Restoring unfinished ride in a paused recovery state"
                );
                engine.recover_active_ride(
                    &recovered.ride_uuid,
                    &recovered.name,
                    &recovered.started_at,
                    meta_json.as_deref(),
                    samples,
                );
            }
            (Err(err), _) | (_, Err(err)) => {
                tracing::error!(
                    error = %err,
                    ride_uuid = %recovered.ride_uuid,
                    "Failed to load unfinished ride recovery state"
                );
            }
        }
    }
    let current_state = Arc::new(RwLock::new(engine.state()));
    let latest_session = Arc::new(RwLock::new(engine.session_state_event()));
    let latest_telemetry = Arc::new(RwLock::new(None));
    let engine_event_tx = event_tx.clone();
    let engine_state = Arc::clone(&current_state);
    let engine_latest_session = Arc::clone(&latest_session);
    let engine_latest_telemetry = Arc::clone(&latest_telemetry);
    let mut engine_shutdown = shutdown_watch_rx;
    let tick_ms = (1000 / u64::from(time_scale.max(1))).max(5);

    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(tick_ms));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                changed = engine_shutdown.changed() => {
                    if changed.is_err() || *engine_shutdown.borrow() {
                        break;
                    }
                }
                Some(cmd) = cmd_rx.recv() => {
                    let events = engine.handle_command(cmd).await;
                    *engine_state.write().await = engine.state();
                    *engine_latest_session.write().await = engine.session_state_event();
                    for ev in events {
                        if matches!(&ev, BridgeEvent::Telemetry { .. }) {
                            *engine_latest_telemetry.write().await = Some(ev.clone());
                        }
                        let _ = engine_event_tx.send(ev);
                    }
                }
                _ = ticker.tick() => {
                    let prev_state = engine.state();
                    let ev = engine.tick_one_second().await;
                    let cur_state = engine.state();
                    *engine_state.write().await = cur_state;
                    *engine_latest_telemetry.write().await = Some(ev.clone());
                    if cur_state != WorkoutExecutionState::Idle {
                        *engine_latest_session.write().await = engine.session_state_event();
                    }
                    let _ = engine_event_tx.send(ev);
                    if prev_state != WorkoutExecutionState::Completed
                        && cur_state == WorkoutExecutionState::Completed
                        && let Some(summary) =
                            engine.build_current_ride_summary(None, None, None, None, None)
                    {
                        let _ = engine_event_tx.send(BridgeEvent::RideSummaryPreview {
                            summary: Box::new(summary),
                            sample_count: engine.sample_count(),
                        });
                    }
                }
            }
        }
    });

    let server_state = BridgeServerState {
        command_tx: cmd_tx,
        event_tx,
        transport,
        store,
        allowed_origin,
        current_state,
        latest_session,
        latest_telemetry,
    };

    let router = build_router(server_state);
    let bind_addr = format!("127.0.0.1:{port}");
    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;
    let local_addr = listener.local_addr()?;

    tokio::spawn(async move {
        let server = axum::serve(listener, router).with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
            let _ = shutdown_watch_tx.send(true);
        });
        if let Err(err) = server.await {
            tracing::error!(error = %err, "Axum bridge server exited with error");
        }
    });

    Ok(RunningBridgeHandle {
        local_addr,
        shutdown_tx,
    })
}
</file>

<file path="crates/trainer-bridge/src/engine/workout.rs">
use std::collections::VecDeque;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use uuid::Uuid;

use crate::engine::erg_guard::{ErgGuard, ErgGuardOutcome};
use crate::fit::encoder::encode_cycling_fit;
use crate::physiology::compute_ride_metrics;
use crate::protocol::{
    BridgeCommand, BridgeEvent, FlattenedStep, LiveHistoryPoint, OPEN_ENDED_STEP_DURATION_S,
    RideUploadSummary, RoutePayload, TelemetrySample, UploadStatus, WorkoutExecutionState,
    WorkoutStepMode,
};
use crate::route::{SyntheticRoute, SyntheticRoutePosition};
use crate::storage::sqlite::SqliteStore;
use crate::transport::TrainerTransport;

#[derive(Debug, Clone)]
struct ActiveWorkoutMeta {
    workout_id: Option<String>,
    planned_session_id: Option<String>,
    name: String,
    ftp_watts: u16,
    lthr_bpm: Option<u16>,
    hrmax_bpm: Option<u16>,
    weight_kg: Option<f64>,
}

impl Default for ActiveWorkoutMeta {
    fn default() -> Self {
        Self {
            workout_id: None,
            planned_session_id: None,
            name: "Free Ride".to_string(),
            ftp_watts: 250,
            lthr_bpm: Some(170),
            hrmax_bpm: Some(190),
            weight_kg: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedActiveWorkoutState {
    #[serde(default)]
    workout_id: Option<String>,
    #[serde(default)]
    planned_session_id: Option<String>,
    #[serde(default = "default_recovered_workout_name")]
    name: String,
    #[serde(default = "default_recovered_ftp")]
    ftp_watts: u16,
    #[serde(default)]
    lthr_bpm: Option<u16>,
    #[serde(default)]
    hrmax_bpm: Option<u16>,
    #[serde(default)]
    weight_kg: Option<f64>,
    #[serde(default)]
    steps: Vec<FlattenedStep>,
    #[serde(default)]
    route: Option<RoutePayload>,
    #[serde(default = "default_recovered_erg_bias")]
    erg_bias_pct: u16,
    #[serde(default)]
    step_index: usize,
    #[serde(default)]
    step_elapsed_s: u32,
    #[serde(default)]
    elapsed_s: u32,
    #[serde(default)]
    manual_mode_override: Option<WorkoutStepMode>,
    #[serde(default)]
    manual_watts_override: Option<u16>,
    #[serde(default)]
    manual_grade_override: Option<f64>,
    #[serde(default)]
    manual_resistance_override: Option<f64>,
    #[serde(default)]
    session_route_active: bool,
    #[serde(default)]
    route_sim_mode: bool,
    #[serde(default = "default_recovered_route_difficulty")]
    route_trainer_difficulty_pct: u8,
    #[serde(default)]
    synthetic_route_distance_m: f64,
}

fn default_recovered_workout_name() -> String {
    "Free Ride".to_string()
}

fn default_recovered_ftp() -> u16 {
    250
}

fn default_recovered_erg_bias() -> u16 {
    100
}

fn default_recovered_route_difficulty() -> u8 {
    100
}

impl Default for PersistedActiveWorkoutState {
    fn default() -> Self {
        Self {
            workout_id: None,
            planned_session_id: None,
            name: default_recovered_workout_name(),
            ftp_watts: default_recovered_ftp(),
            lthr_bpm: None,
            hrmax_bpm: None,
            weight_kg: None,
            steps: Vec::new(),
            route: None,
            erg_bias_pct: default_recovered_erg_bias(),
            step_index: 0,
            step_elapsed_s: 0,
            elapsed_s: 0,
            manual_mode_override: None,
            manual_watts_override: None,
            manual_grade_override: None,
            manual_resistance_override: None,
            session_route_active: false,
            route_sim_mode: false,
            route_trainer_difficulty_pct: default_recovered_route_difficulty(),
            synthetic_route_distance_m: 0.0,
        }
    }
}

pub struct WorkoutEngine {
    transport: Arc<dyn TrainerTransport>,
    store: SqliteStore,
    upload_notify: Arc<Notify>,
    state: WorkoutExecutionState,
    ride_uuid: Option<String>,
    started_at: Option<DateTime<Utc>>,
    meta: ActiveWorkoutMeta,
    steps: Vec<FlattenedStep>,
    step_index: usize,
    step_elapsed_s: u32,
    elapsed_s: u32,
    erg_bias_pct: u16,
    manual_mode_override: Option<WorkoutStepMode>,
    manual_watts_override: Option<u16>,
    manual_grade_override: Option<f64>,
    manual_resistance_override: Option<f64>,
    last_sent_mode: Option<WorkoutStepMode>,
    last_sent_watts: Option<u16>,
    last_sent_grade: Option<f64>,
    last_sent_resistance: Option<f64>,
    erg_guard: ErgGuard,
    samples: Vec<TelemetrySample>,
    watts_window_3s: VecDeque<u16>,
    synthetic_route_enabled: bool,
    session_route_active: bool,
    route_sim_mode: bool,
    route_trainer_difficulty_pct: u8,
    loaded_route_payload: Option<RoutePayload>,
    synthetic_route: SyntheticRoute,
    last_route_position: Option<SyntheticRoutePosition>,
}

impl WorkoutEngine {
    pub fn new(
        transport: Arc<dyn TrainerTransport>,
        store: SqliteStore,
        upload_notify: Arc<Notify>,
    ) -> Self {
        Self {
            transport,
            store,
            upload_notify,
            state: WorkoutExecutionState::Idle,
            ride_uuid: None,
            started_at: None,
            meta: ActiveWorkoutMeta::default(),
            steps: Vec::new(),
            step_index: 0,
            step_elapsed_s: 0,
            elapsed_s: 0,
            erg_bias_pct: 100,
            manual_mode_override: None,
            manual_watts_override: None,
            manual_grade_override: None,
            manual_resistance_override: None,
            last_sent_mode: None,
            last_sent_watts: None,
            last_sent_grade: None,
            last_sent_resistance: None,
            erg_guard: ErgGuard::new(),
            samples: Vec::new(),
            watts_window_3s: VecDeque::with_capacity(3),
            synthetic_route_enabled: false,
            session_route_active: false,
            route_sim_mode: false,
            route_trainer_difficulty_pct: 100,
            loaded_route_payload: None,
            synthetic_route: SyntheticRoute::default(),
            last_route_position: None,
        }
    }

    fn route_active(&self) -> bool {
        self.session_route_active || self.synthetic_route_enabled
    }

    fn clear_session_route(&mut self) {
        self.session_route_active = false;
        self.route_sim_mode = false;
        self.route_trainer_difficulty_pct = 100;
        self.loaded_route_payload = None;
        self.synthetic_route = SyntheticRoute::default();
        self.last_route_position = None;
    }

    pub fn session_state_event(&self) -> BridgeEvent {
        let start = self.samples.len().saturating_sub(7200);
        let history = self.samples[start..]
            .iter()
            .map(|s| LiveHistoryPoint {
                t_s: s.t_s,
                watts: s.watts,
                target_watts: s.target_watts,
                hr_bpm: s.hr_bpm,
            })
            .collect();
        BridgeEvent::SessionState {
            workout_name: if self.state == WorkoutExecutionState::Idle {
                None
            } else {
                Some(self.meta.name.clone())
            },
            steps: self.steps.clone(),
            route: self.loaded_route_payload.clone(),
            history,
        }
    }

    async fn snapshot_telemetry_event(&self) -> BridgeEvent {
        let (raw, sensors) = self.transport.read_sample().await;
        let mut watts_3s = None;
        if !self.watts_window_3s.is_empty() {
            let sum: u32 = self.watts_window_3s.iter().map(|w| u32::from(*w)).sum();
            watts_3s = Some((sum as f64 / self.watts_window_3s.len() as f64).round() as u16);
        }

        let (mut mode, mut target_watts, mut target_grade, _) = self.compute_desired_target();
        let route_active = self.route_active();
        if route_active && self.route_sim_mode && self.manual_mode_override.is_none() {
            let current_grade = self
                .synthetic_route
                .position_at(self.synthetic_route.distance_m())
                .grade_pct;
            let scaled = (current_grade * f64::from(self.route_trainer_difficulty_pct) / 100.0)
                .clamp(-10.0, 20.0);
            mode = WorkoutStepMode::Slope;
            target_watts = None;
            target_grade = Some((scaled * 10.0).round() / 10.0);
        }

        let cur_step = self.steps.get(self.step_index);
        let step_remaining_s = self.step_remaining_s();
        let telemetry_route = if route_active {
            self.last_route_position
        } else {
            None
        };

        BridgeEvent::Telemetry {
            ts_ms: Utc::now().timestamp_millis(),
            ride_uuid: self.ride_uuid.clone(),
            workout_name: if self.state == WorkoutExecutionState::Idle {
                None
            } else {
                Some(self.meta.name.clone())
            },
            state: self.state,
            elapsed_s: self.elapsed_s,
            step_index: self.step_index,
            total_steps: self.steps.len(),
            step_label: cur_step.map(|s| s.label.clone()),
            step_elapsed_s: self.step_elapsed_s,
            step_remaining_s,
            mode,
            target_watts,
            target_grade_pct: target_grade,
            erg_bias_pct: self.erg_bias_pct,
            target_cadence_rpm: cur_step.and_then(|s| s.cadence_rpm),
            watts: raw.watts,
            watts_3s,
            cadence_rpm: raw.cadence_rpm,
            hr_bpm: raw.hr_bpm,
            speed_kph: telemetry_route.map_or(raw.speed_kph, |position| Some(position.speed_kph)),
            synthetic_route: telemetry_route.is_some(),
            lat_deg: telemetry_route.map(|position| position.lat_deg),
            lon_deg: telemetry_route.map(|position| position.lon_deg),
            elevation_m: telemetry_route.map(|position| position.elevation_m),
            distance_m: telemetry_route.map(|position| position.distance_m),
            grade_pct: telemetry_route.map(|position| position.grade_pct),
            text_cue: cur_step.and_then(|s| s.text_cue.clone()),
            sensors,
            pending_uploads: self.store.pending_upload_count().unwrap_or(0),
        }
    }

    pub fn with_synthetic_route(mut self, enabled: bool) -> Self {
        self.synthetic_route_enabled = enabled;
        self
    }

    pub fn recover_active_ride(
        &mut self,
        ride_uuid: &str,
        name: &str,
        started_at: &str,
        meta_json: Option<&str>,
        mut samples: Vec<TelemetrySample>,
    ) {
        let parsed = meta_json
            .and_then(|json| serde_json::from_str::<PersistedActiveWorkoutState>(json).ok());
        let fallback_steps = meta_json
            .and_then(|json| serde_json::from_str::<Vec<FlattenedStep>>(json).ok())
            .unwrap_or_default();
        let mut recovered = parsed.unwrap_or_default();

        if recovered.name.is_empty() {
            recovered.name = name.to_string();
        }
        if recovered.ftp_watts == 0 {
            recovered.ftp_watts = 250;
        }
        if recovered.steps.is_empty() {
            recovered.steps = fallback_steps;
        }
        if recovered.steps.is_empty() {
            recovered.steps = vec![FlattenedStep {
                step_index: 0,
                label: "Free Ride".to_string(),
                start_offset_s: 0,
                duration_s: 3600,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(150),
                watts_end: Some(150),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: None,
                text_cue: None,
                is_work_interval: false,
            }];
        }

        self.reset_session();
        self.ride_uuid = Some(ride_uuid.to_string());
        self.started_at = DateTime::parse_from_rfc3339(started_at)
            .ok()
            .map(|value| value.with_timezone(&Utc));
        self.meta = ActiveWorkoutMeta {
            workout_id: recovered.workout_id,
            planned_session_id: recovered.planned_session_id,
            name: recovered.name,
            ftp_watts: recovered.ftp_watts,
            lthr_bpm: recovered.lthr_bpm,
            hrmax_bpm: recovered.hrmax_bpm,
            weight_kg: recovered.weight_kg,
        };
        self.steps = recovered.steps;
        self.erg_bias_pct = recovered.erg_bias_pct.clamp(50, 150);
        self.manual_mode_override = recovered.manual_mode_override;
        self.manual_watts_override = recovered.manual_watts_override;
        self.manual_grade_override = recovered.manual_grade_override;
        self.manual_resistance_override = recovered.manual_resistance_override;
        self.session_route_active = recovered.session_route_active || recovered.route.is_some();
        self.route_sim_mode = recovered.route_sim_mode;
        self.route_trainer_difficulty_pct = recovered.route_trainer_difficulty_pct.clamp(10, 100);

        if let Some(route_payload) = recovered.route {
            match SyntheticRoute::from_points(
                route_payload.points.clone(),
                route_payload.loop_route,
            ) {
                Ok(built) => {
                    self.synthetic_route = built;
                    self.session_route_active = true;
                    self.loaded_route_payload = Some(route_payload);
                }
                Err(err) => {
                    tracing::warn!(error = %err, "Discarding invalid recovered synthetic route");
                    self.clear_session_route();
                }
            }
        }

        samples.sort_by_key(|sample| sample.t_s);
        let recovered_elapsed = samples.last().map_or(recovered.elapsed_s, |sample| {
            recovered.elapsed_s.max(sample.t_s.saturating_add(1))
        });
        self.elapsed_s = recovered_elapsed;
        self.samples = samples;

        if self.steps.is_empty() {
            self.step_index = 0;
            self.step_elapsed_s = 0;
        } else if self
            .steps
            .get(recovered.step_index)
            .is_some_and(|step| recovered.step_elapsed_s <= step.duration_s)
        {
            self.step_index = recovered.step_index;
            self.step_elapsed_s = recovered.step_elapsed_s;
        } else {
            let elapsed_in_workout = self.elapsed_s;
            let mut restored_index = 0usize;
            let mut restored_step_elapsed = 0u32;
            for (index, step) in self.steps.iter().enumerate() {
                if elapsed_in_workout < step.start_offset_s {
                    break;
                }
                if elapsed_in_workout < step.start_offset_s.saturating_add(step.duration_s) {
                    restored_index = index;
                    restored_step_elapsed = elapsed_in_workout.saturating_sub(step.start_offset_s);
                    break;
                }
                restored_index = index;
                restored_step_elapsed = step.duration_s;
            }
            self.step_index = restored_index;
            self.step_elapsed_s = restored_step_elapsed;
        }

        let route_distance = self
            .samples
            .iter()
            .rev()
            .find_map(|sample| sample.distance_m)
            .unwrap_or(recovered.synthetic_route_distance_m);
        if self.session_route_active {
            self.synthetic_route.restore_distance_m(route_distance);
        }

        self.watts_window_3s.clear();
        for sample in self.samples.iter().rev().take(3).rev() {
            if let Some(watts) = sample.watts {
                self.watts_window_3s.push_back(watts);
            }
        }
        self.state = WorkoutExecutionState::Paused;
    }

    fn persisted_active_workout_state(&self) -> PersistedActiveWorkoutState {
        PersistedActiveWorkoutState {
            workout_id: self.meta.workout_id.clone(),
            planned_session_id: self.meta.planned_session_id.clone(),
            name: self.meta.name.clone(),
            ftp_watts: self.meta.ftp_watts,
            lthr_bpm: self.meta.lthr_bpm,
            hrmax_bpm: self.meta.hrmax_bpm,
            weight_kg: self.meta.weight_kg,
            steps: self.steps.clone(),
            route: self.loaded_route_payload.clone(),
            erg_bias_pct: self.erg_bias_pct,
            step_index: self.step_index,
            step_elapsed_s: self.step_elapsed_s,
            elapsed_s: self.elapsed_s,
            manual_mode_override: self.manual_mode_override,
            manual_watts_override: self.manual_watts_override,
            manual_grade_override: self.manual_grade_override,
            manual_resistance_override: self.manual_resistance_override,
            session_route_active: self.session_route_active,
            route_sim_mode: self.route_sim_mode,
            route_trainer_difficulty_pct: self.route_trainer_difficulty_pct,
            synthetic_route_distance_m: self.synthetic_route.distance_m(),
        }
    }

    fn persist_recovery_state(&self) {
        let Some(ride_uuid) = &self.ride_uuid else {
            return;
        };
        match serde_json::to_string(&self.persisted_active_workout_state()) {
            Ok(meta_json) => {
                if let Err(err) = self.store.update_ride_metadata(ride_uuid, &meta_json) {
                    tracing::warn!(error = %err, ride_uuid = %ride_uuid, "Failed to persist active ride recovery metadata");
                }
            }
            Err(err) => {
                tracing::warn!(error = %err, ride_uuid = %ride_uuid, "Failed to serialize active ride recovery metadata");
            }
        }
    }

    pub fn state(&self) -> WorkoutExecutionState {
        self.state
    }

    pub fn elapsed_s(&self) -> u32 {
        self.elapsed_s
    }

    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    pub fn build_current_ride_summary(
        &self,
        name_override: Option<String>,
        rpe: Option<u8>,
        feel: Option<u8>,
        notes: Option<String>,
        upload_strava: Option<bool>,
    ) -> Option<RideUploadSummary> {
        let uuid = self.ride_uuid.clone()?;
        let started = self.started_at?;
        if self.samples.is_empty() && self.elapsed_s == 0 {
            return None;
        }
        let metrics = compute_ride_metrics(
            &self.samples,
            self.meta.ftp_watts,
            self.meta.lthr_bpm,
            self.meta.hrmax_bpm,
            self.meta.weight_kg,
            Some(&self.steps),
        );
        let (distance_m, elevation_gain_m, elevation_loss_m) =
            compute_sample_distance_and_elevation(&self.samples);
        let title = name_override
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(200).collect())
            .unwrap_or_else(|| self.meta.name.clone());

        Some(RideUploadSummary {
            ride_uuid: uuid,
            name: title,
            source: "indoor_bridge".to_string(),
            workout_id: self.meta.workout_id.clone(),
            planned_session_id: self.meta.planned_session_id.clone(),
            started_at: started.to_rfc3339(),
            ride_day: started.format("%Y-%m-%d").to_string(),
            duration_s: metrics.duration_s,
            elapsed_s: metrics.elapsed_s,
            work_kj: metrics.work_kj,
            distance_m,
            elevation_gain_m,
            elevation_loss_m,
            avg_power: metrics.avg_power,
            np_watts: metrics.np_watts,
            intensity_factor: metrics.intensity_factor,
            tss: metrics.tss,
            variability_index: metrics.variability_index,
            avg_hr: metrics.avg_hr,
            max_hr: metrics.max_hr,
            efficiency_factor: metrics.efficiency_factor,
            pw_hr_decoupling: metrics.pw_hr_decoupling,
            hrr_60s: metrics.hrr_60s,
            time_gt_90_hrmax_s: metrics.time_gt_90_hrmax_s,
            avg_cadence: metrics.avg_cadence,
            compliance_pct: metrics.compliance_pct,
            power_zones: metrics.power_zones,
            hr_zones: metrics.hr_zones,
            quality_flags: metrics.quality_flags,
            ftp_snapshot: self.meta.ftp_watts,
            lthr_snapshot: self.meta.lthr_bpm,
            hrmax_snapshot: self.meta.hrmax_bpm,
            weight_kg_snapshot: self.meta.weight_kg,
            rpe,
            feel,
            notes: notes.unwrap_or_default(),
            upload_strava,
            intervals: metrics.intervals,
            peaks: metrics.peaks,
        })
    }

    fn reset_session(&mut self) {
        self.ride_uuid = None;
        self.started_at = None;
        self.step_index = 0;
        self.step_elapsed_s = 0;
        self.elapsed_s = 0;
        self.erg_bias_pct = 100;
        self.manual_mode_override = None;
        self.manual_watts_override = None;
        self.manual_grade_override = None;
        self.manual_resistance_override = None;
        self.last_sent_mode = None;
        self.last_sent_watts = None;
        self.last_sent_grade = None;
        self.last_sent_resistance = None;
        self.erg_guard.reset();
        self.samples.clear();
        self.synthetic_route.reset();
        self.last_route_position = None;
    }

    fn current_step(&self) -> Option<&FlattenedStep> {
        self.steps.get(self.step_index)
    }

    fn step_remaining_s(&self) -> u32 {
        self.current_step().map_or(0, |step| {
            if step.duration_s == OPEN_ENDED_STEP_DURATION_S {
                0
            } else {
                step.duration_s.saturating_sub(self.step_elapsed_s)
            }
        })
    }

    fn move_to_step(&mut self, step_index: usize) {
        if self.steps.get(step_index).is_some() {
            self.step_index = step_index;
            self.step_elapsed_s = 0;
            self.manual_mode_override = None;
        }
    }

    fn compute_desired_target(&self) -> (WorkoutStepMode, Option<u16>, Option<f64>, Option<f64>) {
        if let Some(mode) = self.manual_mode_override {
            return match mode {
                WorkoutStepMode::Erg => {
                    let base = self.manual_watts_override.unwrap_or(150);
                    let biased = ((u32::from(base) * u32::from(self.erg_bias_pct)) / 100) as u16;
                    (WorkoutStepMode::Erg, Some(biased), None, None)
                }
                WorkoutStepMode::Slope => (
                    WorkoutStepMode::Slope,
                    None,
                    Some(self.manual_grade_override.unwrap_or(0.0)),
                    None,
                ),
                WorkoutStepMode::Resistance => (
                    WorkoutStepMode::Resistance,
                    None,
                    None,
                    Some(self.manual_resistance_override.unwrap_or(20.0)),
                ),
            };
        }

        let Some(step) = self.current_step() else {
            return (WorkoutStepMode::Erg, Some(120), None, None);
        };

        match step.mode {
            WorkoutStepMode::Erg => {
                let w_start = step.watts_start.unwrap_or(120);
                let w_end = step.watts_end.unwrap_or(w_start);
                let denom = step.duration_s.saturating_sub(1).max(1);
                let frac = if step.duration_s <= 1 {
                    0.0
                } else {
                    (f64::from(self.step_elapsed_s) / f64::from(denom)).clamp(0.0, 1.0)
                };
                let raw_w =
                    (f64::from(w_start) + (f64::from(w_end) - f64::from(w_start)) * frac).round();
                let biased = ((raw_w * f64::from(self.erg_bias_pct)) / 100.0).round() as u16;
                (WorkoutStepMode::Erg, Some(biased), None, None)
            }
            WorkoutStepMode::Slope => (
                WorkoutStepMode::Slope,
                None,
                Some(step.grade_pct.unwrap_or(0.0)),
                None,
            ),
            WorkoutStepMode::Resistance => (
                WorkoutStepMode::Resistance,
                None,
                None,
                Some(step.resistance_pct.unwrap_or(20.0)),
            ),
        }
    }

    async fn apply_trainer_command(
        &mut self,
        mode: WorkoutStepMode,
        watts: Option<u16>,
        grade: Option<f64>,
        resistance: Option<f64>,
    ) {
        match mode {
            WorkoutStepMode::Erg => {
                let target = watts.unwrap_or(100);
                if self.last_sent_mode != Some(WorkoutStepMode::Erg)
                    || self.last_sent_watts != Some(target)
                {
                    if let Err(err) = self.transport.set_erg_watts(target).await {
                        tracing::warn!(error = %err, "Failed to send ERG target to trainer");
                    } else {
                        self.last_sent_mode = Some(WorkoutStepMode::Erg);
                        self.last_sent_watts = Some(target);
                        self.last_sent_grade = None;
                        self.last_sent_resistance = None;
                    }
                }
            }
            WorkoutStepMode::Slope => {
                let g = grade.unwrap_or(0.0);
                if self.last_sent_mode != Some(WorkoutStepMode::Slope)
                    || self.last_sent_grade != Some(g)
                {
                    if let Err(err) = self.transport.set_slope_grade(g).await {
                        tracing::warn!(error = %err, "Failed to send slope grade to trainer");
                    } else {
                        self.last_sent_mode = Some(WorkoutStepMode::Slope);
                        self.last_sent_grade = Some(g);
                        self.last_sent_watts = None;
                        self.last_sent_resistance = None;
                    }
                }
            }
            WorkoutStepMode::Resistance => {
                let r = resistance.unwrap_or(20.0);
                if self.last_sent_mode != Some(WorkoutStepMode::Resistance)
                    || self.last_sent_resistance != Some(r)
                {
                    if let Err(err) = self.transport.set_resistance_pct(r).await {
                        tracing::warn!(error = %err, "Failed to send resistance pct to trainer");
                    } else {
                        self.last_sent_mode = Some(WorkoutStepMode::Resistance);
                        self.last_sent_resistance = Some(r);
                        self.last_sent_watts = None;
                        self.last_sent_grade = None;
                    }
                }
            }
        }
    }

    pub async fn handle_command(&mut self, cmd: BridgeCommand) -> Vec<BridgeEvent> {
        let mut events = Vec::new();
        match cmd {
            BridgeCommand::ScanSensors => {
                if let Err(err) = self.transport.scan_sensors().await {
                    events.push(BridgeEvent::Error {
                        code: "SCAN_FAILED".to_string(),
                        message: err.to_string(),
                    });
                }
            }
            BridgeCommand::StartHrvMeasurement { duration_s } => {
                if let Err(err) = self.transport.start_hrv_measurement(duration_s).await {
                    events.push(BridgeEvent::Error {
                        code: "HRV_START_FAILED".to_string(),
                        message: err.to_string(),
                    });
                } else {
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::CancelHrvMeasurement => {
                if let Err(err) = self.transport.cancel_hrv_measurement().await {
                    events.push(BridgeEvent::Error {
                        code: "HRV_CANCEL_FAILED".to_string(),
                        message: err.to_string(),
                    });
                } else {
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::StartLiveStreams { streams } => {
                if let Err(err) = self.transport.start_live_streams(&streams).await {
                    events.push(BridgeEvent::Error {
                        code: "LIVE_STREAM_START_FAILED".to_string(),
                        message: err.to_string(),
                    });
                } else {
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::StopLiveStreams { streams } => {
                if let Err(err) = self.transport.stop_live_streams(&streams).await {
                    events.push(BridgeEvent::Error {
                        code: "LIVE_STREAM_STOP_FAILED".to_string(),
                        message: err.to_string(),
                    });
                } else {
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::LoadWorkout {
                workout_id,
                planned_session_id,
                name,
                ftp_watts,
                lthr_bpm,
                hrmax_bpm,
                weight_kg,
                steps,
                route,
            } => {
                if matches!(
                    self.state,
                    WorkoutExecutionState::Running
                        | WorkoutExecutionState::Paused
                        | WorkoutExecutionState::AutoPaused
                        | WorkoutExecutionState::Completed
                ) {
                    events.push(self.session_state_event());
                    events.push(BridgeEvent::Error {
                        code: "WORKOUT_ACTIVE".to_string(),
                        message: "Save or discard the current ride before loading a new workout"
                            .to_string(),
                    });
                    return events;
                }
                let parsed_route = if let Some(payload) = route {
                    let route_copy = payload.clone();
                    match SyntheticRoute::from_points(payload.points, payload.loop_route) {
                        Ok(built) => Some((
                            built,
                            payload.sim_mode,
                            payload.trainer_difficulty_pct.clamp(10, 100),
                            route_copy,
                        )),
                        Err(err) => {
                            events.push(BridgeEvent::Error {
                                code: "INVALID_ROUTE".to_string(),
                                message: err.to_string(),
                            });
                            return events;
                        }
                    }
                } else {
                    None
                };

                self.reset_session();
                if let Some((built, sim_mode, difficulty, route_copy)) = parsed_route {
                    self.synthetic_route = built;
                    self.session_route_active = true;
                    self.route_sim_mode = sim_mode;
                    self.route_trainer_difficulty_pct = difficulty;
                    self.loaded_route_payload = Some(route_copy);
                } else {
                    self.clear_session_route();
                }
                self.meta = ActiveWorkoutMeta {
                    workout_id,
                    planned_session_id,
                    name,
                    ftp_watts,
                    lthr_bpm,
                    hrmax_bpm,
                    weight_kg,
                };
                self.steps = steps;
                self.state = WorkoutExecutionState::Armed;
                events.push(self.session_state_event());
            }
            BridgeCommand::LoadRoute {
                name,
                ftp_watts,
                lthr_bpm,
                hrmax_bpm,
                weight_kg,
                route,
            } => {
                if matches!(
                    self.state,
                    WorkoutExecutionState::Running
                        | WorkoutExecutionState::Paused
                        | WorkoutExecutionState::AutoPaused
                        | WorkoutExecutionState::Completed
                ) {
                    events.push(self.session_state_event());
                    events.push(BridgeEvent::Error {
                        code: "WORKOUT_ACTIVE".to_string(),
                        message: "Save or discard the current ride before loading a route"
                            .to_string(),
                    });
                    return events;
                }
                let route_copy = route.clone();
                let built = match SyntheticRoute::from_points(route.points, route.loop_route) {
                    Ok(built) => built,
                    Err(err) => {
                        events.push(BridgeEvent::Error {
                            code: "INVALID_ROUTE".to_string(),
                            message: err.to_string(),
                        });
                        return events;
                    }
                };
                self.reset_session();
                self.synthetic_route = built;
                self.session_route_active = true;
                self.route_sim_mode = route.sim_mode;
                self.route_trainer_difficulty_pct = route.trainer_difficulty_pct.clamp(10, 100);
                self.loaded_route_payload = Some(route_copy);
                self.meta = ActiveWorkoutMeta {
                    workout_id: None,
                    planned_session_id: None,
                    name,
                    ftp_watts,
                    lthr_bpm,
                    hrmax_bpm,
                    weight_kg,
                };
                let step = if route.sim_mode {
                    FlattenedStep {
                        step_index: 0,
                        label: format!("SIM: {}", route.name),
                        start_offset_s: 0,
                        duration_s: OPEN_ENDED_STEP_DURATION_S,
                        mode: WorkoutStepMode::Slope,
                        watts_start: None,
                        watts_end: None,
                        grade_pct: Some(0.0),
                        resistance_pct: None,
                        cadence_rpm: None,
                        text_cue: None,
                        is_work_interval: false,
                    }
                } else {
                    let endurance_w = ((u32::from(ftp_watts) * 65) / 100) as u16;
                    FlattenedStep {
                        step_index: 0,
                        label: format!("Route: {}", route.name),
                        start_offset_s: 0,
                        duration_s: OPEN_ENDED_STEP_DURATION_S,
                        mode: WorkoutStepMode::Erg,
                        watts_start: Some(endurance_w),
                        watts_end: Some(endurance_w),
                        grade_pct: None,
                        resistance_pct: None,
                        cadence_rpm: None,
                        text_cue: None,
                        is_work_interval: false,
                    }
                };
                self.steps = vec![step];
                self.state = WorkoutExecutionState::Armed;
                events.push(self.session_state_event());
            }
            BridgeCommand::Start => {
                if self.state == WorkoutExecutionState::Completed {
                    events.push(BridgeEvent::Error {
                        code: "RIDE_UNSAVED".to_string(),
                        message: "Save or discard the completed ride before starting a new workout"
                            .to_string(),
                    });
                    return events;
                }
                if matches!(
                    self.state,
                    WorkoutExecutionState::Idle | WorkoutExecutionState::Armed
                ) {
                    if self.steps.is_empty() {
                        self.steps = vec![FlattenedStep {
                            step_index: 0,
                            label: "Free Ride".to_string(),
                            start_offset_s: 0,
                            duration_s: 3600,
                            mode: WorkoutStepMode::Erg,
                            watts_start: Some(150),
                            watts_end: Some(150),
                            grade_pct: None,
                            resistance_pct: None,
                            cadence_rpm: None,
                            text_cue: None,
                            is_work_interval: false,
                        }];
                    }
                    self.reset_session();
                    let uuid = Uuid::new_v4().to_string();
                    let now = Utc::now();
                    let started_str = now.to_rfc3339();
                    let meta_json = serde_json::to_string(&PersistedActiveWorkoutState {
                        workout_id: self.meta.workout_id.clone(),
                        planned_session_id: self.meta.planned_session_id.clone(),
                        name: self.meta.name.clone(),
                        ftp_watts: self.meta.ftp_watts,
                        lthr_bpm: self.meta.lthr_bpm,
                        hrmax_bpm: self.meta.hrmax_bpm,
                        weight_kg: self.meta.weight_kg,
                        steps: self.steps.clone(),
                        route: self.loaded_route_payload.clone(),
                        erg_bias_pct: self.erg_bias_pct,
                        step_index: self.step_index,
                        step_elapsed_s: self.step_elapsed_s,
                        elapsed_s: self.elapsed_s,
                        manual_mode_override: self.manual_mode_override,
                        manual_watts_override: self.manual_watts_override,
                        manual_grade_override: self.manual_grade_override,
                        manual_resistance_override: self.manual_resistance_override,
                        session_route_active: self.session_route_active,
                        route_sim_mode: self.route_sim_mode,
                        route_trainer_difficulty_pct: self.route_trainer_difficulty_pct,
                        synthetic_route_distance_m: self.synthetic_route.distance_m(),
                    })
                    .unwrap_or_else(|_| "{}".to_string());
                    if let Err(err) =
                        self.store
                            .begin_ride(&uuid, &self.meta.name, &started_str, &meta_json)
                    {
                        events.push(BridgeEvent::Error {
                            code: "STORAGE_ERROR".to_string(),
                            message: err.to_string(),
                        });
                        return events;
                    }
                    self.ride_uuid = Some(uuid);
                    self.started_at = Some(now);
                    self.state = WorkoutExecutionState::Running;
                    events.push(self.session_state_event());
                }
            }
            BridgeCommand::Pause => {
                if matches!(
                    self.state,
                    WorkoutExecutionState::Running | WorkoutExecutionState::AutoPaused
                ) {
                    self.state = WorkoutExecutionState::Paused;
                    let recovery = ((u32::from(self.meta.ftp_watts) * 45) / 100) as u16;
                    self.apply_trainer_command(
                        WorkoutStepMode::Erg,
                        Some(recovery.min(110)),
                        None,
                        None,
                    )
                    .await;
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::Resume => {
                if matches!(
                    self.state,
                    WorkoutExecutionState::Paused | WorkoutExecutionState::AutoPaused
                ) {
                    self.erg_guard.reset();
                    self.state = WorkoutExecutionState::Running;
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::SkipStep => {
                if self.step_index + 1 < self.steps.len() {
                    let next_index = self.step_index + 1;
                    self.move_to_step(next_index);
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::PrevStep => {
                if self.step_elapsed_s <= 5 && self.step_index > 0 {
                    self.move_to_step(self.step_index - 1);
                } else {
                    self.move_to_step(self.step_index);
                }
                events.push(self.snapshot_telemetry_event().await);
            }
            BridgeCommand::ExtendStep { seconds } => {
                if self.state == WorkoutExecutionState::Completed && seconds > 0 {
                    if let Some(last) = self.steps.last_mut() {
                        last.duration_s = last.duration_s.saturating_add(seconds as u32);
                        self.state = WorkoutExecutionState::Running;
                        self.erg_guard.reset();
                        events.push(self.session_state_event());
                        events.push(self.snapshot_telemetry_event().await);
                    }
                } else if let Some(step) = self.steps.get_mut(self.step_index)
                    && step.duration_s != OPEN_ENDED_STEP_DURATION_S
                {
                    let min_dur = i64::from(self.step_elapsed_s) + 5;
                    let max_dur = i64::from(OPEN_ENDED_STEP_DURATION_S - 1);
                    let updated = (i64::from(step.duration_s) + i64::from(seconds))
                        .clamp(min_dur, max_dur) as u32;
                    step.duration_s = updated;
                    let mut next_offset = step.start_offset_s.saturating_add(step.duration_s);
                    for later in self.steps.iter_mut().skip(self.step_index + 1) {
                        later.start_offset_s = next_offset;
                        next_offset = next_offset.saturating_add(later.duration_s);
                    }
                    events.push(self.session_state_event());
                    events.push(self.snapshot_telemetry_event().await);
                }
            }
            BridgeCommand::SetErgBias { bias_pct } => {
                self.erg_bias_pct = bias_pct.clamp(50, 150);
                events.push(self.snapshot_telemetry_event().await);
            }
            BridgeCommand::SetManualTarget {
                mode,
                watts,
                grade_pct,
                resistance_pct,
            } => {
                self.manual_mode_override = Some(mode);
                self.manual_watts_override = watts;
                self.manual_grade_override = grade_pct;
                self.manual_resistance_override = resistance_pct;
            }
            BridgeCommand::ClearManualTarget => {
                self.manual_mode_override = None;
                self.manual_watts_override = None;
                self.manual_grade_override = None;
                self.manual_resistance_override = None;
            }
            BridgeCommand::SetRouteMode {
                sim_mode,
                trainer_difficulty_pct,
            } => {
                self.route_sim_mode = sim_mode;
                if let Some(diff) = trainer_difficulty_pct {
                    self.route_trainer_difficulty_pct = diff.clamp(10, 100);
                }
                self.manual_mode_override = None;
                self.manual_watts_override = None;
                self.manual_grade_override = None;
                self.manual_resistance_override = None;
                if let Some(ref mut payload) = self.loaded_route_payload {
                    payload.sim_mode = sim_mode;
                    payload.trainer_difficulty_pct = self.route_trainer_difficulty_pct;
                }
                if self.steps.len() == 1
                    && let Some(step) = self.steps.first_mut()
                    && (step.label.starts_with("SIM: ") || step.label.starts_with("Route: "))
                {
                    let route_name = step
                        .label
                        .strip_prefix("SIM: ")
                        .or_else(|| step.label.strip_prefix("Route: "))
                        .unwrap_or(&self.meta.name)
                        .to_owned();
                    if sim_mode {
                        step.label = format!("SIM: {route_name}");
                        step.mode = WorkoutStepMode::Slope;
                        step.watts_start = None;
                        step.watts_end = None;
                        step.grade_pct = Some(0.0);
                    } else {
                        let endurance_w = ((u32::from(self.meta.ftp_watts) * 65) / 100) as u16;
                        step.label = format!("Route: {route_name}");
                        step.mode = WorkoutStepMode::Erg;
                        step.watts_start = Some(endurance_w);
                        step.watts_end = Some(endurance_w);
                        step.grade_pct = None;
                    }
                }
                events.push(self.session_state_event());
            }
            BridgeCommand::RequestRideSummary => {
                if let Some(summary) = self.build_current_ride_summary(None, None, None, None, None)
                {
                    events.push(BridgeEvent::RideSummaryPreview {
                        summary: Box::new(summary),
                        sample_count: self.samples.len(),
                    });
                } else {
                    events.push(BridgeEvent::Error {
                        code: "NO_ACTIVE_RIDE".to_string(),
                        message: "No active ride data to summarize".to_string(),
                    });
                }
            }
            BridgeCommand::RetryUploads => {
                let _ = self.store.reset_retry_timers();
                self.upload_notify.notify_one();
            }
            BridgeCommand::StopAndSave {
                name,
                rpe,
                feel,
                notes,
                upload_strava,
            } => {
                let Some(summary) =
                    self.build_current_ride_summary(name, rpe, feel, notes, upload_strava)
                else {
                    events.push(BridgeEvent::Error {
                        code: "NO_ACTIVE_RIDE".to_string(),
                        message: "No active ride data to save".to_string(),
                    });
                    return events;
                };
                if let Some(started) = self.started_at {
                    let metrics = compute_ride_metrics(
                        &self.samples,
                        self.meta.ftp_watts,
                        self.meta.lthr_bpm,
                        self.meta.hrmax_bpm,
                        self.meta.weight_kg,
                        Some(&self.steps),
                    );
                    let fit_bytes = encode_cycling_fit(started, &self.samples, &metrics);
                    let fit_len = fit_bytes.len();
                    let uuid = summary.ride_uuid.clone();

                    match serde_json::to_string(&summary) {
                        Ok(summary_json) => {
                            let now_unix = Utc::now().timestamp();
                            if let Err(err) = self.store.finish_and_queue_upload(
                                &uuid,
                                &summary_json,
                                &fit_bytes,
                                now_unix,
                            ) {
                                events.push(BridgeEvent::Error {
                                    code: "SAVE_FAILED".to_string(),
                                    message: err.to_string(),
                                });
                                return events;
                            } else {
                                self.upload_notify.notify_one();
                                events.push(BridgeEvent::RideSaved {
                                    ride_uuid: uuid,
                                    upload_status: UploadStatus::Queued,
                                    fit_bytes: fit_len,
                                });
                            }
                        }
                        Err(err) => {
                            events.push(BridgeEvent::Error {
                                code: "SERIALIZE_FAILED".to_string(),
                                message: err.to_string(),
                            });
                            return events;
                        }
                    }
                }
                self.reset_session();
                self.clear_session_route();
                self.steps.clear();
                self.meta = ActiveWorkoutMeta::default();
                self.state = WorkoutExecutionState::Idle;
                events.push(self.session_state_event());
            }
            BridgeCommand::Discard => {
                if let Some(uuid) = &self.ride_uuid {
                    let _ = self.store.discard_ride(uuid);
                }
                self.reset_session();
                self.clear_session_route();
                self.steps.clear();
                self.meta = ActiveWorkoutMeta::default();
                self.state = WorkoutExecutionState::Idle;
                events.push(self.session_state_event());
            }
            BridgeCommand::InjectMockFault {
                cadence_zero_seconds,
            } => {
                if let Err(err) = self
                    .transport
                    .inject_fault_cadence_zero(cadence_zero_seconds)
                    .await
                {
                    events.push(BridgeEvent::Error {
                        code: "FAULT_INJECT_FAILED".to_string(),
                        message: err.to_string(),
                    });
                }
            }
        }
        self.persist_recovery_state();
        events
    }

    pub async fn tick_one_second(&mut self) -> BridgeEvent {
        self.transport.advance_simulated_second().await;
        let (raw, sensors) = self.transport.read_sample().await;
        let mut route_position: Option<SyntheticRoutePosition> = None;

        if let Some(w) = raw.watts {
            if self.watts_window_3s.len() == 3 {
                self.watts_window_3s.pop_front();
            }
            self.watts_window_3s.push_back(w);
        }
        let watts_3s = if self.watts_window_3s.is_empty() {
            None
        } else {
            let sum: u32 = self.watts_window_3s.iter().map(|w| u32::from(*w)).sum();
            Some((sum as f64 / self.watts_window_3s.len() as f64).round() as u16)
        };

        let (mut mode, mut target_watts, mut target_grade, mut target_res) =
            self.compute_desired_target();
        let route_active = self.route_active();

        if route_active && self.route_sim_mode && self.manual_mode_override.is_none() {
            let current_grade = self
                .synthetic_route
                .position_at(self.synthetic_route.distance_m())
                .grade_pct;
            let scaled = (current_grade * f64::from(self.route_trainer_difficulty_pct) / 100.0)
                .clamp(-10.0, 20.0);
            let quantized = (scaled * 10.0).round() / 10.0;
            mode = WorkoutStepMode::Slope;
            target_watts = None;
            target_grade = Some(quantized);
            target_res = None;
        }

        if matches!(
            self.state,
            WorkoutExecutionState::Running | WorkoutExecutionState::AutoPaused
        ) {
            if mode == WorkoutStepMode::Erg {
                let desired = target_watts.unwrap_or(120);
                match self.erg_guard.update_with_power(
                    mode,
                    self.elapsed_s,
                    desired,
                    raw.cadence_rpm,
                    raw.watts,
                ) {
                    ErgGuardOutcome::Normal { effective_watts } => {
                        target_watts = Some(effective_watts);
                        self.state = WorkoutExecutionState::Running;
                    }
                    ErgGuardOutcome::EnterAutoPause { recovery_watts }
                    | ErgGuardOutcome::StayAutoPaused { recovery_watts } => {
                        target_watts = Some(recovery_watts);
                        self.state = WorkoutExecutionState::AutoPaused;
                    }
                    ErgGuardOutcome::ResumedWithRamp { effective_watts } => {
                        target_watts = Some(effective_watts);
                        self.state = WorkoutExecutionState::Running;
                    }
                }
            } else {
                self.erg_guard.update_with_power(
                    mode,
                    self.elapsed_s,
                    0,
                    raw.cadence_rpm,
                    raw.watts,
                );
                self.state = WorkoutExecutionState::Running;
            }

            self.apply_trainer_command(mode, target_watts, target_grade, target_res)
                .await;

            if self.state == WorkoutExecutionState::Running {
                let sample = if route_active {
                    let rider_weight_kg = self.meta.weight_kg.unwrap_or(75.0);
                    let grade_override =
                        if self.manual_mode_override == Some(WorkoutStepMode::Slope) {
                            self.manual_grade_override
                        } else {
                            None
                        };
                    let position = self.synthetic_route.advance_one_second_with_grade_override(
                        raw.watts,
                        rider_weight_kg,
                        grade_override,
                    );
                    self.last_route_position = Some(position);
                    route_position = Some(position);
                    TelemetrySample {
                        t_s: self.elapsed_s,
                        watts: raw.watts,
                        hr_bpm: raw.hr_bpm,
                        cadence_rpm: raw.cadence_rpm,
                        speed_kph: Some(position.speed_kph),
                        target_watts,
                        step_index: Some(self.step_index),
                        erg_bias_pct: Some(self.erg_bias_pct),
                        synthetic_route: true,
                        lat_deg: Some(position.lat_deg),
                        lon_deg: Some(position.lon_deg),
                        elevation_m: Some(position.elevation_m),
                        distance_m: Some(position.distance_m),
                        grade_pct: Some(position.grade_pct),
                    }
                } else {
                    TelemetrySample {
                        t_s: self.elapsed_s,
                        watts: raw.watts,
                        hr_bpm: raw.hr_bpm,
                        cadence_rpm: raw.cadence_rpm,
                        speed_kph: raw.speed_kph,
                        target_watts,
                        step_index: Some(self.step_index),
                        erg_bias_pct: Some(self.erg_bias_pct),
                        synthetic_route: false,
                        lat_deg: None,
                        lon_deg: None,
                        elevation_m: None,
                        distance_m: None,
                        grade_pct: None,
                    }
                };
                if let Some(uuid) = &self.ride_uuid
                    && let Err(err) = self.store.append_sample(uuid, &sample)
                {
                    tracing::warn!(error = %err, "Failed to persist 1Hz sample to SQLite");
                }
                self.samples.push(sample);
                self.elapsed_s += 1;
                self.step_elapsed_s += 1;

                if let Some(cur) = self.steps.get(self.step_index)
                    && self.step_elapsed_s >= cur.duration_s
                {
                    let open_ended_route =
                        route_active && cur.duration_s == OPEN_ENDED_STEP_DURATION_S;
                    if !open_ended_route && self.step_index + 1 < self.steps.len() {
                        self.step_index += 1;
                        self.step_elapsed_s = 0;
                        self.manual_mode_override = None;
                    } else if !open_ended_route {
                        self.state = WorkoutExecutionState::Completed;
                        let cooldown_w = ((u32::from(self.meta.ftp_watts) * 45) / 100) as u16;
                        mode = WorkoutStepMode::Erg;
                        target_watts = Some(cooldown_w.min(120));
                        self.apply_trainer_command(mode, target_watts, None, None)
                            .await;
                    }
                }
            }
        }

        let cur_step = self.steps.get(self.step_index);
        let step_remaining = cur_step.map_or(0, |s| {
            if s.duration_s == OPEN_ENDED_STEP_DURATION_S {
                0
            } else {
                s.duration_s.saturating_sub(self.step_elapsed_s)
            }
        });
        let pending_uploads = self.store.pending_upload_count().unwrap_or(0);

        let telemetry_route = if route_active {
            route_position.or(self.last_route_position)
        } else {
            None
        };

        self.persist_recovery_state();

        BridgeEvent::Telemetry {
            ts_ms: Utc::now().timestamp_millis(),
            ride_uuid: self.ride_uuid.clone(),
            workout_name: if self.state == WorkoutExecutionState::Idle {
                None
            } else {
                Some(self.meta.name.clone())
            },
            state: self.state,
            elapsed_s: self.elapsed_s,
            step_index: self.step_index,
            total_steps: self.steps.len(),
            step_label: cur_step.map(|s| s.label.clone()),
            step_elapsed_s: self.step_elapsed_s,
            step_remaining_s: step_remaining,
            mode,
            target_watts,
            target_grade_pct: target_grade,
            erg_bias_pct: self.erg_bias_pct,
            target_cadence_rpm: cur_step.and_then(|s| s.cadence_rpm),
            watts: raw.watts,
            watts_3s,
            cadence_rpm: raw.cadence_rpm,
            hr_bpm: raw.hr_bpm,
            speed_kph: telemetry_route.map_or(raw.speed_kph, |position| Some(position.speed_kph)),
            synthetic_route: telemetry_route.is_some(),
            lat_deg: telemetry_route.map(|position| position.lat_deg),
            lon_deg: telemetry_route.map(|position| position.lon_deg),
            elevation_m: telemetry_route.map(|position| position.elevation_m),
            distance_m: telemetry_route.map(|position| position.distance_m),
            grade_pct: telemetry_route.map(|position| position.grade_pct),
            text_cue: cur_step.and_then(|s| s.text_cue.clone()),
            sensors,
            pending_uploads,
        }
    }
}

fn compute_sample_distance_and_elevation(
    samples: &[TelemetrySample],
) -> (Option<f64>, Option<f64>, Option<f64>) {
    let mut cumulative_distance_m = 0.0_f64;
    let mut synthetic_distance_m: Option<f64> = None;
    let mut prev_elevation_m: Option<f64> = None;
    let mut total_ascent_m = 0.0_f64;
    let mut total_descent_m = 0.0_f64;
    let mut saw_elevation = false;

    for sample in samples {
        if sample.synthetic_route {
            if let Some(d) = sample.distance_m.filter(|d| d.is_finite() && *d >= 0.0) {
                synthetic_distance_m = Some(d);
            }
        } else if let Some(speed_kph) = sample.speed_kph.filter(|k| k.is_finite() && *k > 0.0) {
            cumulative_distance_m += speed_kph / 3.6;
        }
        if let Some(elev) = sample.elevation_m.filter(|e| e.is_finite()) {
            saw_elevation = true;
            if let Some(prev) = prev_elevation_m {
                let delta = elev - prev;
                if delta > 0.0 {
                    total_ascent_m += delta;
                } else if delta < 0.0 {
                    total_descent_m += -delta;
                }
            }
            prev_elevation_m = Some(elev);
        }
    }

    let distance_m = synthetic_distance_m
        .or_else(|| (cumulative_distance_m > 0.0).then_some(cumulative_distance_m))
        .map(|d| (d * 10.0).round() / 10.0);
    let gain_m = saw_elevation.then(|| (total_ascent_m * 10.0).round() / 10.0);
    let loss_m = saw_elevation.then(|| (total_descent_m * 10.0).round() / 10.0);
    (distance_m, gain_m, loss_m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::RoutePoint;
    use crate::transport::mock::MockTransport;

    fn sample_steps() -> Vec<FlattenedStep> {
        vec![
            FlattenedStep {
                step_index: 0,
                label: "Warmup".to_string(),
                start_offset_s: 0,
                duration_s: 20,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(150),
                watts_end: Some(250),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: Some(90),
                text_cue: Some("Warm up".to_string()),
                is_work_interval: false,
            },
            FlattenedStep {
                step_index: 1,
                label: "Threshold".to_string(),
                start_offset_s: 20,
                duration_s: 15,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(260),
                watts_end: Some(260),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: Some(90),
                text_cue: None,
                is_work_interval: true,
            },
        ]
    }

    #[tokio::test]
    async fn pause_prev_resume_updates_step_telemetry_synchronously() {
        let transport = Arc::new(MockTransport::new());
        let store = match SqliteStore::open_in_memory() {
            Ok(store) => store,
            Err(error) => panic!("failed to open in-memory SQLite: {error}"),
        };
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify);

        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: Some("w-prev".to_string()),
                planned_session_id: None,
                name: "Prev Regression".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: None,
                steps: sample_steps(),
                route: None,
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;

        for _ in 0..21 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.step_index, 1);
        assert_eq!(engine.step_elapsed_s, 1);

        engine.handle_command(BridgeCommand::Pause).await;
        let prev_events = engine.handle_command(BridgeCommand::PrevStep).await;
        assert_eq!(engine.step_index, 0);
        assert_eq!(engine.step_elapsed_s, 0);

        let resume_events = engine.handle_command(BridgeCommand::Resume).await;
        assert!(resume_events.iter().any(|event| matches!(
            event,
            BridgeEvent::Telemetry {
                step_index: 0,
                step_elapsed_s: 0,
                step_remaining_s: 20,
                ..
            }
        )));

        let event = engine.tick_one_second().await;
        if let BridgeEvent::Telemetry {
            step_index,
            step_elapsed_s,
            step_remaining_s,
            ..
        } = event
        {
            assert_eq!(step_index, 0);
            assert_eq!(step_elapsed_s, 1);
            assert_eq!(step_remaining_s, 19);
        } else {
            panic!("expected telemetry event");
        }
        assert!(prev_events.iter().any(|event| matches!(
            event,
            BridgeEvent::Telemetry {
                step_index: 0,
                step_elapsed_s: 0,
                step_remaining_s: 20,
                ..
            }
        )));
    }

    #[tokio::test]
    async fn saves_started_route_with_no_connected_sensors() -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify);
        let route = RoutePayload {
            name: "No Sensor Route".to_string(),
            points: vec![
                RoutePoint {
                    lat_deg: 45.50884,
                    lon_deg: -73.58781,
                    elevation_m: 30.0,
                },
                RoutePoint {
                    lat_deg: 45.50984,
                    lon_deg: -73.58881,
                    elevation_m: 31.0,
                },
            ],
            loop_route: true,
            sim_mode: true,
            trainer_difficulty_pct: 100,
        };

        let load_events = engine
            .handle_command(BridgeCommand::LoadRoute {
                name: "No Sensor Route".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: None,
                route,
            })
            .await;
        assert!(matches!(load_events[0], BridgeEvent::SessionState { .. }));
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);

        engine.handle_command(BridgeCommand::Start).await;
        for _ in 0..4 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.elapsed_s(), 4);

        let save_events = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: None,
                notes: None,
                upload_strava: None,
            })
            .await;
        assert!(
            save_events
                .iter()
                .any(|event| matches!(event, BridgeEvent::RideSaved { .. }))
        );
        assert_eq!(engine.state(), WorkoutExecutionState::Idle);
        Ok(())
    }

    #[tokio::test]
    async fn workout_engine_executes_erg_guard_and_saves_fit_to_upload_queue() -> anyhow::Result<()>
    {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store.clone(), notify);

        let load_events = engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: Some("w-1".to_string()),
                planned_session_id: None,
                name: "Test Ride".to_string(),
                ftp_watts: 260,
                lthr_bpm: Some(172),
                hrmax_bpm: Some(190),
                weight_kg: Some(72.0),
                steps: sample_steps(),
                route: None,
            })
            .await;
        assert_eq!(load_events.len(), 1);
        assert!(matches!(load_events[0], BridgeEvent::SessionState { .. }));
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);

        engine.handle_command(BridgeCommand::Start).await;
        assert_eq!(engine.state(), WorkoutExecutionState::Running);

        // Run 5 normal seconds (default mode keeps synthetic route disabled)
        for _ in 0..5 {
            let event = engine.tick_one_second().await;
            if let BridgeEvent::Telemetry {
                synthetic_route,
                lat_deg,
                lon_deg,
                elevation_m,
                distance_m,
                grade_pct,
                target_cadence_rpm,
                ..
            } = event
            {
                assert!(!synthetic_route);
                assert!(lat_deg.is_none());
                assert!(lon_deg.is_none());
                assert!(elevation_m.is_none());
                assert!(distance_m.is_none());
                assert!(grade_pct.is_none());
                assert_eq!(target_cadence_rpm, Some(90));
            } else {
                anyhow::bail!("expected telemetry event");
            }
        }
        assert_eq!(engine.elapsed_s(), 5);

        // Inject 4 seconds of zero cadence -> triggers AutoPaused, then recovers
        engine
            .handle_command(BridgeCommand::InjectMockFault {
                cadence_zero_seconds: 4,
            })
            .await;

        let mut saw_auto_pause = false;
        for _ in 0..10 {
            let ev = engine.tick_one_second().await;
            if let BridgeEvent::Telemetry { state, .. } = ev
                && state == WorkoutExecutionState::AutoPaused
            {
                saw_auto_pause = true;
            }
        }
        assert!(saw_auto_pause);
        assert_eq!(engine.state(), WorkoutExecutionState::Running);

        // Run remaining ticks to completion
        for _ in 0..30 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.state(), WorkoutExecutionState::Completed);

        let save_events = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: Some(4),
                notes: Some("Clean recovery".to_string()),
                upload_strava: None,
            })
            .await;
        assert_eq!(save_events.len(), 2);
        assert!(matches!(save_events[0], BridgeEvent::RideSaved { .. }));
        assert!(matches!(
            save_events[1],
            BridgeEvent::SessionState {
                workout_name: None,
                ..
            }
        ));
        assert_eq!(store.pending_upload_count()?, 1);
        Ok(())
    }

    #[tokio::test]
    async fn recovers_crashed_ride_as_paused_with_saved_samples() -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store.clone(), notify);
        let steps = sample_steps();
        let meta_json = serde_json::to_string(&PersistedActiveWorkoutState {
            workout_id: Some("w-recovery".to_string()),
            planned_session_id: None,
            name: "Recovered Ride".to_string(),
            ftp_watts: 260,
            lthr_bpm: Some(172),
            hrmax_bpm: Some(190),
            weight_kg: Some(72.0),
            steps: steps.clone(),
            route: None,
            erg_bias_pct: 95,
            step_index: 1,
            step_elapsed_s: 7,
            elapsed_s: 27,
            manual_mode_override: None,
            manual_watts_override: None,
            manual_grade_override: None,
            manual_resistance_override: None,
            session_route_active: false,
            route_sim_mode: false,
            route_trainer_difficulty_pct: 100,
            synthetic_route_distance_m: 0.0,
        })?;
        let samples = vec![TelemetrySample {
            t_s: 26,
            watts: Some(260),
            hr_bpm: Some(160),
            cadence_rpm: Some(88),
            speed_kph: Some(36.0),
            target_watts: Some(260),
            step_index: Some(1),
            erg_bias_pct: Some(95),
            synthetic_route: false,
            lat_deg: None,
            lon_deg: None,
            elevation_m: None,
            distance_m: None,
            grade_pct: None,
        }];
        store.begin_ride(
            "uuid-recovery",
            "Recovered Ride",
            "2026-11-27T12:00:00Z",
            &meta_json,
        )?;
        store.update_ride_metadata("uuid-recovery", &meta_json)?;
        store.append_sample("uuid-recovery", &samples[0])?;

        engine.recover_active_ride(
            "uuid-recovery",
            "Recovered Ride",
            "2026-11-27T12:00:00Z",
            Some(&meta_json),
            samples,
        );

        assert_eq!(engine.state(), WorkoutExecutionState::Paused);
        assert_eq!(engine.elapsed_s(), 27);
        assert_eq!(engine.ride_uuid.as_deref(), Some("uuid-recovery"));
        assert_eq!(engine.step_index, 1);
        assert_eq!(engine.step_elapsed_s, 7);
        assert_eq!(engine.samples.len(), 1);

        engine.handle_command(BridgeCommand::Resume).await;
        assert_eq!(engine.state(), WorkoutExecutionState::Running);
        engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: Some(4),
                notes: None,
                upload_strava: None,
            })
            .await;

        assert_eq!(store.pending_upload_count()?, 1);
        Ok(())
    }

    #[tokio::test]
    async fn opt_in_synthetic_route_uses_measured_power_and_persists_across_pause()
    -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify).with_synthetic_route(true);

        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: Some("w-route".to_string()),
                planned_session_id: None,
                name: "Virtual Route Ride".to_string(),
                ftp_watts: 260,
                lthr_bpm: Some(172),
                hrmax_bpm: Some(190),
                weight_kg: Some(72.0),
                steps: sample_steps(),
                route: None,
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;

        let mut last_distance = 0.0;
        for _ in 0..3 {
            let event = engine.tick_one_second().await;
            if let BridgeEvent::Telemetry {
                synthetic_route,
                lat_deg,
                lon_deg,
                elevation_m,
                distance_m,
                grade_pct,
                ..
            } = event
            {
                assert!(synthetic_route);
                assert!(lat_deg.is_some());
                assert!(lon_deg.is_some());
                assert!(elevation_m.is_some());
                let dist = distance_m.ok_or_else(|| anyhow::anyhow!("missing distance"))?;
                assert!(dist > last_distance);
                last_distance = dist;
                assert!(grade_pct.is_some());
            } else {
                anyhow::bail!("expected synthetic route telemetry");
            }
        }

        // Pausing keeps the last known route position instead of blanking out telemetry
        engine.handle_command(BridgeCommand::Pause).await;
        let paused_ev = engine.tick_one_second().await;
        if let BridgeEvent::Telemetry {
            synthetic_route,
            distance_m,
            ..
        } = paused_ev
        {
            assert!(synthetic_route);
            assert_eq!(distance_m, Some(last_distance));
        } else {
            anyhow::bail!("expected paused telemetry event");
        }
        Ok(())
    }

    #[tokio::test]
    async fn load_route_sim_mode_dispatches_difficulty_scaled_grade_and_records_gps()
    -> anyhow::Result<()> {
        use crate::protocol::{RoutePayload, RoutePoint};

        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        // Synthetic route disabled globally — explicitly loading a route activates it per-session
        let mut engine = WorkoutEngine::new(transport.clone(), store, notify);

        // ~111m horizontal segment rising 8.89m -> ~8.0% climb
        let climb_points = vec![
            RoutePoint {
                lat_deg: 45.0,
                lon_deg: 6.0,
                elevation_m: 1000.0,
            },
            RoutePoint {
                lat_deg: 45.001,
                lon_deg: 6.0,
                elevation_m: 1008.89,
            },
            RoutePoint {
                lat_deg: 45.002,
                lon_deg: 6.0,
                elevation_m: 1017.78,
            },
        ];

        let load_events = engine
            .handle_command(BridgeCommand::LoadRoute {
                name: "Alpine Climb".to_string(),
                ftp_watts: 260,
                lthr_bpm: Some(172),
                hrmax_bpm: Some(190),
                weight_kg: Some(72.0),
                route: RoutePayload {
                    name: "Alpine Climb".to_string(),
                    points: climb_points,
                    loop_route: true,
                    sim_mode: true,
                    trainer_difficulty_pct: 50,
                },
            })
            .await;
        assert_eq!(load_events.len(), 1);
        assert!(matches!(
            load_events[0],
            BridgeEvent::SessionState { route: Some(_), .. }
        ));
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);
        assert_eq!(engine.steps[0].duration_s, OPEN_ENDED_STEP_DURATION_S);

        engine.handle_command(BridgeCommand::Start).await;
        engine
            .handle_command(BridgeCommand::ExtendStep { seconds: 30 })
            .await;
        assert_eq!(engine.steps[0].duration_s, OPEN_ENDED_STEP_DURATION_S);
        let ev = engine.tick_one_second().await;
        assert_eq!(engine.state(), WorkoutExecutionState::Running);

        let (sent_mode, sent_grade) = transport.last_slope_grade_pct().await;
        assert_eq!(sent_mode, WorkoutStepMode::Slope);
        // 8% climb * 50% trainer difficulty = ~4.0% sent to trainer
        assert!(
            (sent_grade - 4.0).abs() <= 0.2,
            "sent_grade was {sent_grade}"
        );

        if let BridgeEvent::Telemetry {
            mode,
            synthetic_route,
            target_grade_pct,
            grade_pct,
            elevation_m,
            text_cue,
            ..
        } = ev
        {
            assert_eq!(mode, WorkoutStepMode::Slope);
            assert!(synthetic_route);
            assert!((target_grade_pct.unwrap_or(0.0) - 4.0).abs() <= 0.2);
            assert!((grade_pct.unwrap_or(0.0) - 8.0).abs() <= 0.3);
            assert!(elevation_m.unwrap_or(0.0) > 1000.0);
            assert_eq!(text_cue, None);
        } else {
            anyhow::bail!("expected SIM mode telemetry");
        }
        Ok(())
    }

    #[tokio::test]
    async fn request_summary_preserves_live_ride_and_guards_unsaved_states() -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store.clone(), notify);

        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: Some("w-preview".to_string()),
                planned_session_id: None,
                name: "Preview Guard Test".to_string(),
                ftp_watts: 250,
                lthr_bpm: Some(170),
                hrmax_bpm: Some(190),
                weight_kg: Some(72.0),
                steps: vec![FlattenedStep {
                    step_index: 0,
                    label: "Steady".to_string(),
                    start_offset_s: 0,
                    duration_s: 10,
                    mode: WorkoutStepMode::Erg,
                    watts_start: Some(200),
                    watts_end: Some(200),
                    grade_pct: None,
                    resistance_pct: None,
                    cadence_rpm: Some(90),
                    text_cue: None,
                    is_work_interval: true,
                }],
                route: None,
            })
            .await;
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);

        // StopAndSave when Armed (no recorded samples) fails without wiping armed workout
        let armed_save = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: None,
                notes: None,
                upload_strava: None,
            })
            .await;
        assert!(matches!(
            &armed_save[0],
            BridgeEvent::Error { code, .. } if code == "NO_ACTIVE_RIDE"
        ));
        assert_eq!(engine.state(), WorkoutExecutionState::Armed);
        assert_eq!(engine.steps.len(), 1);

        engine.handle_command(BridgeCommand::Start).await;
        for _ in 0..4 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.elapsed_s(), 4);

        // RequestRideSummary emits preview without mutating or stopping live ride
        let preview_evts = engine
            .handle_command(BridgeCommand::RequestRideSummary)
            .await;
        assert_eq!(preview_evts.len(), 1);
        match &preview_evts[0] {
            BridgeEvent::RideSummaryPreview {
                summary,
                sample_count,
            } => {
                assert_eq!(*sample_count, 4);
                assert_eq!(summary.name, "Preview Guard Test");
                assert_eq!(summary.duration_s, 4);
                assert!(summary.work_kj >= 0.0);
            }
            other => anyhow::bail!("expected RideSummaryPreview, got {other:?}"),
        }
        assert_eq!(engine.state(), WorkoutExecutionState::Running);
        assert_eq!(engine.elapsed_s(), 4);

        // Manual override + ClearManualTarget restores workout control
        engine
            .handle_command(BridgeCommand::SetManualTarget {
                mode: WorkoutStepMode::Resistance,
                watts: None,
                grade_pct: None,
                resistance_pct: Some(35.0),
            })
            .await;
        assert!(engine.manual_mode_override.is_some());
        engine
            .handle_command(BridgeCommand::ClearManualTarget)
            .await;
        assert!(engine.manual_mode_override.is_none());

        // Complete the remaining 6 seconds
        for _ in 0..6 {
            engine.tick_one_second().await;
        }
        assert_eq!(engine.state(), WorkoutExecutionState::Completed);

        // Start from Completed is blocked so recorded samples are never wiped
        let restart_evts = engine.handle_command(BridgeCommand::Start).await;
        assert!(matches!(
            &restart_evts[0],
            BridgeEvent::Error { code, .. } if code == "RIDE_UNSAVED"
        ));
        assert_eq!(engine.state(), WorkoutExecutionState::Completed);
        assert_eq!(engine.sample_count(), 10);

        // ExtendStep from Completed adds cooldown and resumes Running
        let ext_evts = engine
            .handle_command(BridgeCommand::ExtendStep { seconds: 60 })
            .await;
        assert!(matches!(ext_evts[0], BridgeEvent::SessionState { .. }));
        assert_eq!(engine.state(), WorkoutExecutionState::Running);
        assert_eq!(engine.steps[0].duration_s, 70);

        // Saving with custom title and upload_strava preference preserves them in summary JSON
        let saved_evts = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: Some("Custom Renamed Ride".to_string()),
                rpe: Some(8),
                feel: None,
                notes: None,
                upload_strava: Some(false),
            })
            .await;
        assert!(matches!(&saved_evts[0], BridgeEvent::RideSaved { .. }));
        assert_eq!(engine.state(), WorkoutExecutionState::Idle);
        let due = store
            .next_due_upload(Utc::now().timestamp() + 10)?
            .ok_or_else(|| anyhow::anyhow!("missing queued upload"))?;
        let summary_val: serde_json::Value = serde_json::from_str(&due.summary_json)?;
        assert_eq!(summary_val["name"], "Custom Renamed Ride");
        assert_eq!(summary_val["rpe"], 8);
        assert_eq!(summary_val["upload_strava"], false);
        Ok(())
    }

    #[tokio::test]
    async fn route_supports_erg_sim_and_manual_resistance_physics_switching() -> anyhow::Result<()>
    {
        let store = SqliteStore::open_in_memory()?;
        let transport = Arc::new(crate::transport::mock::MockTransport::new());
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store, notify);

        let route = paincave_core::routes::mont_royal_circuit_preset();
        let payload = RoutePayload {
            name: route.name.clone(),
            points: route.points,
            loop_route: true,
            sim_mode: false,
            trainer_difficulty_pct: 100,
        };
        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: None,
                planned_session_id: None,
                name: "Endurance + Mont-Royal".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: Some(72.0),
                steps: vec![FlattenedStep {
                    step_index: 0,
                    label: "Steady".to_string(),
                    start_offset_s: 0,
                    duration_s: 300,
                    mode: WorkoutStepMode::Erg,
                    watts_start: Some(200),
                    watts_end: Some(200),
                    grade_pct: None,
                    resistance_pct: None,
                    cadence_rpm: None,
                    text_cue: None,
                    is_work_interval: false,
                }],
                route: Some(payload),
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;

        let ev_erg = engine.tick_one_second().await;
        match ev_erg {
            BridgeEvent::Telemetry {
                mode,
                speed_kph,
                distance_m,
                synthetic_route,
                ..
            } => {
                assert_eq!(mode, WorkoutStepMode::Erg);
                assert!(synthetic_route);
                assert!(speed_kph.unwrap_or(0.0) > 5.0, "speed was {speed_kph:?}");
                assert!(distance_m.unwrap_or(0.0) > 1.5, "dist was {distance_m:?}");
            }
            other => anyhow::bail!("expected Telemetry, got {other:?}"),
        }

        // Switch live to SIM mode
        engine
            .handle_command(BridgeCommand::SetRouteMode {
                sim_mode: true,
                trainer_difficulty_pct: Some(75),
            })
            .await;
        let ev_sim = engine.tick_one_second().await;
        match ev_sim {
            BridgeEvent::Telemetry {
                mode, speed_kph, ..
            } => {
                assert_eq!(mode, WorkoutStepMode::Slope);
                assert!(
                    speed_kph.unwrap_or(0.0) > 5.0,
                    "sim speed was {speed_kph:?}"
                );
            }
            other => anyhow::bail!("expected Telemetry in SIM, got {other:?}"),
        }

        // Switch to manual resistance while still advancing along the route
        engine
            .handle_command(BridgeCommand::SetManualTarget {
                mode: WorkoutStepMode::Resistance,
                watts: None,
                grade_pct: None,
                resistance_pct: Some(35.0),
            })
            .await;
        let ev_res = engine.tick_one_second().await;
        match ev_res {
            BridgeEvent::Telemetry {
                mode, speed_kph, ..
            } => {
                assert_eq!(mode, WorkoutStepMode::Resistance);
                assert!(
                    speed_kph.unwrap_or(0.0) > 5.0,
                    "res speed was {speed_kph:?}"
                );
            }
            other => anyhow::bail!("expected Telemetry in Resistance, got {other:?}"),
        }
        Ok(())
    }

    #[tokio::test]
    async fn stop_and_save_error_preserves_ride_samples_and_extend_shifts_offsets()
    -> anyhow::Result<()> {
        let transport = Arc::new(MockTransport::new());
        let store = SqliteStore::open_in_memory()?;
        let notify = Arc::new(Notify::new());
        let mut engine = WorkoutEngine::new(transport, store.clone(), notify);

        engine
            .handle_command(BridgeCommand::LoadWorkout {
                workout_id: None,
                planned_session_id: None,
                name: "Two Step".to_string(),
                ftp_watts: 250,
                lthr_bpm: None,
                hrmax_bpm: None,
                weight_kg: None,
                steps: sample_steps(),
                route: None,
            })
            .await;
        engine.handle_command(BridgeCommand::Start).await;
        engine
            .handle_command(BridgeCommand::ExtendStep { seconds: 30 })
            .await;
        assert_eq!(engine.steps[0].duration_s, 50);
        assert_eq!(engine.steps[1].start_offset_s, 50);

        for _ in 0..3 {
            engine.tick_one_second().await;
        }
        store.drop_pending_uploads_for_test()?;

        let save_events = engine
            .handle_command(BridgeCommand::StopAndSave {
                name: None,
                rpe: Some(7),
                feel: None,
                notes: None,
                upload_strava: None,
            })
            .await;
        assert!(save_events.iter().any(|ev| matches!(
            ev,
            BridgeEvent::Error { code, .. } if code == "SAVE_FAILED"
        )));
        assert_eq!(engine.state(), WorkoutExecutionState::Running);
        assert_eq!(engine.samples.len(), 3);
        Ok(())
    }
}
</file>

<file path="crates/trainer-bridge/src/transport/ble.rs">
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use futures_util::StreamExt;
use tokio::sync::{Notify, RwLock, watch};
use tokio::task::AbortHandle;
use zbus::Connection;
use zbus::fdo::{ObjectManagerProxy, PropertiesProxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::protocol::{
    HrvMeasurementPhase, HrvMeasurementStatus, LiveStreamKind, LiveStreamStatus,
    PolarAccelerometerSample as ProtocolAccelerometerSample, SensorConnectionState, SensorStatus,
};
use crate::transport::ble_parse::{
    CYCLING_POWER_MEASUREMENT_UUID, CYCLING_POWER_SERVICE_UUID, FTMS_CONTROL_POINT_UUID,
    FTMS_INDOOR_BIKE_DATA_UUID, FTMS_SERVICE_UUID, HR_MEASUREMENT_UUID, HR_SERVICE_UUID,
    cadence_from_crank_events, encode_request_control, encode_set_indoor_bike_simulation,
    encode_set_resistance_pct, encode_set_target_power, encode_start_or_resume,
    parse_cycling_power_measurement, parse_heart_rate_measurement_with_rr, parse_indoor_bike_data,
    parse_polar_acc_frame, parse_polar_ecg_frame,
};
use crate::transport::{RawSensorSample, TrainerTransport};

const BLUEZ_SERVICE: &str = "org.bluez";
const ADAPTER_IFACE: &str = "org.bluez.Adapter1";
const DEVICE_IFACE: &str = "org.bluez.Device1";
const GATT_CHAR_IFACE: &str = "org.bluez.GattCharacteristic1";
const BATTERY_IFACE: &str = "org.bluez.Battery1";
const SAMPLE_STALE_AFTER: Duration = Duration::from_secs(6);
const CRANK_STALE_AFTER: Duration = Duration::from_secs(3);
const DISCOVERY_INTERVAL: Duration = Duration::from_secs(30);
const DEVICE_CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const DEVICE_SERVICES_TIMEOUT: Duration = Duration::from_secs(12);
const DEVICE_RECONNECT_INITIAL: Duration = Duration::from_secs(5);
const DEVICE_RECONNECT_MAX: Duration = Duration::from_secs(60);
const HR_FIRST_PACKET_TIMEOUT: Duration = Duration::from_secs(15);
const HR_NOTIFICATION_STALE_AFTER: Duration = Duration::from_secs(12);
const PMD_CONTROL_POINT_UUID: &str = "fb005c81-02e7-f387-1cad-8acd2d8df0c8";
const PMD_DATA_UUID: &str = "fb005c82-02e7-f387-1cad-8acd2d8df0c8";
const BATTERY_LEVEL_UUID: &str = "00002a19-0000-1000-8000-00805f9b34fb";
const ECG_SAMPLE_RATE_HZ: u32 = 130;
const LIVE_ECG_HISTORY_SAMPLES: usize = 2600;
const LIVE_HR_HISTORY_SAMPLES: usize = 240;
const LIVE_RR_HISTORY_SAMPLES: usize = 300;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredBleDevice {
    pub object_path: String,
    pub address: String,
    pub name: String,
    pub connected: bool,
    pub is_ftms: bool,
    pub is_cps: bool,
    pub is_hr: bool,
}

#[derive(Debug, Clone, Default)]
struct HrvMeasurementRuntime {
    phase: HrvMeasurementPhase,
    started_at: Option<Instant>,
    duration_s: u32,
    rr_intervals_ms: Vec<u16>,
    hr_history_bpm: Vec<u8>,
    ecg_samples_uv: Vec<i32>,
    ecg_available: bool,
    ecg_running: bool,
    rmssd_ms: Option<u32>,
    average_hr_bpm: Option<u8>,
}

#[derive(Debug, Clone, Default)]
struct LiveStreamState {
    hr_requested: bool,
    rr_requested: bool,
    ecg_requested: bool,
    acc_requested: bool,
    ecg_running: bool,
    acc_running: bool,
    battery_pct: Option<u8>,
    recent_hr_bpm: Vec<u8>,
    recent_rr_ms: Vec<u16>,
    recent_ecg_uv: Vec<i32>,
    recent_acc: Vec<ProtocolAccelerometerSample>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum HrConnectionPhase {
    #[default]
    Disconnected,
    Resolving,
    Subscribed,
    Receiving,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HrWatchdogReason {
    NoFirstPacket,
    StalePackets,
}

#[derive(Debug, Default)]
struct BleSharedState {
    sample: RawSensorSample,
    trainer_last_seen: Option<Instant>,
    hr_last_seen: Option<Instant>,
    hr_subscription_started_at: Option<Instant>,
    last_crank_event: Option<(u16, u16)>,
    last_crank_changed_at: Option<Instant>,
    trainer_connected: bool,
    trainer_device_path: Option<String>,
    hr_device_path: Option<String>,
    hr_device_address: Option<String>,
    hr_phase: HrConnectionPhase,
    hrv_measurement: HrvMeasurementRuntime,
    live_stream: LiveStreamState,
    pmd_control_point: Option<(Connection, OwnedObjectPath)>,
    pmd_data_path: Option<OwnedObjectPath>,
    control_point: Option<(Connection, OwnedObjectPath)>,
    subscribed_chars: HashMap<String, NotifySubscription>,
    next_subscription_id: u64,
}

impl BleSharedState {
    fn snapshot_sample(&self, now: Instant) -> RawSensorSample {
        let mut out = self.sample;
        let trainer_stale = self
            .trainer_last_seen
            .is_none_or(|ts| now.saturating_duration_since(ts) > SAMPLE_STALE_AFTER);
        if trainer_stale {
            out.watts = None;
            out.cadence_rpm = None;
            out.speed_kph = None;
        } else if self.last_crank_event.is_some()
            && self
                .last_crank_changed_at
                .is_some_and(|ts| now.saturating_duration_since(ts) >= CRANK_STALE_AFTER)
        {
            out.cadence_rpm = Some(0);
        }

        let hr_stale = match self.hr_phase {
            HrConnectionPhase::Receiving => self
                .hr_last_seen
                .is_none_or(|ts| now.saturating_duration_since(ts) > SAMPLE_STALE_AFTER),
            HrConnectionPhase::Disconnected => trainer_stale,
            HrConnectionPhase::Resolving | HrConnectionPhase::Subscribed => true,
        };
        if hr_stale {
            out.hr_bpm = None;
        }
        out
    }

    fn hr_status_is_connected(&self, now: Instant) -> bool {
        self.hr_phase == HrConnectionPhase::Receiving
            && self
                .hr_last_seen
                .is_some_and(|ts| now.saturating_duration_since(ts) <= SAMPLE_STALE_AFTER)
    }

    fn hr_watchdog_reason(&self, now: Instant) -> Option<HrWatchdogReason> {
        match self.hr_phase {
            HrConnectionPhase::Subscribed | HrConnectionPhase::Resolving => self
                .hr_subscription_started_at
                .is_some_and(|started| {
                    now.saturating_duration_since(started) >= HR_FIRST_PACKET_TIMEOUT
                })
                .then_some(HrWatchdogReason::NoFirstPacket),
            HrConnectionPhase::Receiving => self
                .hr_last_seen
                .is_some_and(|seen| {
                    now.saturating_duration_since(seen) >= HR_NOTIFICATION_STALE_AFTER
                })
                .then_some(HrWatchdogReason::StalePackets),
            HrConnectionPhase::Disconnected => None,
        }
    }

    fn start_hrv_measurement(&mut self, duration_s: u32) {
        self.hrv_measurement = HrvMeasurementRuntime {
            phase: HrvMeasurementPhase::Measuring,
            started_at: Some(Instant::now()),
            duration_s,
            rr_intervals_ms: Vec::new(),
            hr_history_bpm: Vec::new(),
            ecg_samples_uv: Vec::new(),
            ecg_available: false,
            ecg_running: false,
            rmssd_ms: None,
            average_hr_bpm: None,
        };
    }

    fn cancel_hrv_measurement(&mut self) {
        self.hrv_measurement.phase = HrvMeasurementPhase::Cancelled;
        self.hrv_measurement.started_at = None;
        self.hrv_measurement.rr_intervals_ms.clear();
        self.hrv_measurement.hr_history_bpm.clear();
        self.hrv_measurement.ecg_samples_uv.clear();
        self.hrv_measurement.ecg_available = false;
        self.hrv_measurement.ecg_running = false;
        self.hrv_measurement.rmssd_ms = None;
        self.hrv_measurement.average_hr_bpm = None;
    }

    fn hrv_status(&mut self, now: Instant) -> HrvMeasurementStatus {
        let measurement = &mut self.hrv_measurement;
        match measurement.phase {
            HrvMeasurementPhase::Idle => HrvMeasurementStatus::default(),
            HrvMeasurementPhase::Cancelled => HrvMeasurementStatus {
                phase: HrvMeasurementPhase::Cancelled,
                ..HrvMeasurementStatus::default()
            },
            HrvMeasurementPhase::Complete => HrvMeasurementStatus {
                phase: HrvMeasurementPhase::Complete,
                elapsed_s: measurement.duration_s,
                remaining_s: 0,
                rr_count: measurement.rr_intervals_ms.len() as u32,
                rmssd_ms: measurement.rmssd_ms,
                average_hr_bpm: measurement.average_hr_bpm,
                recent_hr_bpm: measurement.hr_history_bpm.clone(),
                recent_rr_ms: measurement.rr_intervals_ms.clone(),
                recent_ecg_uv: measurement.ecg_samples_uv.clone(),
                ecg_available: measurement.ecg_available,
                ecg_running: measurement.ecg_running,
            },
            HrvMeasurementPhase::InsufficientData => HrvMeasurementStatus {
                phase: HrvMeasurementPhase::InsufficientData,
                elapsed_s: measurement.duration_s,
                remaining_s: 0,
                rr_count: measurement.rr_intervals_ms.len() as u32,
                rmssd_ms: None,
                average_hr_bpm: None,
                recent_hr_bpm: measurement.hr_history_bpm.clone(),
                recent_rr_ms: measurement.rr_intervals_ms.clone(),
                recent_ecg_uv: measurement.ecg_samples_uv.clone(),
                ecg_available: measurement.ecg_available,
                ecg_running: measurement.ecg_running,
            },
            HrvMeasurementPhase::Measuring => {
                let elapsed = measurement.started_at.map_or(0, |started| {
                    now.saturating_duration_since(started)
                        .as_secs()
                        .min(u64::from(u32::MAX)) as u32
                });
                let elapsed = elapsed.min(measurement.duration_s);
                if elapsed >= measurement.duration_s {
                    let rr = &measurement.rr_intervals_ms;
                    if rr.len() >= 120 {
                        let mut squared_sum = 0u64;
                        for pair in rr.windows(2) {
                            let diff = i32::from(pair[1]) - i32::from(pair[0]);
                            squared_sum = squared_sum.saturating_add((diff * diff) as u64);
                        }
                        let rmssd = if rr.len() >= 2 {
                            ((squared_sum as f64 / (rr.len() - 1) as f64).sqrt()).round() as u32
                        } else {
                            0
                        };
                        let mean_rr =
                            rr.iter().map(|v| u32::from(*v)).sum::<u32>() as f64 / rr.len() as f64;
                        let average_hr = if mean_rr > 0.0 {
                            (60000.0 / mean_rr).round() as u16
                        } else {
                            0
                        };
                        measurement.rmssd_ms = Some(rmssd);
                        measurement.average_hr_bpm =
                            Some(average_hr.clamp(25, u16::from(u8::MAX)) as u8);
                        measurement.phase = HrvMeasurementPhase::Complete;
                        HrvMeasurementStatus {
                            phase: HrvMeasurementPhase::Complete,
                            elapsed_s: measurement.duration_s,
                            remaining_s: 0,
                            rr_count: rr.len() as u32,
                            rmssd_ms: measurement.rmssd_ms,
                            average_hr_bpm: measurement.average_hr_bpm,
                            recent_hr_bpm: measurement.hr_history_bpm.clone(),
                            recent_rr_ms: rr.clone(),
                            recent_ecg_uv: measurement.ecg_samples_uv.clone(),
                            ecg_available: measurement.ecg_available,
                            ecg_running: measurement.ecg_running,
                        }
                    } else {
                        measurement.phase = HrvMeasurementPhase::InsufficientData;
                        HrvMeasurementStatus {
                            phase: HrvMeasurementPhase::InsufficientData,
                            elapsed_s: measurement.duration_s,
                            remaining_s: 0,
                            rr_count: rr.len() as u32,
                            rmssd_ms: None,
                            average_hr_bpm: None,
                            recent_hr_bpm: measurement.hr_history_bpm.clone(),
                            recent_rr_ms: rr.clone(),
                            recent_ecg_uv: measurement.ecg_samples_uv.clone(),
                            ecg_available: measurement.ecg_available,
                            ecg_running: measurement.ecg_running,
                        }
                    }
                } else {
                    HrvMeasurementStatus {
                        phase: HrvMeasurementPhase::Measuring,
                        elapsed_s: elapsed,
                        remaining_s: measurement.duration_s.saturating_sub(elapsed),
                        rr_count: measurement.rr_intervals_ms.len() as u32,
                        rmssd_ms: None,
                        average_hr_bpm: None,
                        recent_hr_bpm: measurement.hr_history_bpm.clone(),
                        recent_rr_ms: measurement.rr_intervals_ms.clone(),
                        recent_ecg_uv: measurement.ecg_samples_uv.clone(),
                        ecg_available: measurement.ecg_available,
                        ecg_running: measurement.ecg_running,
                    }
                }
            }
        }
    }

    fn set_live_streams(&mut self, streams: &[LiveStreamKind], active: bool) {
        for stream in streams {
            match stream {
                LiveStreamKind::HeartRate => self.live_stream.hr_requested = active,
                LiveStreamKind::RrIntervals => self.live_stream.rr_requested = active,
                LiveStreamKind::Ecg => self.live_stream.ecg_requested = active,
                LiveStreamKind::Accelerometer => self.live_stream.acc_requested = active,
            }
        }
    }

    fn live_stream_status(&self) -> LiveStreamStatus {
        LiveStreamStatus {
            hr_running: self.live_stream.hr_requested
                && self.hr_phase == HrConnectionPhase::Receiving,
            rr_running: self.live_stream.rr_requested
                && self.hr_phase == HrConnectionPhase::Receiving,
            ecg_running: self.live_stream.ecg_running,
            acc_running: self.live_stream.acc_running,
            battery_pct: self.live_stream.battery_pct,
            recent_hr_bpm: self.live_stream.recent_hr_bpm.clone(),
            recent_rr_ms: self.live_stream.recent_rr_ms.clone(),
            recent_ecg_uv: self.live_stream.recent_ecg_uv.clone(),
            recent_acc: self.live_stream.recent_acc.clone(),
        }
    }
}

#[derive(Debug)]
struct NotifySubscription {
    id: u64,
    kind: NotifyKind,
    abort_handle: AbortHandle,
}

#[derive(Debug, Clone, Default)]
struct DeviceReconnectBackoff {
    failures: u32,
    next_attempt: Option<Instant>,
}

impl DeviceReconnectBackoff {
    fn is_ready(&self, now: Instant) -> bool {
        self.next_attempt.is_none_or(|next| now >= next)
    }

    fn record_failure(&mut self, now: Instant) -> Duration {
        self.failures = self.failures.saturating_add(1).min(6);
        let multiplier = 1u64 << self.failures.saturating_sub(1);
        let delay = DEVICE_RECONNECT_INITIAL
            .saturating_mul(multiplier as u32)
            .min(DEVICE_RECONNECT_MAX);
        self.next_attempt = Some(now + delay);
        delay
    }

    fn record_success(&mut self) {
        self.failures = 0;
        self.next_attempt = None;
    }
}

pub struct BleTransport {
    state: Arc<RwLock<BleSharedState>>,
    scan_notify: Arc<Notify>,
    cp_tx: watch::Sender<Option<(u64, Vec<u8>)>>,
    cp_seq: Arc<AtomicU64>,
}

impl BleTransport {
    pub fn new() -> Self {
        let state = Arc::new(RwLock::new(BleSharedState::default()));
        let scan_notify = Arc::new(Notify::new());
        let (cp_tx, cp_rx) = watch::channel(None);
        let cp_seq = Arc::new(AtomicU64::new(0));

        let state_bg = Arc::clone(&state);
        let notify_bg = Arc::clone(&scan_notify);
        tokio::spawn(async move {
            ble_supervisor_loop(state_bg, notify_bg).await;
        });

        let state_cp = Arc::clone(&state);
        tokio::spawn(async move {
            ble_control_writer_loop(state_cp, cp_rx).await;
        });

        Self {
            state,
            scan_notify,
            cp_tx,
            cp_seq,
        }
    }

    async fn write_control_point(&self, payload: Vec<u8>) -> anyhow::Result<()> {
        if self.state.read().await.control_point.is_none() {
            return Err(anyhow::anyhow!("BLE FTMS control point is not connected"));
        }
        let seq = self.cp_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.cp_tx.send(Some((seq, payload)));
        Ok(())
    }
}

async fn write_control_point_inner(
    state: &Arc<RwLock<BleSharedState>>,
    payload: &[u8],
) -> anyhow::Result<()> {
    let cp = {
        let guard = state.read().await;
        guard.control_point.clone()
    };

    let Some((conn, path)) = cp else {
        return Err(anyhow::anyhow!("BLE FTMS control point is not connected"));
    };

    if let Err(first_err) = gatt_write_value(&conn, &path, payload).await {
        tracing::warn!(error = %first_err, "FTMS write failed; re-requesting control and retrying");
        let req = encode_request_control()?;
        let _ = gatt_write_value(&conn, &path, &req).await;
        gatt_write_value(&conn, &path, payload).await?;
    }
    Ok(())
}

async fn ble_control_writer_loop(
    state: Arc<RwLock<BleSharedState>>,
    mut cp_rx: watch::Receiver<Option<(u64, Vec<u8>)>>,
) {
    while cp_rx.changed().await.is_ok() {
        let Some((_seq, payload)) = cp_rx.borrow_and_update().clone() else {
            continue;
        };
        if let Err(err) = write_control_point_inner(&state, &payload).await {
            tracing::warn!(error = %err, "BLE FTMS control write failed");
        }
    }
}

impl Default for BleTransport {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl TrainerTransport for BleTransport {
    fn transport_name(&self) -> &'static str {
        "ble"
    }

    async fn read_sample(&self) -> (RawSensorSample, SensorStatus) {
        let now = Instant::now();
        let mut guard = self.state.write().await;
        let hrv = guard.hrv_status(now);
        let live_stream = guard.live_stream_status();
        let should_stop_pmd = matches!(
            hrv.phase,
            HrvMeasurementPhase::Complete | HrvMeasurementPhase::InsufficientData
        ) && guard.hrv_measurement.ecg_running
            && !guard.live_stream.ecg_requested;
        let pmd_control = should_stop_pmd
            .then(|| guard.pmd_control_point.clone())
            .flatten();
        if should_stop_pmd {
            guard.hrv_measurement.ecg_running = false;
            guard.live_stream.ecg_running = false;
        } else if matches!(
            hrv.phase,
            HrvMeasurementPhase::Complete | HrvMeasurementPhase::InsufficientData
        ) {
            guard.hrv_measurement.ecg_running = false;
        }
        let status = SensorStatus {
            trainer: if guard.trainer_connected {
                SensorConnectionState::Connected
            } else {
                SensorConnectionState::Disconnected
            },
            hr: if guard.hr_status_is_connected(now) {
                SensorConnectionState::Connected
            } else {
                SensorConnectionState::Disconnected
            },
            transport: "ble".to_string(),
            hrv,
            live_stream,
        };
        let sample = guard.snapshot_sample(now);
        drop(guard);
        if let Some((conn, control_path)) = pmd_control {
            let stop_payload = [0x03, 0x00];
            let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
        }
        (sample, status)
    }

    async fn set_erg_watts(&self, watts: u16) -> anyhow::Result<()> {
        let payload = encode_set_target_power(watts)?;
        self.write_control_point(payload).await
    }

    async fn set_slope_grade(&self, grade_pct: f64) -> anyhow::Result<()> {
        let payload = encode_set_indoor_bike_simulation(grade_pct)?;
        self.write_control_point(payload).await
    }

    async fn set_resistance_pct(&self, pct: f64) -> anyhow::Result<()> {
        let payload = encode_set_resistance_pct(pct)?;
        self.write_control_point(payload).await
    }

    async fn scan_sensors(&self) -> anyhow::Result<()> {
        self.scan_notify.notify_one();
        Ok(())
    }

    async fn start_hrv_measurement(&self, duration_s: u32) -> anyhow::Result<()> {
        let (control, data) = {
            let mut guard = self.state.write().await;
            guard.start_hrv_measurement(duration_s);
            (guard.pmd_control_point.clone(), guard.pmd_data_path.clone())
        };
        if let Some((conn, control_path)) = control {
            let already_running = {
                let guard = self.state.read().await;
                guard.live_stream.ecg_running
            };
            if !already_running {
                let stop_payload = [0x03, 0x00];
                let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                tokio::time::sleep(Duration::from_millis(250)).await;
                let start_payload = [
                    0x02,
                    0x00,
                    0x00,
                    0x01,
                    (ECG_SAMPLE_RATE_HZ & 0xff) as u8,
                    ((ECG_SAMPLE_RATE_HZ >> 8) & 0xff) as u8,
                    0x01,
                    0x01,
                    0x0e,
                    0x00,
                ];
                if gatt_write_value(&conn, &control_path, &start_payload)
                    .await
                    .is_ok()
                {
                    let mut guard = self.state.write().await;
                    guard.hrv_measurement.ecg_available = true;
                    guard.hrv_measurement.ecg_running = true;
                    guard.live_stream.ecg_running = true;
                }
            } else {
                let mut guard = self.state.write().await;
                guard.hrv_measurement.ecg_available = true;
                guard.hrv_measurement.ecg_running = true;
            }
        }
        if data.is_none() {
            tracing::warn!("Polar PMD ECG data characteristic unavailable");
        }
        Ok(())
    }

    async fn cancel_hrv_measurement(&self) -> anyhow::Result<()> {
        let mut guard = self.state.write().await;
        guard.cancel_hrv_measurement();
        let keep_ecg = guard.live_stream.ecg_requested || guard.live_stream.ecg_running;
        if !keep_ecg && let Some((conn, control_path)) = guard.pmd_control_point.clone() {
            let stop_payload = [0x03, 0x00];
            let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
            guard.live_stream.ecg_running = false;
        }
        Ok(())
    }

    async fn read_hrv_status(&self) -> HrvMeasurementStatus {
        let mut guard = self.state.write().await;
        guard.hrv_status(Instant::now())
    }

    async fn start_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let (control, wants_ecg, wants_acc) = {
            let mut guard = self.state.write().await;
            guard.set_live_streams(streams, true);
            let wants_ecg = streams.contains(&LiveStreamKind::Ecg);
            let wants_acc = streams.contains(&LiveStreamKind::Accelerometer);
            (guard.pmd_control_point.clone(), wants_ecg, wants_acc)
        };
        let mut ecg_started = false;
        let mut acc_started = false;
        if let Some((conn, control_path)) = control {
            if wants_ecg {
                let already_running = {
                    let guard = self.state.read().await;
                    guard.live_stream.ecg_running || guard.hrv_measurement.ecg_running
                };
                if !already_running {
                    let stop_payload = [0x03, 0x00];
                    let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let start_payload = [
                        0x02,
                        0x00,
                        0x00,
                        0x01,
                        (ECG_SAMPLE_RATE_HZ & 0xff) as u8,
                        ((ECG_SAMPLE_RATE_HZ >> 8) & 0xff) as u8,
                        0x01,
                        0x01,
                        0x0e,
                        0x00,
                    ];
                    ecg_started = gatt_write_value(&conn, &control_path, &start_payload)
                        .await
                        .is_ok();
                } else {
                    ecg_started = true;
                }
            }
            if wants_acc {
                let already_running = {
                    let guard = self.state.read().await;
                    guard.live_stream.acc_running
                };
                if !already_running {
                    let stop_payload = [0x03, 0x02];
                    let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let start_payload = [
                        0x02, 0x02, 0x00, 0x01, 0x64, 0x00, 0x01, 0x01, 0x10, 0x00, 0x02, 0x01,
                        0x08, 0x00,
                    ];
                    acc_started = gatt_write_value(&conn, &control_path, &start_payload)
                        .await
                        .is_ok();
                } else {
                    acc_started = true;
                }
            }
        }
        let mut guard = self.state.write().await;
        if wants_ecg {
            guard.live_stream.ecg_running = ecg_started;
        }
        if wants_acc {
            guard.live_stream.acc_running = acc_started;
        }
        Ok(())
    }

    async fn stop_live_streams(&self, streams: &[LiveStreamKind]) -> anyhow::Result<()> {
        let (control, wants_ecg, wants_acc) = {
            let mut guard = self.state.write().await;
            guard.set_live_streams(streams, false);
            let wants_ecg = streams.contains(&LiveStreamKind::Ecg);
            let wants_acc = streams.contains(&LiveStreamKind::Accelerometer);
            (guard.pmd_control_point.clone(), wants_ecg, wants_acc)
        };
        if let Some((conn, control_path)) = control {
            if wants_ecg {
                let keep_ecg = {
                    let guard = self.state.read().await;
                    guard.hrv_measurement.ecg_running || guard.live_stream.ecg_requested
                };
                if !keep_ecg {
                    let stop_payload = [0x03, 0x00];
                    let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                    let mut guard = self.state.write().await;
                    guard.live_stream.ecg_running = false;
                }
            }
            if wants_acc {
                let stop_payload = [0x03, 0x02];
                let _ = gatt_write_value(&conn, &control_path, &stop_payload).await;
                let mut guard = self.state.write().await;
                guard.live_stream.acc_running = false;
            }
        }
        Ok(())
    }
}

pub async fn probe_ble_devices(seconds: u64) -> anyhow::Result<Vec<DiscoveredBleDevice>> {
    let conn = Connection::system().await?;
    let obj_mgr = ObjectManagerProxy::builder(&conn)
        .destination(BLUEZ_SERVICE)?
        .path("/")?
        .build()
        .await?;

    let initial_objects = obj_mgr.get_managed_objects().await?;
    let adapter_path = find_first_adapter(&initial_objects).ok_or_else(|| {
        anyhow::anyhow!("No BlueZ Bluetooth adapter found on D-Bus (org.bluez.Adapter1)")
    })?;

    let adapter_proxy = zbus::Proxy::new(&conn, BLUEZ_SERVICE, adapter_path, ADAPTER_IFACE).await?;
    let _ = adapter_proxy.call::<_, _, ()>("StartDiscovery", &()).await;

    tokio::time::sleep(Duration::from_secs(seconds.clamp(1, 30))).await;

    let _ = adapter_proxy.call::<_, _, ()>("StopDiscovery", &()).await;
    let objects = obj_mgr.get_managed_objects().await?;
    let mut devices = extract_relevant_devices(&objects);
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.is_ftms.cmp(&a.is_ftms))
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(devices)
}

async fn clear_all_ble_state(state: &Arc<RwLock<BleSharedState>>) {
    let mut guard = state.write().await;
    for (_, subscription) in guard.subscribed_chars.drain() {
        subscription.abort_handle.abort();
    }
    clear_trainer_state(&mut guard);
    clear_hr_state(&mut guard);
}

async fn ble_supervisor_loop(state: Arc<RwLock<BleSharedState>>, scan_notify: Arc<Notify>) {
    let mut backoff_s = 2u64;
    loop {
        let conn = match Connection::system().await {
            Ok(c) => c,
            Err(err) => {
                tracing::warn!(error = %err, backoff_s, "System D-Bus unavailable for BLE transport");
                clear_all_ble_state(&state).await;
                tokio::time::sleep(Duration::from_secs(backoff_s)).await;
                backoff_s = (backoff_s * 2).min(15);
                continue;
            }
        };

        let mut healthy = false;
        if let Err(err) = run_ble_session(&conn, &state, &scan_notify, &mut healthy).await {
            tracing::warn!(error = %err, backoff_s, "BLE supervisor cycle error");
            clear_all_ble_state(&state).await;
            if healthy {
                backoff_s = 2;
            }
            tokio::time::sleep(Duration::from_secs(backoff_s)).await;
            backoff_s = (backoff_s * 2).min(15);
        } else {
            backoff_s = 2;
        }
    }
}

fn is_device_connected_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    device_path: Option<&str>,
) -> bool {
    let Some(path_str) = device_path else {
        return false;
    };
    let Ok(obj_path) = OwnedObjectPath::try_from(path_str) else {
        return false;
    };
    let Ok(dev_iface) = zbus::names::InterfaceName::try_from(DEVICE_IFACE) else {
        return false;
    };
    objects
        .get(&obj_path)
        .and_then(|ifaces| ifaces.get(&dev_iface))
        .and_then(|props| props.get("Connected"))
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

fn battery_percentage_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    device_path: Option<&str>,
) -> Option<u8> {
    let path_str = device_path?;
    let obj_path = OwnedObjectPath::try_from(path_str).ok()?;
    let battery_iface = zbus::names::InterfaceName::try_from(BATTERY_IFACE).ok()?;
    let percentage = objects
        .get(&obj_path)?
        .get(&battery_iface)?
        .get("Percentage")?
        .downcast_ref::<u8>()
        .ok();
    percentage.map(|value| value.min(100))
}

fn is_device_services_resolved_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    device_path: Option<&str>,
) -> bool {
    let Some(path_str) = device_path else {
        return false;
    };
    let Ok(obj_path) = OwnedObjectPath::try_from(path_str) else {
        return false;
    };
    let Ok(dev_iface) = zbus::names::InterfaceName::try_from(DEVICE_IFACE) else {
        return false;
    };
    objects
        .get(&obj_path)
        .and_then(|ifaces| ifaces.get(&dev_iface))
        .and_then(|props| props.get("ServicesResolved"))
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

fn is_adapter_powered_in_objects(
    objects: &zbus::fdo::ManagedObjects,
    adapter_path: &OwnedObjectPath,
) -> bool {
    let Ok(adapter_iface) = zbus::names::InterfaceName::try_from(ADAPTER_IFACE) else {
        return false;
    };
    objects
        .get(adapter_path)
        .and_then(|ifaces| ifaces.get(&adapter_iface))
        .and_then(|props| props.get("Powered"))
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

async fn get_managed_objects_bounded(
    obj_mgr: &ObjectManagerProxy<'_>,
) -> anyhow::Result<zbus::fdo::ManagedObjects> {
    tokio::time::timeout(Duration::from_secs(10), obj_mgr.get_managed_objects())
        .await
        .map_err(|_| anyhow::anyhow!("BlueZ GetManagedObjects timed out after 10s"))?
        .map_err(Into::into)
}

async fn run_ble_session(
    conn: &Connection,
    state: &Arc<RwLock<BleSharedState>>,
    scan_notify: &Arc<Notify>,
    healthy: &mut bool,
) -> anyhow::Result<()> {
    let obj_mgr = ObjectManagerProxy::builder(conn)
        .destination(BLUEZ_SERVICE)?
        .path("/")?
        .build()
        .await?;

    let mut cycle: u32 = 0;
    let mut manual_scan_requested = false;
    let mut next_discovery_at = Instant::now();
    let mut adapter_recovery_until: Option<Instant> = None;
    let mut adapter_stable = false;
    let mut adapter_was_powered: Option<bool> = None;
    let mut reconnect_backoff: HashMap<String, DeviceReconnectBackoff> = HashMap::new();

    loop {
        let mut objects = get_managed_objects_bounded(&obj_mgr).await?;
        *healthy = true;
        let Some(adapter_path) = find_first_adapter(&objects) else {
            tracing::debug!("No BlueZ adapter available yet");
            adapter_stable = false;
            adapter_recovery_until = None;
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        };
        let now = Instant::now();
        let adapter_powered = is_adapter_powered_in_objects(&objects, &adapter_path);
        if !adapter_powered {
            if adapter_was_powered != Some(false) {
                reconnect_backoff.clear();
            }
            adapter_was_powered = Some(false);
            adapter_stable = false;
            adapter_recovery_until = None;
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        }
        if adapter_was_powered != Some(true) {
            reconnect_backoff.clear();
        }
        adapter_was_powered = Some(true);
        if !adapter_stable {
            if let Some(recovery_until) = adapter_recovery_until {
                if now < recovery_until {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
                adapter_stable = true;
                adapter_recovery_until = None;
            } else {
                adapter_recovery_until = Some(now + Duration::from_secs(5));
                tokio::time::sleep(Duration::from_secs(1)).await;
                continue;
            }
        }

        // Reconcile actual BlueZ connection state on every cycle so disconnects are detected immediately
        let (need_trainer, need_hr) = {
            let mut guard = state.write().await;
            if let Some(percentage) =
                battery_percentage_in_objects(&objects, guard.hr_device_path.as_deref())
            {
                guard.live_stream.battery_pct = Some(percentage);
            }
            if guard.trainer_connected
                && !is_device_connected_in_objects(&objects, guard.trainer_device_path.as_deref())
            {
                tracing::info!("FTMS trainer disconnected in BlueZ");
                let device_path = guard.trainer_device_path.clone();
                clear_device_subscriptions(&mut guard, device_path.as_deref(), true);
                clear_trainer_state(&mut guard);
            }
            if guard.hr_phase != HrConnectionPhase::Disconnected
                && (!is_device_connected_in_objects(&objects, guard.hr_device_path.as_deref())
                    || !is_device_services_resolved_in_objects(
                        &objects,
                        guard.hr_device_path.as_deref(),
                    ))
            {
                tracing::info!(
                    device_connected =
                        is_device_connected_in_objects(&objects, guard.hr_device_path.as_deref()),
                    gatt_resolved = is_device_services_resolved_in_objects(
                        &objects,
                        guard.hr_device_path.as_deref(),
                    ),
                    "BLE Heart Rate GATT readiness lost"
                );
                let device_path = guard.hr_device_path.clone();
                clear_device_subscriptions(&mut guard, device_path.as_deref(), false);
                clear_hr_state(&mut guard);
            }
            (
                !guard.trainer_connected,
                guard.hr_phase == HrConnectionPhase::Disconnected,
            )
        };

        let hr_watchdog = {
            let guard = state.read().await;
            guard.hr_watchdog_reason(now).map(|reason| {
                (
                    reason,
                    guard.hr_device_path.clone(),
                    guard.hr_device_address.clone(),
                )
            })
        };
        if let Some((reason, device_path, device_address)) = hr_watchdog {
            tracing::warn!(
                reason = ?reason,
                "Heart Rate GATT watchdog recovery triggered"
            );
            {
                let mut guard = state.write().await;
                clear_device_subscriptions(&mut guard, device_path.as_deref(), false);
                clear_hr_state(&mut guard);
            }
            if let Some(path) = device_path
                && let Ok(dev_proxy) =
                    zbus::Proxy::new(conn, BLUEZ_SERVICE, path.as_str(), DEVICE_IFACE).await
            {
                let _ = tokio::time::timeout(
                    Duration::from_secs(3),
                    dev_proxy.call::<_, _, ()>("Disconnect", &()),
                )
                .await;
            }
            if let Some(reconnect_key) = device_address.filter(|key| !key.is_empty()) {
                reconnect_backoff
                    .entry(reconnect_key)
                    .or_default()
                    .record_failure(now);
            }
        }

        if need_trainer || need_hr {
            let known_before = extract_relevant_devices(&objects);
            let missing_trainer =
                need_trainer && !known_before.iter().any(|d| d.is_ftms || d.is_cps);
            let missing_hr = need_hr && !known_before.iter().any(|d| d.is_hr);
            let run_discovery = manual_scan_requested
                || missing_trainer
                || missing_hr
                || (cycle.is_multiple_of(8) && (need_trainer || need_hr));
            manual_scan_requested = false;

            if run_discovery
                && Instant::now() >= next_discovery_at
                && let Ok(adapter) =
                    zbus::Proxy::new(conn, BLUEZ_SERVICE, adapter_path.clone(), ADAPTER_IFACE).await
            {
                next_discovery_at = Instant::now() + DISCOVERY_INTERVAL;
                let discovery_started = adapter
                    .call::<_, _, ()>("StartDiscovery", &())
                    .await
                    .is_ok();
                tokio::time::sleep(Duration::from_secs(3)).await;
                // Stop discovery before initiating GATT connections to avoid BlueZ
                // le-connection-abort-by-local / InProgress errors on combo BT adapters.
                if discovery_started {
                    let _ = adapter.call::<_, _, ()>("StopDiscovery", &()).await;
                }
                objects = get_managed_objects_bounded(&obj_mgr).await?;
            }

            let mut candidates = extract_relevant_devices(&objects);
            candidates.sort_by(|a, b| b.is_ftms.cmp(&a.is_ftms).then_with(|| a.name.cmp(&b.name)));
            for dev in candidates {
                let (still_need_trainer, still_need_hr) = {
                    let guard = state.read().await;
                    (
                        !guard.trainer_connected,
                        guard.hr_phase == HrConnectionPhase::Disconnected,
                    )
                };
                let want_trainer = still_need_trainer && (dev.is_ftms || dev.is_cps);
                let want_hr = still_need_hr && dev.is_hr;
                if !want_trainer && !want_hr {
                    continue;
                }
                let reconnect_key = if dev.address.is_empty() {
                    dev.object_path.clone()
                } else {
                    dev.address.clone()
                };
                let retry_ready = reconnect_backoff
                    .entry(reconnect_key.clone())
                    .or_default()
                    .is_ready(now);
                if !retry_ready {
                    continue;
                }
                if let Err(err) = ensure_device_connected(conn, &dev).await {
                    let retry_delay = reconnect_backoff
                        .entry(reconnect_key.clone())
                        .or_default()
                        .record_failure(now);
                    tracing::warn!(
                        device = %dev.name,
                        address = %dev.address,
                        error = %err,
                        retry_in_s = retry_delay.as_secs(),
                        "BLE connect failed"
                    );
                    continue;
                }
                reconnect_backoff
                    .entry(reconnect_key)
                    .or_default()
                    .record_success();
                let post_connect_objects = get_managed_objects_bounded(&obj_mgr).await?;
                bind_device_characteristics(
                    conn,
                    &dev,
                    &post_connect_objects,
                    state,
                    want_trainer,
                    want_hr,
                )
                .await;
            }
        }

        cycle = cycle.wrapping_add(1);
        tokio::select! {
            _ = scan_notify.notified() => {
                tracing::info!("Manual BLE sensor rescan requested");
                manual_scan_requested = true;
                next_discovery_at = Instant::now();
                reconnect_backoff.clear();
            }
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
        }
    }
}

async fn ensure_device_connected(
    conn: &Connection,
    dev: &DiscoveredBleDevice,
) -> anyhow::Result<()> {
    let props = PropertiesProxy::builder(conn)
        .destination(BLUEZ_SERVICE)?
        .path(dev.object_path.as_str())?
        .build()
        .await?;
    let iface_name: zbus::names::InterfaceName<'_> = DEVICE_IFACE.try_into()?;
    let dev_proxy =
        zbus::Proxy::new(conn, BLUEZ_SERVICE, dev.object_path.as_str(), DEVICE_IFACE).await?;

    let already_connected = props
        .get(iface_name.clone(), "Connected")
        .await
        .ok()
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(dev.connected);

    if already_connected {
        let resolved = props
            .get(iface_name.clone(), "ServicesResolved")
            .await
            .ok()
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if resolved {
            return Ok(());
        }
    } else {
        match tokio::time::timeout(
            DEVICE_CONNECT_TIMEOUT,
            dev_proxy.call::<_, _, ()>("Connect", &()),
        )
        .await
        {
            Ok(Ok(())) => {}
            Ok(Err(err)) => anyhow::bail!("Connect failed: {err}"),
            Err(_) => anyhow::bail!("Timed out waiting for BlueZ Connect"),
        }
    }

    let service_deadline = tokio::time::Instant::now() + DEVICE_SERVICES_TIMEOUT;
    loop {
        let is_conn = props
            .get(iface_name.clone(), "Connected")
            .await
            .ok()
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if !is_conn {
            anyhow::bail!("Device disconnected while resolving GATT services");
        }
        let resolved = props
            .get(iface_name.clone(), "ServicesResolved")
            .await
            .ok()
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        if resolved {
            return Ok(());
        }
        if tokio::time::Instant::now() >= service_deadline {
            let _ = tokio::time::timeout(
                Duration::from_secs(3),
                dev_proxy.call::<_, _, ()>("Disconnect", &()),
            )
            .await;
            anyhow::bail!("Timed out waiting for BlueZ ServicesResolved=true");
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn bind_device_characteristics(
    conn: &Connection,
    dev: &DiscoveredBleDevice,
    objects: &zbus::fdo::ManagedObjects,
    state: &Arc<RwLock<BleSharedState>>,
    want_trainer: bool,
    want_hr: bool,
) {
    let chars = find_device_characteristics(objects, &dev.object_path);

    if want_trainer && (dev.is_ftms || dev.is_cps) {
        if dev.is_ftms
            && let Some(cp_path) = chars.get(FTMS_CONTROL_POINT_UUID)
        {
            let mut cp_ok = false;
            if let Ok(cp_proxy) =
                zbus::Proxy::new(conn, BLUEZ_SERVICE, cp_path.clone(), GATT_CHAR_IFACE).await
            {
                let _ = cp_proxy.call::<_, _, ()>("StartNotify", &()).await;
            }
            if let Ok(req) = encode_request_control() {
                cp_ok = gatt_write_value(conn, cp_path, &req).await.is_ok();
            }
            if let Ok(start) = encode_start_or_resume() {
                let _ = gatt_write_value(conn, cp_path, &start).await;
            }
            let mut guard = state.write().await;
            guard.control_point = Some((conn.clone(), cp_path.clone()));
            guard.trainer_connected = true;
            guard.trainer_device_path = Some(dev.object_path.clone());
            tracing::info!(
                device = %dev.name,
                address = %dev.address,
                control_acquired = cp_ok,
                "Connected FTMS trainer control point"
            );
        }

        if let Some(ibd_path) = chars.get(FTMS_INDOOR_BIKE_DATA_UUID) {
            spawn_notify_listener(
                conn.clone(),
                ibd_path.clone(),
                dev.object_path.clone(),
                dev.name.clone(),
                NotifyKind::FtmsIndoorBike,
                Arc::clone(state),
            )
            .await;
        } else if let Some(cps_path) = chars.get(CYCLING_POWER_MEASUREMENT_UUID) {
            spawn_notify_listener(
                conn.clone(),
                cps_path.clone(),
                dev.object_path.clone(),
                dev.name.clone(),
                NotifyKind::CyclingPower,
                Arc::clone(state),
            )
            .await;
        }
    }

    if want_hr && dev.is_hr {
        if let Some(hr_path) = chars.get(HR_MEASUREMENT_UUID) {
            let now = Instant::now();
            {
                let mut guard = state.write().await;
                guard.hr_phase = HrConnectionPhase::Resolving;
                guard.hr_device_path = Some(dev.object_path.clone());
                guard.hr_device_address = Some(dev.address.clone());
                guard.hr_subscription_started_at = Some(now);
                guard.hr_last_seen = None;
                guard.sample.hr_bpm = None;
            }
            spawn_notify_listener(
                conn.clone(),
                hr_path.clone(),
                dev.object_path.clone(),
                dev.name.clone(),
                NotifyKind::HeartRate,
                Arc::clone(state),
            )
            .await;
        } else {
            let mut guard = state.write().await;
            clear_hr_state(&mut guard);
            tracing::warn!(
                device = %dev.name,
                address = %dev.address,
                "Heart Rate GATT characteristic missing after resolved connection"
            );
        }
    }

    if want_hr && dev.is_hr {
        if let (Some(control_path), Some(data_path)) =
            (chars.get(PMD_CONTROL_POINT_UUID), chars.get(PMD_DATA_UUID))
        {
            let mut guard = state.write().await;
            guard.pmd_control_point = Some((conn.clone(), control_path.clone()));
            guard.pmd_data_path = Some(data_path.clone());
        }
        if let Some(control_path) = chars.get(PMD_CONTROL_POINT_UUID) {
            spawn_pmd_control_listener(conn.clone(), control_path.clone(), Arc::clone(state)).await;
        }
        if let Some(data_path) = chars.get(PMD_DATA_UUID) {
            spawn_pmd_data_listener(conn.clone(), data_path.clone(), Arc::clone(state)).await;
        }
        if let Some(battery_path) = chars.get(BATTERY_LEVEL_UUID) {
            spawn_battery_listener(conn.clone(), battery_path.clone(), Arc::clone(state)).await;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NotifyKind {
    FtmsIndoorBike,
    CyclingPower,
    HeartRate,
}

impl NotifyKind {
    fn is_trainer(self) -> bool {
        matches!(self, Self::FtmsIndoorBike | Self::CyclingPower)
    }
}

fn clear_trainer_state(state: &mut BleSharedState) {
    state.trainer_connected = false;
    state.trainer_device_path = None;
    state.trainer_last_seen = None;
    state.last_crank_event = None;
    state.last_crank_changed_at = None;
    state.control_point = None;
    state.sample.watts = None;
    state.sample.cadence_rpm = None;
    state.sample.speed_kph = None;
}

fn clear_hr_state(state: &mut BleSharedState) {
    state.hr_phase = HrConnectionPhase::Disconnected;
    state.hr_device_path = None;
    state.hr_device_address = None;
    state.hr_last_seen = None;
    state.hr_subscription_started_at = None;
    state.sample.hr_bpm = None;
    state.live_stream.battery_pct = None;
    state.live_stream.ecg_running = false;
    state.live_stream.acc_running = false;
    state.live_stream.recent_hr_bpm.clear();
    state.live_stream.recent_rr_ms.clear();
    state.live_stream.recent_ecg_uv.clear();
    state.live_stream.recent_acc.clear();
}

fn clear_device_subscriptions(
    state: &mut BleSharedState,
    device_path: Option<&str>,
    trainer_only: bool,
) {
    let Some(device_path) = device_path else {
        return;
    };
    let prefix = format!("{device_path}/");
    let keys = state
        .subscribed_chars
        .iter()
        .filter(|(path, sub)| path.starts_with(&prefix) && sub.kind.is_trainer() == trainer_only)
        .map(|(path, _)| path.clone())
        .collect::<Vec<_>>();
    for key in keys {
        if let Some(subscription) = state.subscribed_chars.remove(&key) {
            subscription.abort_handle.abort();
        }
    }
}

async fn spawn_notify_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    device_path: String,
    device_name: String,
    kind: NotifyKind,
    state: Arc<RwLock<BleSharedState>>,
) {
    let key = char_path.as_str().to_string();
    let mut guard = state.write().await;
    if guard.subscribed_chars.contains_key(&key) {
        return;
    }

    guard.next_subscription_id = guard.next_subscription_id.wrapping_add(1);
    let subscription_id = guard.next_subscription_id;
    let listener_state = Arc::clone(&state);
    let listener_key = key.clone();
    let handle = tokio::spawn(async move {
        if let Err(err) = run_notify_listener(
            &conn,
            &char_path,
            &device_path,
            &device_name,
            kind,
            &listener_state,
        )
        .await
        {
            tracing::warn!(
                device = %device_name,
                characteristic = %listener_key,
                error = %err,
                "BLE GATT notify stream ended"
            );
        }
        let mut guard = listener_state.write().await;
        let is_current = guard
            .subscribed_chars
            .get(&listener_key)
            .is_some_and(|subscription| subscription.id == subscription_id);
        if !is_current {
            return;
        }
        guard.subscribed_chars.remove(&listener_key);
        if kind.is_trainer() {
            clear_trainer_state(&mut guard);
        } else {
            clear_hr_state(&mut guard);
        }
    });
    guard.subscribed_chars.insert(
        key,
        NotifySubscription {
            id: subscription_id,
            kind,
            abort_handle: handle.abort_handle(),
        },
    );
}

fn apply_notify_bytes_to_state(
    guard: &mut BleSharedState,
    kind: NotifyKind,
    bytes: &[u8],
    logged_first: &mut bool,
    device_name: &str,
    now: Instant,
) {
    match kind {
        NotifyKind::FtmsIndoorBike => {
            if let Ok(parsed) = parse_indoor_bike_data(bytes) {
                if let Some(w) = parsed.watts {
                    guard.sample.watts = Some(w);
                }
                if let Some(cad) = parsed.cadence_rpm {
                    guard.sample.cadence_rpm = Some(cad);
                }
                if let Some(spd) = parsed.speed_kph {
                    guard.sample.speed_kph = Some(spd);
                }
                if let Some(hr) = parsed.hr_bpm
                    && guard
                        .hr_last_seen
                        .is_none_or(|ts| now.saturating_duration_since(ts) > SAMPLE_STALE_AFTER)
                {
                    guard.sample.hr_bpm = Some(hr);
                }
                guard.trainer_last_seen = Some(now);
                guard.trainer_connected = true;
                if !*logged_first {
                    *logged_first = true;
                    tracing::info!(
                        device = %device_name,
                        watts = ?parsed.watts,
                        cadence = ?parsed.cadence_rpm,
                        speed_kph = ?parsed.speed_kph,
                        "Receiving FTMS Indoor Bike Data telemetry"
                    );
                }
            }
        }
        NotifyKind::CyclingPower => {
            if let Some(parsed) = parse_cycling_power_measurement(bytes) {
                guard.sample.watts = Some(parsed.watts);
                if let (Some(revs), Some(event_time)) =
                    (parsed.crank_revolutions, parsed.crank_event_time)
                {
                    let current = (revs, event_time);
                    if let Some(previous) = guard.last_crank_event {
                        if let Some(rpm) = cadence_from_crank_events(previous, current) {
                            guard.sample.cadence_rpm = Some(rpm);
                            guard.last_crank_changed_at = Some(now);
                        } else if guard.last_crank_changed_at.is_some_and(|changed_at| {
                            now.saturating_duration_since(changed_at) >= CRANK_STALE_AFTER
                        }) {
                            guard.sample.cadence_rpm = Some(0);
                        }
                    } else {
                        guard.last_crank_changed_at = Some(now);
                    }
                    guard.last_crank_event = Some(current);
                }
                guard.trainer_last_seen = Some(now);
                guard.trainer_connected = true;
                if !*logged_first {
                    *logged_first = true;
                    tracing::info!(
                        device = %device_name,
                        watts = parsed.watts,
                        cadence = ?guard.sample.cadence_rpm,
                        "Receiving BLE Cycling Power telemetry"
                    );
                }
            }
        }
        NotifyKind::HeartRate => {
            if let Some(measurement) = parse_heart_rate_measurement_with_rr(bytes) {
                guard.sample.hr_bpm = Some(measurement.bpm);
                guard.hr_last_seen = Some(now);
                guard.hr_phase = HrConnectionPhase::Receiving;
                if guard.live_stream.hr_requested {
                    guard.live_stream.recent_hr_bpm.push(measurement.bpm);
                    if guard.live_stream.recent_hr_bpm.len() > LIVE_HR_HISTORY_SAMPLES {
                        let excess =
                            guard.live_stream.recent_hr_bpm.len() - LIVE_HR_HISTORY_SAMPLES;
                        guard.live_stream.recent_hr_bpm.drain(0..excess);
                    }
                }
                if guard.live_stream.rr_requested && !measurement.rr_intervals_ms.is_empty() {
                    guard
                        .live_stream
                        .recent_rr_ms
                        .extend(measurement.rr_intervals_ms.iter().copied());
                    if guard.live_stream.recent_rr_ms.len() > LIVE_RR_HISTORY_SAMPLES {
                        let excess = guard.live_stream.recent_rr_ms.len() - LIVE_RR_HISTORY_SAMPLES;
                        guard.live_stream.recent_rr_ms.drain(0..excess);
                    }
                }
                if guard.hrv_measurement.phase == HrvMeasurementPhase::Measuring {
                    guard.hrv_measurement.hr_history_bpm.push(measurement.bpm);
                    if guard.hrv_measurement.hr_history_bpm.len() > LIVE_HR_HISTORY_SAMPLES {
                        let excess =
                            guard.hrv_measurement.hr_history_bpm.len() - LIVE_HR_HISTORY_SAMPLES;
                        guard.hrv_measurement.hr_history_bpm.drain(0..excess);
                    }
                    guard
                        .hrv_measurement
                        .rr_intervals_ms
                        .extend(measurement.rr_intervals_ms);
                    if guard.hrv_measurement.rr_intervals_ms.len() > LIVE_RR_HISTORY_SAMPLES {
                        let excess =
                            guard.hrv_measurement.rr_intervals_ms.len() - LIVE_RR_HISTORY_SAMPLES;
                        guard.hrv_measurement.rr_intervals_ms.drain(0..excess);
                    }
                }
                if !*logged_first {
                    *logged_first = true;
                    tracing::info!(
                        device = %device_name,
                        hr_bpm = measurement.bpm,
                        "Receiving BLE Heart Rate telemetry"
                    );
                }
            }
        }
    }
}

async fn apply_notify_bytes(
    state: &Arc<RwLock<BleSharedState>>,
    kind: NotifyKind,
    bytes: &[u8],
    logged_first: &mut bool,
    device_name: &str,
) {
    let mut guard = state.write().await;
    apply_notify_bytes_to_state(
        &mut guard,
        kind,
        bytes,
        logged_first,
        device_name,
        Instant::now(),
    );
}

async fn run_notify_listener(
    conn: &Connection,
    char_path: &OwnedObjectPath,
    device_path: &str,
    device_name: &str,
    kind: NotifyKind,
    state: &Arc<RwLock<BleSharedState>>,
) -> anyhow::Result<()> {
    let props = PropertiesProxy::builder(conn)
        .destination(BLUEZ_SERVICE)?
        .path(char_path.clone())?
        .build()
        .await?;
    let mut stream = props.receive_properties_changed().await?;

    let char_proxy =
        zbus::Proxy::new(conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await?;
    char_proxy.call::<_, _, ()>("StartNotify", &()).await?;

    {
        let mut guard = state.write().await;
        if kind.is_trainer() {
            guard.trainer_connected = true;
            guard.trainer_device_path = Some(device_path.to_string());
            guard.trainer_last_seen = Some(Instant::now());
        } else {
            guard.hr_phase = HrConnectionPhase::Subscribed;
            guard.hr_device_path = Some(device_path.to_string());
            guard.hr_subscription_started_at = Some(Instant::now());
            guard.hr_last_seen = None;
        }
    }
    tracing::info!(
        device = %device_name,
        characteristic = %char_path.as_str(),
        "Subscribed BLE GATT notifications"
    );

    let mut logged_first = false;
    if let Ok(char_iface) = zbus::names::InterfaceName::try_from(GATT_CHAR_IFACE)
        && let Ok(initial_val) = props.get(char_iface, "Value").await
    {
        let initial_bytes = extract_byte_array(&Value::from(initial_val));
        if !initial_bytes.is_empty() {
            apply_notify_bytes(state, kind, &initial_bytes, &mut logged_first, device_name).await;
        }
    }

    while let Some(signal) = stream.next().await {
        let Ok(args) = signal.args() else {
            continue;
        };
        let changed = args.changed_properties();
        let Some(val) = changed.get("Value") else {
            continue;
        };
        let bytes = extract_byte_array(val);
        if bytes.is_empty() {
            continue;
        }
        apply_notify_bytes(state, kind, &bytes, &mut logged_first, device_name).await;
    }

    Ok(())
}

async fn spawn_pmd_control_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    _state: Arc<RwLock<BleSharedState>>,
) {
    let props_builder = match PropertiesProxy::builder(&conn).destination(BLUEZ_SERVICE) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props_builder = match props_builder.path(char_path.clone()) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props = match props_builder.build().await {
        Ok(props) => props,
        Err(_) => return,
    };
    let mut stream = match props.receive_properties_changed().await {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let char_proxy =
        match zbus::Proxy::new(&conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await {
            Ok(proxy) => proxy,
            Err(_) => return,
        };
    if char_proxy
        .call::<_, _, ()>("StartNotify", &())
        .await
        .is_err()
    {
        return;
    }
    tokio::spawn(async move { while let Some(_signal) = stream.next().await {} });
}

async fn spawn_pmd_data_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    state: Arc<RwLock<BleSharedState>>,
) {
    let props_builder = match PropertiesProxy::builder(&conn).destination(BLUEZ_SERVICE) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props_builder = match props_builder.path(char_path.clone()) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props = match props_builder.build().await {
        Ok(props) => props,
        Err(_) => return,
    };
    let mut stream = match props.receive_properties_changed().await {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let char_proxy =
        match zbus::Proxy::new(&conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await {
            Ok(proxy) => proxy,
            Err(_) => return,
        };
    if char_proxy
        .call::<_, _, ()>("StartNotify", &())
        .await
        .is_err()
    {
        return;
    }
    tokio::spawn(async move {
        while let Some(signal) = stream.next().await {
            let Ok(args) = signal.args() else {
                continue;
            };
            let Some(val) = args.changed_properties().get("Value") else {
                continue;
            };
            let bytes = extract_byte_array(val);
            let mut guard = state.write().await;
            if let Some(samples) = parse_polar_ecg_frame(&bytes) {
                guard.live_stream.ecg_running =
                    guard.live_stream.ecg_requested || guard.hrv_measurement.ecg_running;
                if guard.live_stream.ecg_requested
                    || guard.hrv_measurement.phase == HrvMeasurementPhase::Measuring
                {
                    guard
                        .live_stream
                        .recent_ecg_uv
                        .extend(samples.iter().copied());
                    if guard.live_stream.recent_ecg_uv.len() > LIVE_ECG_HISTORY_SAMPLES {
                        let excess =
                            guard.live_stream.recent_ecg_uv.len() - LIVE_ECG_HISTORY_SAMPLES;
                        guard.live_stream.recent_ecg_uv.drain(0..excess);
                    }
                }
                if guard.hrv_measurement.phase == HrvMeasurementPhase::Measuring {
                    guard.hrv_measurement.ecg_available = true;
                    guard.hrv_measurement.ecg_samples_uv.extend(samples);
                    if guard.hrv_measurement.ecg_samples_uv.len() > LIVE_ECG_HISTORY_SAMPLES {
                        let excess =
                            guard.hrv_measurement.ecg_samples_uv.len() - LIVE_ECG_HISTORY_SAMPLES;
                        guard.hrv_measurement.ecg_samples_uv.drain(0..excess);
                    }
                }
                continue;
            }
            if let Some(samples) = parse_polar_acc_frame(&bytes) {
                guard.live_stream.acc_running = guard.live_stream.acc_requested;
                if guard.live_stream.acc_requested {
                    guard
                        .live_stream
                        .recent_acc
                        .extend(
                            samples
                                .into_iter()
                                .map(|sample| ProtocolAccelerometerSample {
                                    x_mg: sample.x_mg,
                                    y_mg: sample.y_mg,
                                    z_mg: sample.z_mg,
                                }),
                        );
                    if guard.live_stream.recent_acc.len() > 300 {
                        let excess = guard.live_stream.recent_acc.len() - 300;
                        guard.live_stream.recent_acc.drain(0..excess);
                    }
                }
            }
        }
    });
}

async fn spawn_battery_listener(
    conn: Connection,
    char_path: OwnedObjectPath,
    state: Arc<RwLock<BleSharedState>>,
) {
    let props_builder = match PropertiesProxy::builder(&conn).destination(BLUEZ_SERVICE) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props_builder = match props_builder.path(char_path.clone()) {
        Ok(builder) => builder,
        Err(_) => return,
    };
    let props = match props_builder.build().await {
        Ok(props) => props,
        Err(_) => return,
    };
    let mut stream = match props.receive_properties_changed().await {
        Ok(stream) => stream,
        Err(_) => return,
    };
    let char_proxy =
        match zbus::Proxy::new(&conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await {
            Ok(proxy) => proxy,
            Err(_) => return,
        };
    let _ = char_proxy.call::<_, _, ()>("StartNotify", &()).await;

    if let Ok(char_iface) = zbus::names::InterfaceName::try_from(GATT_CHAR_IFACE)
        && let Ok(initial_val) = props.get(char_iface, "Value").await
    {
        let bytes = extract_byte_array(&Value::from(initial_val));
        if let Some(&battery_pct) = bytes.first() {
            let mut guard = state.write().await;
            guard.live_stream.battery_pct = Some(battery_pct.min(100));
        }
    }

    tokio::spawn(async move {
        while let Some(signal) = stream.next().await {
            let Ok(args) = signal.args() else {
                continue;
            };
            let Some(val) = args.changed_properties().get("Value") else {
                continue;
            };
            let bytes = extract_byte_array(val);
            if let Some(&battery_pct) = bytes.first() {
                let mut guard = state.write().await;
                guard.live_stream.battery_pct = Some(battery_pct.min(100));
            }
        }
    });
}

async fn gatt_write_value(
    conn: &Connection,
    char_path: &OwnedObjectPath,
    payload: &[u8],
) -> anyhow::Result<()> {
    let char_proxy =
        zbus::Proxy::new(conn, BLUEZ_SERVICE, char_path.clone(), GATT_CHAR_IFACE).await?;
    let mut options: HashMap<&str, Value<'_>> = HashMap::new();
    options.insert("type", Value::from("request"));
    tokio::time::timeout(
        Duration::from_secs(2),
        char_proxy.call::<_, _, ()>("WriteValue", &(payload, options)),
    )
    .await??;
    Ok(())
}

fn find_first_adapter(objects: &zbus::fdo::ManagedObjects) -> Option<OwnedObjectPath> {
    let iface: zbus::names::InterfaceName<'_> = ADAPTER_IFACE.try_into().ok()?;
    objects
        .iter()
        .find(|(_, ifaces)| ifaces.contains_key(&iface))
        .map(|(path, _)| path.clone())
}

fn extract_relevant_devices(objects: &zbus::fdo::ManagedObjects) -> Vec<DiscoveredBleDevice> {
    let Ok(dev_iface) = zbus::names::InterfaceName::try_from(DEVICE_IFACE) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (path, ifaces) in objects {
        let Some(props) = ifaces.get(&dev_iface) else {
            continue;
        };
        let uuids = extract_string_array(props.get("UUIDs"))
            .into_iter()
            .map(|u| u.to_ascii_lowercase())
            .collect::<Vec<_>>();
        let is_ftms = uuids.iter().any(|u| u == FTMS_SERVICE_UUID);
        let is_cps = uuids.iter().any(|u| u == CYCLING_POWER_SERVICE_UUID);
        let is_hr = uuids.iter().any(|u| u == HR_SERVICE_UUID);
        if !is_ftms && !is_cps && !is_hr {
            continue;
        }

        let address = extract_string(props.get("Address")).unwrap_or_default();
        let name = extract_string(props.get("Name"))
            .or_else(|| extract_string(props.get("Alias")))
            .unwrap_or_else(|| address.clone());
        let connected = props
            .get("Connected")
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);

        out.push(DiscoveredBleDevice {
            object_path: path.as_str().to_string(),
            address,
            name,
            connected,
            is_ftms,
            is_cps,
            is_hr,
        });
    }
    out
}

fn find_device_characteristics(
    objects: &zbus::fdo::ManagedObjects,
    device_path: &str,
) -> HashMap<String, OwnedObjectPath> {
    let mut map = HashMap::new();
    let Ok(char_iface) = zbus::names::InterfaceName::try_from(GATT_CHAR_IFACE) else {
        return map;
    };

    let prefix = format!("{device_path}/");
    for (path, ifaces) in objects {
        if !path.as_str().starts_with(&prefix) {
            continue;
        }
        let Some(props) = ifaces.get(&char_iface) else {
            continue;
        };
        if let Some(uuid) = extract_string(props.get("UUID")) {
            map.insert(uuid.to_ascii_lowercase(), path.clone());
        }
    }
    map
}

fn extract_string(val: Option<&OwnedValue>) -> Option<String> {
    let v = val?;
    let s: &str = v.downcast_ref().ok()?;
    Some(s.to_string())
}

fn extract_string_array(val: Option<&OwnedValue>) -> Vec<String> {
    let Some(v) = val else {
        return Vec::new();
    };
    Vec::<String>::try_from(v.clone()).unwrap_or_default()
}

fn extract_byte_array(val: &Value<'_>) -> Vec<u8> {
    match val {
        Value::Array(arr) => arr
            .iter()
            .filter_map(|item| match item {
                Value::U8(b) => Some(*b),
                _ => None,
            })
            .collect(),
        Value::Value(inner) => extract_byte_array(inner),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicU64;
    use std::time::{Duration, Instant};
    use tokio::sync::{Notify, RwLock, watch};

    use super::{
        BleSharedState, BleTransport, CRANK_STALE_AFTER, DeviceReconnectBackoff,
        HR_FIRST_PACKET_TIMEOUT, HR_NOTIFICATION_STALE_AFTER, HrConnectionPhase, HrWatchdogReason,
        HrvMeasurementPhase, HrvMeasurementRuntime, LiveStreamKind, NotifyKind, SAMPLE_STALE_AFTER,
        apply_notify_bytes_to_state, clear_hr_state, clear_trainer_state, extract_byte_array,
    };
    use zbus::zvariant::Value;

    #[tokio::test]
    async fn control_write_is_retryable_when_ftms_control_point_is_missing() {
        let (cp_tx, mut cp_rx) = watch::channel(None);
        let transport = BleTransport {
            state: Arc::new(RwLock::new(BleSharedState::default())),
            scan_notify: Arc::new(Notify::new()),
            cp_tx,
            cp_seq: Arc::new(AtomicU64::new(0)),
        };

        match transport.write_control_point(vec![0x05, 0xc8, 0x00]).await {
            Ok(()) => panic!("missing FTMS control point unexpectedly wrote successfully"),
            Err(err) => assert!(err.to_string().contains("control point")),
        }
        assert!(cp_rx.borrow_and_update().is_none());
    }

    #[test]
    fn extract_byte_array_unwraps_direct_and_variant_arrays() {
        let direct = Value::from(vec![68u8, 0, 120, 0]);
        assert_eq!(extract_byte_array(&direct), vec![68, 0, 120, 0]);

        let wrapped = Value::Value(Box::new(Value::from(vec![0x06u8, 142])));
        assert_eq!(extract_byte_array(&wrapped), vec![0x06, 142]);
    }

    #[test]
    fn reconnect_backoff_caps_and_resets() {
        let now = Instant::now();
        let mut backoff = DeviceReconnectBackoff::default();
        assert!(backoff.is_ready(now));

        assert_eq!(backoff.record_failure(now), Duration::from_secs(5));
        assert!(!backoff.is_ready(now));
        assert!(backoff.is_ready(now + Duration::from_secs(5)));

        assert_eq!(
            backoff.record_failure(now + Duration::from_secs(5)),
            Duration::from_secs(10)
        );
        for _ in 0..8 {
            backoff.record_failure(now + Duration::from_secs(100));
        }
        assert_eq!(
            backoff.record_failure(now + Duration::from_secs(100)),
            Duration::from_secs(60)
        );

        backoff.record_success();
        assert!(backoff.is_ready(now));
    }

    #[test]
    fn heart_rate_watchdog_requires_a_valid_first_packet_and_fresh_packets() {
        let t0 = Instant::now();
        let mut state = BleSharedState {
            hr_phase: HrConnectionPhase::Subscribed,
            hr_subscription_started_at: Some(t0),
            ..BleSharedState::default()
        };
        assert_eq!(state.hr_watchdog_reason(t0), None);
        assert_eq!(
            state.hr_watchdog_reason(t0 + HR_FIRST_PACKET_TIMEOUT),
            Some(HrWatchdogReason::NoFirstPacket)
        );

        state.hr_phase = HrConnectionPhase::Receiving;
        state.hr_subscription_started_at = None;
        state.hr_last_seen = Some(t0);
        assert_eq!(state.hr_watchdog_reason(t0), None);
        assert_eq!(
            state.hr_watchdog_reason(t0 + HR_NOTIFICATION_STALE_AFTER),
            Some(HrWatchdogReason::StalePackets)
        );
    }

    #[test]
    fn valid_heart_rate_packet_is_the_only_hr_connected_transition() {
        let t0 = Instant::now();
        let mut state = BleSharedState {
            hr_phase: HrConnectionPhase::Subscribed,
            hr_subscription_started_at: Some(t0),
            ..BleSharedState::default()
        };

        assert!(!state.hr_status_is_connected(t0));
        let mut logged_first = false;
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::HeartRate,
            &[0x06, 152],
            &mut logged_first,
            "Polar H10",
            t0,
        );
        assert_eq!(state.hr_phase, HrConnectionPhase::Receiving);
        assert!(state.hr_status_is_connected(t0));
        assert_eq!(state.sample.hr_bpm, Some(152));
    }

    #[test]
    fn resting_hrv_completes_with_rmssd_and_averages_hr() {
        let t0 = Instant::now();
        let rr = (0..120)
            .map(|index| if index % 2 == 0 { 1000 } else { 900 })
            .collect();
        let mut state = BleSharedState {
            hrv_measurement: HrvMeasurementRuntime {
                phase: HrvMeasurementPhase::Measuring,
                started_at: Some(t0),
                duration_s: 300,
                rr_intervals_ms: rr,
                hr_history_bpm: Vec::new(),
                ecg_samples_uv: Vec::new(),
                ecg_available: false,
                ecg_running: false,
                rmssd_ms: None,
                average_hr_bpm: None,
            },
            ..BleSharedState::default()
        };

        let status = state.hrv_status(t0 + Duration::from_secs(300));
        assert_eq!(status.phase, HrvMeasurementPhase::Complete);
        assert_eq!(status.rr_count, 120);
        assert_eq!(status.rmssd_ms, Some(100));
        assert_eq!(status.average_hr_bpm, Some(63));
    }

    #[test]
    fn live_ecg_stream_and_hrv_ecg_share_pm_demand() {
        let mut state = BleSharedState::default();
        state.set_live_streams(&[LiveStreamKind::Ecg], true);
        state.hrv_measurement.ecg_running = true;
        assert!(state.live_stream.ecg_requested);
        assert!(state.hrv_measurement.ecg_running);

        state.set_live_streams(&[LiveStreamKind::Ecg], false);
        assert!(!state.live_stream.ecg_requested);
        assert!(state.hrv_measurement.ecg_running);
    }

    #[test]
    fn resting_hrv_reports_insufficient_data_without_enough_rr_intervals() {
        let t0 = Instant::now();
        let mut state = BleSharedState {
            hrv_measurement: HrvMeasurementRuntime {
                phase: HrvMeasurementPhase::Measuring,
                started_at: Some(t0),
                duration_s: 300,
                rr_intervals_ms: vec![1000; 119],
                hr_history_bpm: Vec::new(),
                ecg_samples_uv: Vec::new(),
                ecg_available: false,
                ecg_running: false,
                rmssd_ms: None,
                average_hr_bpm: None,
            },
            ..BleSharedState::default()
        };

        let status = state.hrv_status(t0 + Duration::from_secs(300));
        assert_eq!(status.phase, HrvMeasurementPhase::InsufficientData);
        assert_eq!(status.rmssd_ms, None);
    }

    #[test]
    fn disconnect_clears_stale_sensor_samples() {
        let mut state = BleSharedState {
            trainer_connected: true,
            hr_phase: HrConnectionPhase::Receiving,
            ..BleSharedState::default()
        };
        state.sample.watts = Some(240);
        state.sample.cadence_rpm = Some(92);
        state.sample.speed_kph = Some(33.5);
        state.sample.hr_bpm = Some(158);
        state.live_stream.battery_pct = Some(100);

        clear_trainer_state(&mut state);
        assert!(!state.trainer_connected);
        assert_eq!(state.sample.watts, None);
        assert_eq!(state.sample.cadence_rpm, None);
        assert_eq!(state.sample.speed_kph, None);
        assert_eq!(state.sample.hr_bpm, Some(158));

        clear_hr_state(&mut state);
        assert_eq!(state.hr_phase, HrConnectionPhase::Disconnected);
        assert_eq!(state.sample.hr_bpm, None);
        assert_eq!(state.live_stream.battery_pct, None);
    }

    #[test]
    fn cycling_power_cadence_holds_between_ticks_and_zeros_after_stale_timeout() {
        let mut state = BleSharedState::default();
        let mut logged_first = false;
        let t0 = Instant::now();

        let p1 = [0x20, 0x00, 0xc8, 0x00, 10, 0, 0, 0];
        let p2 = [0x20, 0x00, 0xc8, 0x00, 11, 0, 0, 4]; // +1 rev in 1024 ticks = 60 rpm
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::CyclingPower,
            &p1,
            &mut logged_first,
            "PowerMeter",
            t0,
        );
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::CyclingPower,
            &p2,
            &mut logged_first,
            "PowerMeter",
            t0 + Duration::from_secs(1),
        );
        assert_eq!(state.sample.watts, Some(200));
        assert_eq!(state.sample.cadence_rpm, Some(60));

        // Repeated crank event 250ms later must NOT drop cadence to 0
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::CyclingPower,
            &p2,
            &mut logged_first,
            "PowerMeter",
            t0 + Duration::from_millis(1250),
        );
        assert_eq!(state.sample.cadence_rpm, Some(60));

        // Repeated crank event after CRANK_STALE_AFTER drops cadence cleanly to 0
        apply_notify_bytes_to_state(
            &mut state,
            NotifyKind::CyclingPower,
            &p2,
            &mut logged_first,
            "PowerMeter",
            t0 + Duration::from_secs(1) + CRANK_STALE_AFTER,
        );
        assert_eq!(state.sample.cadence_rpm, Some(0));
    }

    #[test]
    fn snapshot_sample_clears_stale_trainer_and_hr_readings() {
        let t0 = Instant::now();
        let mut state = BleSharedState {
            trainer_last_seen: Some(t0),
            hr_last_seen: Some(t0 + Duration::from_secs(4)),
            hr_phase: HrConnectionPhase::Receiving,
            last_crank_event: Some((10, 0)),
            last_crank_changed_at: Some(t0),
            trainer_connected: true,
            ..BleSharedState::default()
        };
        state.sample.watts = Some(210);
        state.sample.cadence_rpm = Some(90);
        state.sample.speed_kph = Some(32.0);
        state.sample.hr_bpm = Some(152);

        // At +3s (CRANK_STALE_AFTER), trainer still fresh but cadence zeroes
        let at_3s = state.snapshot_sample(t0 + CRANK_STALE_AFTER);
        assert_eq!(at_3s.watts, Some(210));
        assert_eq!(at_3s.cadence_rpm, Some(0));
        assert_eq!(at_3s.hr_bpm, Some(152));

        // At +7s (trainer stale >6s, HR still within 6s from t0+4s)
        let at_7s = state.snapshot_sample(t0 + SAMPLE_STALE_AFTER + Duration::from_secs(1));
        assert_eq!(at_7s.watts, None);
        assert_eq!(at_7s.cadence_rpm, None);
        assert_eq!(at_7s.speed_kph, None);
        assert_eq!(at_7s.hr_bpm, Some(152));

        // At +11s (both trainer and HR stale)
        let at_11s = state.snapshot_sample(t0 + SAMPLE_STALE_AFTER + Duration::from_secs(5));
        assert_eq!(at_11s.hr_bpm, None);
    }
}
</file>

</files>
