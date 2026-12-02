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
