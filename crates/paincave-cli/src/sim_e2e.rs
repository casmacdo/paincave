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
            | BridgeEvent::UploadStatusUpdate { .. }
            | BridgeEvent::RoutePosition { .. } => {}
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
        || !bridge_outcome.saw_fault_drop
        || !bridge_outcome.saw_post_fault_recovery
        || bridge_outcome.max_watts <= 180
    {
        bail!(
            "Bridge outcome invariant failed: fit_bytes={}, sent_fault={}, saw_fault_drop={}, saw_post_fault_recovery={}, max_watts={}",
            bridge_outcome.fit_bytes,
            bridge_outcome.sent_fault,
            bridge_outcome.saw_fault_drop,
            bridge_outcome.saw_post_fault_recovery,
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
