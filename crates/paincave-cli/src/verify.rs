//! Repository verification gate: secret/PII hygiene, DAG, SQLite migrations, Rust workspace, WASM builds.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use regex::Regex;
use rusqlite::Connection;
use walkdir::WalkDir;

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
        if rel == "package-lock.json" || rel == "Cargo.lock" {
            continue;
        }
        let is_example = rel.ends_with(".example");
        if !is_example && forbidden_files.is_match(rel) {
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
            if !is_example {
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
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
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

fn is_source_file(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("rs" | "ts" | "tsx" | "js" | "jsx" | "css" | "scss" | "html" | "vue" | "svelte")
    )
}

fn is_excluded_size_guard_path(path: &Path) -> bool {
    path.components().any(|component| {
        matches!(
            component,
            Component::Normal(name)
                if matches!(
                    name.to_str(),
                    Some("generated" | "pkg" | "dist" | "node_modules" | "fixtures")
                )
        )
    })
}

fn check_source_file_sizes_for_entries(
    root: &Path,
    entries: &[(&str, PathBuf)],
) -> Result<Vec<String>> {
    let mut warnings = Vec::new();
    for (status, path) in entries {
        if !is_source_file(path) || is_excluded_size_guard_path(path) {
            continue;
        }
        let full_path = root.join(path);
        let Ok(text) = fs::read_to_string(&full_path) else {
            continue;
        };
        let loc = text.lines().count();
        let is_new = status.contains('A') || status.contains('?');
        if is_new && loc > 800 {
            bail!(
                "New source file exceeds the 800 LOC hard limit: {} ({} LOC)",
                path.display(),
                loc
            );
        } else if loc > 450 {
            warnings.push(format!(
                "{} is {} LOC (>450); consider splitting this source file.",
                path.display(),
                loc
            ));
        }
    }
    Ok(warnings)
}

fn check_source_file_sizes(root: &Path) -> Result<()> {
    let output = Command::new("git")
        .args(["status", "--porcelain=v1", "-z", "--", "apps", "packages"])
        .current_dir(root)
        .output()
        .context("Checking changed apps/packages files")?;
    if !output.status.success() {
        bail!("git status failed");
    }
    let mut parsed: Vec<(String, PathBuf)> = Vec::new();
    for entry in output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|v| !v.is_empty())
    {
        let entry = String::from_utf8_lossy(entry);
        if entry.len() < 4 {
            continue;
        }
        parsed.push((entry[..2].to_owned(), PathBuf::from(&entry[3..])));
    }
    let refs: Vec<(&str, PathBuf)> = parsed
        .iter()
        .map(|(status, path)| (status.as_str(), path.clone()))
        .collect();
    for warning in check_source_file_sizes_for_entries(root, &refs)? {
        eprintln!("  WARNING: {warning}");
    }
    Ok(())
}

fn run_fast(root: &Path) -> Result<()> {
    println!("==> Fast verify: checking public-repo secret & PII hygiene");
    scan_public_repo_hygiene(root)?;
    println!("==> Fast verify: checking apps/packages source file size");
    check_source_file_sizes(root)?;
    Ok(())
}

fn snapshot_directory(dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut snapshot = BTreeMap::new();
    if !dir.exists() {
        return Ok(snapshot);
    }
    for entry in WalkDir::new(dir) {
        let entry = entry.with_context(|| format!("Walking {}", dir.display()))?;
        if entry.file_type().is_file() {
            let rel = entry
                .path()
                .strip_prefix(dir)
                .unwrap_or_else(|_| entry.path())
                .to_path_buf();
            let bytes = fs::read(entry.path())
                .with_context(|| format!("Reading {}", entry.path().display()))?;
            snapshot.insert(rel, bytes);
        }
    }
    Ok(snapshot)
}

fn verify_generated_contracts(root: &Path) -> Result<()> {
    println!("==> [strict] Verifying packages/contracts/generated is up-to-date");
    let generated_dir = root.join("packages/contracts/generated");
    let before = snapshot_directory(&generated_dir)?;
    let code = crate::export_contracts::run().context("Exporting generated contracts")?;
    if code != 0 {
        bail!("Contract export failed with exit code {code}");
    }
    let after = snapshot_directory(&generated_dir)?;
    if before != after {
        bail!(
            "packages/contracts/generated is out of date; run `cargo run -p paincave-cli -- export-contracts`"
        );
    }
    println!("    Generated contracts are up-to-date.");
    Ok(())
}

fn scan_public_repo_hygiene(root: &Path) -> Result<()> {
    let out = Command::new("git")
        .args(["ls-files"])
        .current_dir(root)
        .output()?;
    if !out.status.success() {
        bail!("git ls-files failed");
    }
    let tracked: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(ToOwned::to_owned)
        .collect();
    let violations = scan_tracked_files(root, &tracked)?;
    if !violations.is_empty() {
        for violation in &violations {
            eprintln!("  - {violation}");
        }
        bail!("Public-repo security hygiene violations found");
    }
    println!(
        "    Scanned {} tracked files: zero secrets or PII leaks.",
        tracked.len()
    );
    Ok(())
}

pub fn run(strict: bool) -> Result<()> {
    let root = repo_root()?;
    if std::env::var_os("PAINCAVE_VERIFY_FAST").is_some() {
        return run_fast(&root);
    }

    println!("==> [1/6] Checking public-repo secret & PII hygiene");
    scan_public_repo_hygiene(&root)?;

    println!("==> [2/6] Checking apps/packages source file size");
    check_source_file_sizes(&root)?;

    println!("==> [3/6] Validating autonomous task DAG (automation/tasks.json)");
    let (total_tasks, done_tasks) = validate_dag_at(&root.join("automation/tasks.json"))?;
    println!("DAG valid: {total_tasks} tasks ({done_tasks} done).");

    println!("==> [4/6] Validating D1 SQLite migrations");
    let count = validate_migrations(&root.join("crates/paincave-worker/migrations"))?;
    println!("    Validated {count} migration file(s) cleanly in SQLite.");

    println!("==> [5/6] Checking Rust workspace (fmt, clippy, native tests)");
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
    if strict {
        verify_generated_contracts(&root)?;
    }

    println!("==> [6/6] Checking WASM crates (paincave-worker & paincave-web)");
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
        let trunk_cache_populated = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(".cache/trunk"))
            .and_then(|dir| fs::read_dir(dir).ok())
            .is_some_and(|mut entries| entries.next().is_some());
        let trunk_args =
            if root.join("crates/paincave-web/Cargo.toml").exists() && trunk_cache_populated {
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
        fs::create_dir_all(dir.path().join("src")).unwrap_or_else(|_| unreachable!());
        fs::write(dir.path().join("src/main.rs"), "fn main() {}\n")
            .unwrap_or_else(|_| unreachable!());
        fs::write(
            dir.path().join("bad.txt"),
            concat!(
                "path=/",
                "home/u/project\n",
                "tok=sk-",
                "live-1234567890abcdef1234\n"
            ),
        )
        .unwrap_or_else(|_| unreachable!());
        let paths = vec![
            "src/main.rs".to_owned(),
            "bad.txt".to_owned(),
            ".dev.vars".to_owned(),
        ];
        let violations = scan_tracked_files(dir.path(), &paths).unwrap_or_else(|_| unreachable!());
        assert_eq!(violations.len(), 3);
    }

    #[test]
    fn file_size_guard_warns_above_450_and_blocks_new_files_above_800() {
        let dir = tempdir().unwrap_or_else(|_| unreachable!());
        let mk_lines = |count: usize| "const x = 1;\n".repeat(count);

        let warn_rel = PathBuf::from("apps/web/src/warn.ts");
        let block_rel = PathBuf::from("apps/web/src/too_big.ts");
        let mod_rel = PathBuf::from("apps/web/src/existing.ts");
        let json_rel = PathBuf::from("apps/web/src/locales/fr-CA.json");
        let gen_rel = PathBuf::from("packages/contracts/generated/types/Big.ts");

        for rel in [&warn_rel, &block_rel, &mod_rel, &json_rel, &gen_rel] {
            if let Some(parent) = dir.path().join(rel).parent() {
                fs::create_dir_all(parent).unwrap_or_else(|_| unreachable!());
            }
        }
        fs::write(dir.path().join(&warn_rel), mk_lines(460)).unwrap_or_else(|_| unreachable!());
        fs::write(dir.path().join(&block_rel), mk_lines(810)).unwrap_or_else(|_| unreachable!());
        fs::write(dir.path().join(&mod_rel), mk_lines(900)).unwrap_or_else(|_| unreachable!());
        fs::write(dir.path().join(&json_rel), mk_lines(900)).unwrap_or_else(|_| unreachable!());
        fs::write(dir.path().join(&gen_rel), mk_lines(900)).unwrap_or_else(|_| unreachable!());

        let warnings = check_source_file_sizes_for_entries(
            dir.path(),
            &[
                ("??", warn_rel),
                (" M", mod_rel),
                ("??", json_rel),
                ("??", gen_rel),
            ],
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(warnings.len(), 2);

        let blocked = check_source_file_sizes_for_entries(dir.path(), &[("??", block_rel)]);
        assert!(blocked.is_err());
    }
}
