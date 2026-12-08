//! DAG validation and atomic task management for automation/tasks.json.

use std::collections::{BTreeMap, HashMap, HashSet};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roadmap_doc: Option<String>,
    pub title: String,
    pub status: String,
    pub depends_on: Vec<String>,
    pub verify_cmd: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TasksFile {
    pub tasks: Vec<TaskEntry>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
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

fn find_next_task_in_scope<'a>(
    scoped: &[&'a TaskEntry],
    by_id: &HashMap<String, &'a TaskEntry>,
) -> Option<&'a TaskEntry> {
    let candidates = scoped
        .iter()
        .copied()
        .filter(|t| t.status == "in_progress")
        .chain(scoped.iter().copied().filter(|t| t.status == "pending"));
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
    milestone: Option<&str>,
) -> Result<i32> {
    let root = repo_root()?;
    let data = load_tasks_from(&root.join("automation/tasks.json"))?;
    let by_id = validate_dag(&data.tasks)?;

    if validate {
        let done_count = data.tasks.iter().filter(|t| t.status == "done").count();
        println!("DAG valid: {} tasks ({done_count} done).", data.tasks.len());
        return Ok(0);
    }

    let scoped: Vec<&TaskEntry> = match milestone {
        Some(m) => {
            let matches: Vec<&TaskEntry> = data
                .tasks
                .iter()
                .filter(|t| t.milestone.as_deref() == Some(m))
                .collect();
            if matches.is_empty() {
                bail!("No tasks found for milestone '{m}'");
            }
            matches
        }
        None => data.tasks.iter().collect(),
    };

    if all {
        for t in &scoped {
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

    let next = find_next_task_in_scope(&scoped, &by_id);
    let all_done = scoped.iter().all(|t| t.status == "done");
    let blocked: Vec<&TaskEntry> = scoped
        .iter()
        .copied()
        .filter(|t| t.status == "blocked")
        .collect();

    if let Some(f) = field {
        match f {
            "done" => println!("{}", if all_done { "true" } else { "false" }),
            "id" => println!("{}", next.map(|t| t.id.as_str()).unwrap_or("")),
            "title" => println!("{}", next.map(|t| t.title.as_str()).unwrap_or("")),
            "roadmap_doc" => println!(
                "{}",
                next.and_then(|t| t.roadmap_doc.as_deref()).unwrap_or("")
            ),
            other => bail!(
                "Unsupported --field '{other}' (expected 'done', 'id', 'title', or 'roadmap_doc')"
            ),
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
            milestone: None,
            roadmap_doc: None,
            title: format!("Title {id}"),
            status: status.into(),
            depends_on: deps.iter().map(|s| (*s).to_owned()).collect(),
            verify_cmd: "true".into(),
            notes: None,
            updated_at: None,
            extra: BTreeMap::new(),
        }
    }

    #[test]
    fn dag_validation_detects_cycles_and_finds_ready_task() {
        let tasks = vec![mk_task("A", "done", &[]), mk_task("B", "pending", &["A"])];
        let by_id = validate_dag(&tasks).unwrap_or_else(|_| unreachable!());
        let scoped: Vec<&TaskEntry> = tasks.iter().collect();
        assert_eq!(
            find_next_task_in_scope(&scoped, &by_id).map(|t| t.id.as_str()),
            Some("B")
        );

        let cyclic = vec![
            mk_task("A", "pending", &["B"]),
            mk_task("B", "pending", &["A"]),
        ];
        assert!(validate_dag(&cyclic).is_err());
    }

    #[test]
    fn milestone_filter_resolves_cross_milestone_deps_and_done_state() {
        let mut m11 = mk_task("M11-04", "done", &[]);
        m11.milestone = Some("M11".into());
        let mut r0_1 = mk_task("R0-01", "done", &["M11-04"]);
        r0_1.milestone = Some("R0".into());
        r0_1.roadmap_doc = Some("docs/roadmap/01-contracts-and-codegen.md".into());
        let mut r0_2 = mk_task("R0-02", "pending", &["R0-01"]);
        r0_2.milestone = Some("R0".into());
        r0_2.roadmap_doc = Some("docs/roadmap/01-contracts-and-codegen.md".into());
        let mut r1_1 = mk_task("R1-01", "pending", &["R0-02"]);
        r1_1.milestone = Some("R1".into());

        let tasks = vec![m11, r0_1, r0_2, r1_1];
        let by_id = validate_dag(&tasks).unwrap_or_else(|_| unreachable!());

        let r0_scope: Vec<&TaskEntry> = tasks
            .iter()
            .filter(|t| t.milestone.as_deref() == Some("R0"))
            .collect();
        let next_r0 = find_next_task_in_scope(&r0_scope, &by_id);
        assert_eq!(next_r0.map(|t| t.id.as_str()), Some("R0-02"));
        assert_eq!(
            next_r0.and_then(|t| t.roadmap_doc.as_deref()),
            Some("docs/roadmap/01-contracts-and-codegen.md")
        );
        assert!(!r0_scope.iter().all(|t| t.status == "done"));

        let r1_scope: Vec<&TaskEntry> = tasks
            .iter()
            .filter(|t| t.milestone.as_deref() == Some("R1"))
            .collect();
        assert!(find_next_task_in_scope(&r1_scope, &by_id).is_none());

        let m11_scope: Vec<&TaskEntry> = tasks
            .iter()
            .filter(|t| t.milestone.as_deref() == Some("M11"))
            .collect();
        assert!(m11_scope.iter().all(|t| t.status == "done"));
    }
}
