//! Generate gitignored crates/paincave-worker/wrangler.local.jsonc for production CI deploys.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::repo_root;

/// Strip JSONC `//` line comments, `/* */` block comments, and trailing commas outside string literals.
pub fn strip_jsonc(input: &str) -> String {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut no_comments = String::with_capacity(len);
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < len {
        let b = bytes[i];
        if in_string {
            no_comments.push(b as char);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }

        if b == b'"' {
            in_string = true;
            no_comments.push('"');
            i += 1;
            continue;
        }

        if b == b'/' && i + 1 < len {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    if bytes[i] == b'\n' {
                        no_comments.push('\n');
                    }
                    i += 1;
                }
                i = (i + 2).min(len);
                continue;
            }
        }

        // Preserve UTF-8 multi-byte characters safely
        if let Some(ch) = input[i..].chars().next() {
            no_comments.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    // Second pass: remove trailing commas before `}` or `]` outside strings.
    let chars: Vec<char> = no_comments.chars().collect();
    let mut out = String::with_capacity(no_comments.len());
    let mut idx = 0;
    in_string = false;
    escaped = false;

    while idx < chars.len() {
        let ch = chars[idx];
        if in_string {
            out.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            idx += 1;
            continue;
        }
        if ch == '"' {
            in_string = true;
            out.push(ch);
            idx += 1;
            continue;
        }
        if ch == ',' {
            let mut look = idx + 1;
            while look < chars.len() && chars[look].is_whitespace() {
                look += 1;
            }
            if look < chars.len() && matches!(chars[look], '}' | ']') {
                idx += 1;
                continue;
            }
        }
        out.push(ch);
        idx += 1;
    }

    out
}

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
    let stripped = strip_jsonc(&raw);
    let mut cfg: Value =
        serde_json::from_str(&stripped).with_context(|| format!("Parsing {}", src.display()))?;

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

    #[test]
    fn strip_jsonc_handles_comments_trailing_commas_and_urls() {
        let dir = tempdir().unwrap_or_else(|_| unreachable!());
        let wdir = dir.path().join("crates/paincave-worker");
        fs::create_dir_all(&wdir).unwrap_or_else(|_| unreachable!());
        let jsonc = r#"{
            // Line comment with // and /*
            "name": "paincave",
            /* Multi-line
               block comment */
            "url": "https://example.com/a/*b*/",
            "d1_databases": [
                {
                    "binding": "DB",
                    "database_id": "0000", // inline comment
                },
            ],
            "vars": {
                "APP_ENV": "development",
            },
        }"#;
        fs::write(wdir.join("wrangler.jsonc"), jsonc).unwrap_or_else(|_| unreachable!());

        prepare_wrangler_config_in(dir.path(), "db-9999", "sha-xyz")
            .unwrap_or_else(|_| unreachable!());
        let written: Value = serde_json::from_str(
            &fs::read_to_string(wdir.join("wrangler.local.jsonc"))
                .unwrap_or_else(|_| unreachable!()),
        )
        .unwrap_or_else(|_| unreachable!());
        assert_eq!(written["url"], "https://example.com/a/*b*/");
        assert_eq!(written["d1_databases"][0]["database_id"], "db-9999");
        assert_eq!(written["vars"]["APP_ENV"], "production");
        assert_eq!(written["vars"]["BUILD_SHA"], "sha-xyz");
    }
}
