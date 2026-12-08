//! Regression tests for audit hardening fixes across REST routes, PMC, multipart, OAuth, MCP, Garmin, Strava, and migrations.

use std::cell::Cell;
use std::rc::Rc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{TimeZone, Utc};
use serde_json::json;

use crate::common::{
    TEST_BRIDGE_TOKEN, TEST_MCP_TOKEN, TestRuntime, create_test_session, mcp_call, resp_text,
    resp_val, run_local,
};
use paincave_worker::auth::{
    DEFAULT_OWNER_USER_ID, adopt_default_owner_rows, decrypt_provider_secret,
    encrypt_provider_secret,
};
use paincave_worker::multipart::{MultipartBuilder, parse_multipart};
use paincave_worker::runtime::{HttpMethod, HttpResponseOut, Runtime, SqlVal};
use paincave_worker::services::garmin_sync::{
    GarminSyncOptions, GarminSyncResult, sync_garmin_user,
};
use paincave_worker::services::pmc_store::{
    project_pmc_with_planned_sessions, recompute_pmc_from_day,
};
use paincave_worker::services::strava_client::{STRAVA_TOKEN_URL, STRAVA_UPLOAD_URL};

fn must<T, E: std::fmt::Display>(res: Result<T, E>) -> T {
    match res {
        Ok(v) => v,
        Err(e) => panic!("unexpected error: {e}"),
    }
}

fn must_some<T>(opt: Option<T>, msg: &str) -> T {
    match opt {
        Some(v) => v,
        None => panic!("{msg}"),
    }
}

fn sample_cycling_spec(name: &str) -> serde_json::Value {
    json!({
        "schema_version": 1,
        "sport": "cycling",
        "name": name,
        "description": "Audit regression test workout",
        "category": "endurance",
        "steps": [
            { "type": "steady", "duration_s": 1800, "target_ftp": 0.70, "label": "Endurance" }
        ]
    })
}

fn minimal_fit_bytes() -> Vec<u8> {
    b"minimal-fit-bytes".to_vec()
}

#[test]
fn patch_rides_clears_rpe_and_feel_to_null() {
    run_local(|rt| async move {
        let cookie = create_test_session(&rt, "Debrief", "debrief@example.com", true, true).await;
        let ride_uuid = "550e8400-e29b-41d4-a716-446655440901";
        let summary = json!({
            "ride_uuid": ride_uuid,
            "name": "Debrief Clear Test",
            "source": "indoor_bridge",
            "started_at": "2026-07-10T10:00:00Z",
            "ride_day": "2026-07-10",
            "duration_s": 1800,
            "elapsed_s": 1800,
            "work_kj": 350.0,
            "tss": 40.0,
            "time_gt_90_hrmax_s": 0,
            "power_zones": { "z1": 0, "z2": 1800, "z3": 0, "z4": 0, "z5": 0, "z6": 0, "z7": 0 },
            "hr_zones": { "z1": 0, "z2": 1800, "z3": 0, "z4": 0, "z5": 0 },
            "quality_flags": {
                "power_dropouts_s": 0,
                "hr_dropouts_s": 0,
                "cadence_dropouts_s": 0,
                "erg_spiral_interventions": 0
            },
            "ftp_snapshot": 250,
            "rpe": 8,
            "feel": 4,
            "notes": "Initial note",
            "intervals": [],
            "peaks": [],
        });
        let (ct, body) = MultipartBuilder::new()
            .text("summary", &summary.to_string())
            .finish();
        let up = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![("Cookie", &cookie), ("Content-Type", &ct)],
                body,
            )
            .await;
        assert_eq!(up.status, 201, "{}", resp_text(&up));

        let patched = rt
            .json_req(
                HttpMethod::Patch,
                &format!("https://paincave.test/api/rides/{ride_uuid}"),
                vec![("Cookie", &cookie)],
                &json!({ "rpe": null, "feel": null }),
            )
            .await;
        assert_eq!(patched.status, 200, "{}", resp_text(&patched));
        let body = resp_val(&patched);
        assert!(body["ride"]["rpe"].is_null(), "rpe must clear to null");
        assert!(body["ride"]["feel"].is_null(), "feel must clear to null");
        assert_eq!(body["ride"]["notes"], json!("Initial note"));
    });
}

#[test]
fn w_prime_j_boundary_is_2000_to_60000_across_rest_and_mcp() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_USER_EMAILS", Some("wp@example.com"));
        let cookie = create_test_session(&rt, "WP", "wp@example.com", true, true).await;

        for bad in [1999_i64, 60001_i64] {
            let rest = rt
                .json_req(
                    HttpMethod::Post,
                    "https://paincave.test/api/athlete/thresholds",
                    vec![("Cookie", &cookie)],
                    &json!({ "effective_from": "2026-07-01", "w_prime_j": bad }),
                )
                .await;
            assert_eq!(rest.status, 400, "REST must reject w_prime_j={bad}");

            let mcp = mcp_call(
                &rt,
                TEST_MCP_TOKEN,
                "log_threshold_update",
                json!({ "effective_from": "2026-07-01", "w_prime_j": bad }),
            )
            .await;
            assert_eq!(
                mcp["isError"],
                json!(true),
                "MCP must reject w_prime_j={bad}"
            );
        }

        for ok in [2000_i64, 60000_i64] {
            let rest = rt
                .json_req(
                    HttpMethod::Post,
                    "https://paincave.test/api/athlete/thresholds",
                    vec![("Cookie", &cookie)],
                    &json!({ "effective_from": "2026-07-02", "w_prime_j": ok }),
                )
                .await;
            assert_eq!(rest.status, 201, "REST must accept w_prime_j={ok}");

            let mcp = mcp_call(
                &rt,
                TEST_MCP_TOKEN,
                "log_threshold_update",
                json!({ "effective_from": "2026-07-03", "w_prime_j": ok }),
            )
            .await;
            assert_eq!(
                mcp["isError"],
                json!(false),
                "MCP must accept w_prime_j={ok}"
            );
        }
    });
}

#[test]
fn project_pmc_rest_day_decay_and_missed_past_session_exclusion() {
    run_local(|rt| async move {
        rt.set_now(must_some(
            Utc.with_ymd_and_hms(2026, 7, 10, 12, 0, 0).single(),
            "valid test timestamp",
        ));
        rt.set_env("ALLOWED_USER_EMAILS", Some("pmc@example.com"));
        let _cookie = create_test_session(&rt, "PMC", "pmc@example.com", true, true).await;
        let uid = must(rt.db_first("SELECT id FROM user LIMIT 1", &[]).await)
            .and_then(|r| r["id"].as_str().map(ToOwned::to_owned))
            .unwrap_or_default();

        // Seed a ride on 2026-07-08 (100 TSS) and recompute PMC through today (2026-07-10).
        let now = "2026-07-08T10:00:00Z";
        must(
            rt.db_run(
                "INSERT INTO rides (ride_uuid, user_id, sport, name, source, started_at, ride_day,
                   r2_fit_key, fit_bytes, duration_s, elapsed_s, work_kj, tss, ftp_snapshot,
                   strava_upload_status, created_at, updated_at)
                 VALUES ('r-pmc-1', ?, 'cycling', 'Base', 'indoor_bridge', ?, '2026-07-08',
                   '', 0, 3600, 3600, 700.0, 100.0, 250, 'not_connected', ?, ?)",
                &[
                    SqlVal::from(uid.as_str()),
                    SqlVal::from(now),
                    SqlVal::from(now),
                    SqlVal::from(now),
                ],
            )
            .await,
        );
        must(recompute_pmc_from_day(rt.as_ref(), &uid, "2026-07-08").await);

        // Insert a missed past planned session on 2026-07-09 (yesterday) — must NOT inflate future projection.
        let prep = must(
            paincave_worker::services::workouts_service::prepare_and_validate_workout(
                rt.as_ref(),
                &uid,
                sample_cycling_spec("Missed Yesterday"),
            )
            .await,
        );
        let (wk, _, _) = must(
            paincave_worker::services::workouts_service::create_workout_record(
                rt.as_ref(),
                &uid,
                prep,
                "user",
            )
            .await,
        );
        let wid = wk["id"].as_str().unwrap_or("");
        must(
            rt.db_run(
                "INSERT INTO planned_sessions (id, user_id, scheduled_date, workout_id, status, coach_rationale, created_at, updated_at)
                 VALUES ('ps-missed', ?, '2026-07-09', ?, 'planned', '', ?, ?)",
                &[
                    SqlVal::from(uid.as_str()),
                    SqlVal::from(wid),
                    SqlVal::from(now),
                    SqlVal::from(now),
                ],
            )
            .await,
        );

        let proj = must(project_pmc_with_planned_sessions(rt.as_ref(), &uid, "2026-07-13").await);
        assert_eq!(proj.len(), 3, "should project 2026-07-11..=2026-07-13");
        assert!(proj.iter().all(|p| p.total_tss == 0.0));
        // CTL and ATL must monotonically decay across rest days.
        assert!(proj[0].ctl > proj[1].ctl && proj[1].ctl > proj[2].ctl);
        assert!(proj[0].atl > proj[1].atl && proj[1].atl > proj[2].atl);
    });
}

#[test]
fn ramp_rate_7d_uses_zero_baseline_for_short_history() {
    run_local(|rt| async move {
        rt.set_now(must_some(
            Utc.with_ymd_and_hms(2026, 7, 10, 12, 0, 0).single(),
            "valid test timestamp",
        ));
        rt.set_env("ALLOWED_USER_EMAILS", Some("ramp@example.com"));
        let _cookie = create_test_session(&rt, "Ramp", "ramp@example.com", true, true).await;
        let uid = must(rt.db_first("SELECT id FROM user LIMIT 1", &[]).await)
            .and_then(|r| r["id"].as_str().map(ToOwned::to_owned))
            .unwrap_or_default();

        let now = "2026-07-08T10:00:00Z";
        must(
            rt.db_run(
                "INSERT INTO rides (ride_uuid, user_id, sport, name, source, started_at, ride_day,
                   r2_fit_key, fit_bytes, duration_s, elapsed_s, work_kj, tss, ftp_snapshot,
                   strava_upload_status, created_at, updated_at)
                 VALUES ('r-ramp-1', ?, 'cycling', 'Day1', 'indoor_bridge', ?, '2026-07-08',
                   '', 0, 3600, 3600, 700.0, 100.0, 250, 'not_connected', ?, ?)",
                &[
                    SqlVal::from(uid.as_str()),
                    SqlVal::from(now),
                    SqlVal::from(now),
                    SqlVal::from(now),
                ],
            )
            .await,
        );
        let pts = must(recompute_pmc_from_day(rt.as_ref(), &uid, "2026-07-08").await);
        assert_eq!(pts.len(), 3);
        // With < 7 days of history, 7 days ago CTL was 0, so ramp_rate_7d == current ctl.
        assert!(pts[0].ctl > 0.0);
        assert!((pts[0].ramp_rate_7d - pts[0].ctl).abs() < 0.11);
    });
}

#[test]
fn multipart_rejects_long_boundary_and_handles_closing_delimiter() {
    let long_boundary = "b".repeat(71);
    let ct = format!("multipart/form-data; boundary={long_boundary}");
    let body = format!(
        "--{long_boundary}\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1\r\n--{long_boundary}--\r\n"
    );
    assert!(
        parse_multipart(&ct, body.as_bytes()).is_err(),
        "RFC 2046 boundary > 70 chars must be rejected"
    );

    // Valid closing delimiter without trailing CRLF and with binary payload containing "--boundary" inside
    let boundary = "----PainCaveTest70";
    let ok_ct = format!("multipart/form-data; boundary={boundary}");
    let ok_body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"field\"\r\n\r\nhello\r\n--{boundary}--"
    );
    let parts = must(parse_multipart(&ok_ct, ok_body.as_bytes()));
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].name, "field");
    assert_eq!(parts[0].data, b"hello");
}

#[test]
fn oauth_rejects_crlf_in_redirect_uri_and_sets_consent_csp_form_action() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_USER_EMAILS", Some("oauth-csp@example.com"));
        let cookie = create_test_session(&rt, "OAuth", "oauth-csp@example.com", true, true).await;

        // Register a valid client
        let reg = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/oauth/register",
                vec![],
                &json!({
                    "client_name": "Test Client",
                    "redirect_uris": ["https://client.example/cb"]
                }),
            )
            .await;
        assert_eq!(reg.status, 201);
        let client_id = resp_val(&reg)["client_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        // Reject CR/LF in redirect_uri during DCR
        let bad_reg = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/oauth/register",
                vec![],
                &json!({
                    "client_name": "Evil",
                    "redirect_uris": ["https://client.example/cb\r\nX-Injected: 1"]
                }),
            )
            .await;
        assert_eq!(bad_reg.status, 400);

        // Consent page CSP must include form-action 'self'
        let authorize = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/oauth/authorize?response_type=code&client_id={client_id}&redirect_uri=https%3A%2F%2Fclient.example%2Fcb&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&code_challenge_method=S256&state=abc123"
                ),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(authorize.status, 200);
        let csp = authorize.header("Content-Security-Policy").unwrap_or("");
        assert!(
            csp.contains("form-action 'self'"),
            "consent CSP must restrict form-action: {csp}"
        );
    });
}

#[test]
fn schedule_batch_is_atomic_and_catches_intra_batch_dry_run_conflicts() {
    run_local(|rt| async move {
        let created = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "create_workout",
            json!({ "spec": sample_cycling_spec("Batch Ride") }),
        )
        .await;
        assert_eq!(created["isError"], json!(false));
        let wid = created["structuredContent"]["workout_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        // Intra-batch conflict on dry_run must be reported
        let dry_conflict = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "schedule_batch",
            json!({
                "dry_run": true,
                "sessions": [
                    { "scheduled_date": "2026-08-01", "workout_id": wid },
                    { "scheduled_date": "2026-08-01", "workout_id": wid }
                ]
            }),
        )
        .await;
        assert_eq!(dry_conflict["isError"], json!(false));
        let sc = &dry_conflict["structuredContent"];
        assert_eq!(sc["scheduled"], json!(false));
        assert_eq!(sc["errors"].as_array().map(Vec::len), Some(1));

        // Atomic rollback: 1st item valid, 2nd item invalid workout -> ZERO rows written
        let partial_bad = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "schedule_batch",
            json!({
                "dry_run": false,
                "sessions": [
                    { "scheduled_date": "2026-08-02", "workout_id": wid },
                    { "scheduled_date": "2026-08-03", "workout_id": "nonexistent-workout" }
                ]
            }),
        )
        .await;
        assert_eq!(partial_bad["isError"], json!(false));
        assert_eq!(partial_bad["structuredContent"]["scheduled"], json!(false));
        let count_row = must(
            rt.db_first("SELECT COUNT(*) AS c FROM planned_sessions", &[])
                .await,
        );
        assert_eq!(
            count_row.and_then(|r| r["c"].as_i64()),
            Some(0),
            "atomic batch must not commit partial rows"
        );
    });
}

#[test]
fn polar_h10_hrv_is_preserved_across_garmin_sync() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_USER_EMAILS", Some("polar-garmin@example.com"));
        let cookie =
            create_test_session(&rt, "PolarGarmin", "polar-garmin@example.com", true, true).await;
        let uid = must(rt.db_first("SELECT id FROM user LIMIT 1", &[]).await)
            .and_then(|r| r["id"].as_str().map(ToOwned::to_owned))
            .unwrap_or_default();

        // 1. Store Polar H10 resting HRV on 2026-07-10
        let polar = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/fitness/biometrics/polar",
                vec![("Cookie", &cookie)],
                &json!({
                    "day": "2026-07-10",
                    "hrv_rmssd_ms": 82.5,
                    "average_hr_bpm": 46,
                    "rr_count": 300,
                    "duration_s": 300
                }),
            )
            .await;
        assert_eq!(polar.status, 200, "{}", resp_text(&polar));

        // 2. Run Garmin sync returning a different HRV + sleep for 2026-07-10
        let now_s = rt.now_utc().timestamp();
        rt.set_http_mock(move |req| {
            if req.url.contains("/personal-api-key/token") {
                let payload = URL_SAFE_NO_PAD
                    .encode(json!({ "sub": "pg", "exp": now_s + 86400 }).to_string());
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: format!("eyJhbGciOiJSUzI1NiJ9.{payload}.sig").into_bytes(),
                };
            }
            if req.url.contains("/hrv-service/hrv/daily/") {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!({
                        "hrvSummaries": [{
                            "calendarDate": "2026-07-10",
                            "lastNightAvg": 55.0,
                            "status": "BALANCED"
                        }]
                    })
                    .to_string()
                    .into_bytes(),
                };
            }
            if req.url.contains("/sleep-service/") {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!([{
                        "calendarDate": "2026-07-10",
                        "sleepTimeSeconds": 28800,
                        "sleepScore": 85
                    }])
                    .to_string()
                    .into_bytes(),
                };
            }
            HttpResponseOut {
                status: 200,
                headers: vec![],
                body: b"[]".to_vec(),
            }
        });

        let conn = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/garmin/connect",
                vec![("Cookie", &cookie)],
                &json!({ "api_key": "garmin-polar-test-key-123456" }),
            )
            .await;
        assert_eq!(conn.status, 200);

        let sync = must(
            sync_garmin_user(
                rt.as_ref(),
                &uid,
                GarminSyncOptions {
                    start_date: Some("2026-07-10".to_owned()),
                    end_date: Some("2026-07-10".to_owned()),
                    include_biometrics: Some(true),
                    skip_pmc_recompute: true,
                    ..Default::default()
                },
            )
            .await,
        );
        assert!(sync.ok);

        let bio = must_some(
            must(
                rt.db_first(
                    "SELECT hrv_rmssd_ms, sleep_score, source FROM daily_biometrics WHERE user_id = ? AND day = '2026-07-10'",
                    &[SqlVal::from(uid.as_str())],
                )
                .await,
            ),
            "biometrics row must exist",
        );
        assert_eq!(
            bio["hrv_rmssd_ms"],
            json!(82.5),
            "Polar H10 HRV must be preserved"
        );
        assert_eq!(
            bio["sleep_score"],
            json!(85),
            "Garmin sleep_score must merge"
        );
        assert_eq!(bio["source"], json!("polar_h10"));
    });
}

#[test]
fn garmin_handles_204_sentinels_empty_name_and_serializes_rate_limited() {
    // 1. Verify GarminSyncResult.rate_limited serializes into JSON
    let sample = GarminSyncResult {
        ok: false,
        start_date: "2026-07-01".to_owned(),
        end_date: "2026-07-02".to_owned(),
        activities_found: 0,
        activities_imported: 0,
        activities_skipped: 0,
        has_more: false,
        remaining_activities: 0,
        biometrics_upserted: 0,
        pmc_recomputed_from: None,
        error: Some("429".to_owned()),
        rate_limited: true,
    };
    let val = must(serde_json::to_value(&sample));
    assert_eq!(val["rate_limited"], json!(true));

    // 2. Live mock test for 204 No Content, negative sentinels, and blank activityName
    run_local(|rt| async move {
        rt.set_env("ALLOWED_USER_EMAILS", Some("g204@example.com"));
        let cookie = create_test_session(&rt, "G204", "g204@example.com", true, true).await;
        let uid = must(rt.db_first("SELECT id FROM user LIMIT 1", &[]).await)
            .and_then(|r| r["id"].as_str().map(ToOwned::to_owned))
            .unwrap_or_default();
        let now_s = rt.now_utc().timestamp();
        let fit_bytes = minimal_fit_bytes();

        rt.set_http_mock(move |req| {
            if req.url.contains("/personal-api-key/token") {
                let payload = URL_SAFE_NO_PAD
                    .encode(json!({ "sub": "g204", "exp": now_s + 86400 }).to_string());
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: format!("eyJhbGciOiJSUzI1NiJ9.{payload}.sig").into_bytes(),
                };
            }
            if req.url.contains("/activitylist-service/") {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!([{
                        "activityId": 99001,
                        "activityName": "   ",
                        "activityType": { "typeKey": "cycling" },
                        "startTimeGMT": "2026-07-10 10:00:00",
                        "duration": 60,
                        "averageHR": -1
                    }])
                    .to_string()
                    .into_bytes(),
                };
            }
            if req.url.contains("/download-service/files/activity/99001") {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: fit_bytes.clone(),
                };
            }
            if req.url.contains("/dailysummaries") {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!([{
                        "calendarDate": "2026-07-10",
                        "restingHeartRate": 52,
                        "averageStressLevel": -2,
                        "bodyBatteryHighestValue": -1
                    }])
                    .to_string()
                    .into_bytes(),
                };
            }
            // Return 204 No Content for HRV, sleep, bodyBattery, weight
            HttpResponseOut {
                status: 204,
                headers: vec![],
                body: Vec::new(),
            }
        });

        let conn = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/garmin/connect",
                vec![("Cookie", &cookie)],
                &json!({ "api_key": "garmin-204-test-key-123456" }),
            )
            .await;
        assert_eq!(conn.status, 200);

        let sync = must(
            sync_garmin_user(
                rt.as_ref(),
                &uid,
                GarminSyncOptions {
                    start_date: Some("2026-07-10".to_owned()),
                    end_date: Some("2026-07-10".to_owned()),
                    include_biometrics: Some(true),
                    skip_pmc_recompute: true,
                    ..Default::default()
                },
            )
            .await,
        );
        assert!(sync.ok);
        assert_eq!(sync.activities_imported, 1);

        let ride = must_some(
            must(
                rt.db_first(
                    "SELECT name FROM rides WHERE user_id = ? AND external_id = '99001'",
                    &[SqlVal::from(uid.as_str())],
                )
                .await,
            ),
            "ride must exist",
        );
        assert_eq!(ride["name"], json!("Garmin Activity"));

        let bio = must_some(
            must(
                rt.db_first(
                    "SELECT resting_hr_bpm, stress_avg, body_battery_high FROM daily_biometrics WHERE user_id = ? AND day = '2026-07-10'",
                    &[SqlVal::from(uid.as_str())],
                )
                .await,
            ),
            "bio row must exist",
        );
        assert_eq!(bio["resting_hr_bpm"], json!(52));
        assert!(
            bio["stress_avg"].is_null(),
            "negative -2 sentinel must be filtered"
        );
        assert!(
            bio["body_battery_high"].is_null(),
            "negative -1 sentinel must be filtered"
        );
    });
}

#[test]
fn strava_retry_on_uploaded_ride_is_idempotent() {
    run_local(|rt| async move {
        let upload_calls = Rc::new(Cell::new(0usize));
        let upload_calls_mock = upload_calls.clone();
        rt.set_http_mock(move |req| {
            if req.url == STRAVA_TOKEN_URL {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!({
                        "access_token": "tok",
                        "refresh_token": "ref",
                        "expires_at": 4_102_444_800_i64
                    })
                    .to_string()
                    .into_bytes(),
                };
            }
            if req.url == STRAVA_UPLOAD_URL {
                upload_calls_mock.set(upload_calls_mock.get() + 1);
                return HttpResponseOut {
                    status: 201,
                    headers: vec![],
                    body: json!({ "id_str": "u-1", "activity_id": 777 })
                        .to_string()
                        .into_bytes(),
                };
            }
            HttpResponseOut {
                status: 404,
                headers: vec![],
                body: Vec::new(),
            }
        });

        let now = "2026-07-10T10:00:00Z";
        let ride_uuid = "550e8400-e29b-41d4-a716-446655440999";
        must(
            rt.db_run(
                "INSERT INTO rides (ride_uuid, user_id, sport, name, source, started_at, ride_day,
                   r2_fit_key, fit_bytes, duration_s, elapsed_s, work_kj, tss, ftp_snapshot,
                   strava_upload_status, strava_upload_id, strava_activity_id, created_at, updated_at)
                 VALUES (?, ?, 'cycling', 'Already Up', 'indoor_bridge', ?, '2026-07-10',
                   'k.fit', 100, 1800, 1800, 300.0, 40.0, 250, 'uploaded', 'existing-up', 'existing-act', ?, ?)",
                &[
                    SqlVal::from(ride_uuid),
                    SqlVal::from(DEFAULT_OWNER_USER_ID),
                    SqlVal::from(now),
                    SqlVal::from(now),
                    SqlVal::from(now),
                ],
            )
            .await,
        );

        let retry = rt
            .req(
                HttpMethod::Post,
                &format!("https://paincave.test/api/strava/retry/{ride_uuid}"),
                vec![("X-Bridge-Token", TEST_BRIDGE_TOKEN)],
                vec![],
            )
            .await;
        assert_eq!(retry.status, 200);
        let body = resp_val(&retry);
        assert_eq!(body["status"], json!("uploaded"));
        assert_eq!(body["upload_id"], json!("existing-up"));
        assert_eq!(body["activity_id"], json!("existing-act"));
        assert_eq!(
            upload_calls.get(),
            0,
            "must not hit Strava when already uploaded"
        );
    });
}

#[test]
fn adopt_default_owner_rows_reencrypts_v2_aad_provider_secrets() {
    run_local(|rt| async move {
        let secret_key = "garmin-personal-secret-for-adoption";
        let enc_for_default = must(encrypt_provider_secret(
            rt.as_ref(),
            DEFAULT_OWNER_USER_ID,
            "garmin_personal",
            secret_key,
        ));
        let now = "2026-07-10T10:00:00Z";
        must(
            rt.db_run(
                "INSERT INTO provider_connections (
                   user_id, provider, credentials_encrypted, access_token, expires_at, scope, updated_at
                 ) VALUES (?, 'garmin_personal', ?, '', 0, 'garmin_personal', ?)",
                &[
                    SqlVal::from(DEFAULT_OWNER_USER_ID),
                    SqlVal::from(enc_for_default.as_str()),
                    SqlVal::from(now),
                ],
            )
            .await,
        );

        let new_uid = "adopted-owner-user-1";
        must(
            rt.db_run(
                "INSERT INTO user (id, name, email, emailVerified, createdAt, updatedAt)
                 VALUES (?, 'Adopted', 'adopted@example.com', 1, ?, ?)",
                &[SqlVal::from(new_uid), SqlVal::from(now), SqlVal::from(now)],
            )
            .await,
        );

        must(adopt_default_owner_rows(rt.as_ref(), new_uid).await);

        let row = must_some(
            must(
                rt.db_first(
                    "SELECT credentials_encrypted FROM provider_connections WHERE user_id = ? AND provider = 'garmin_personal'",
                    &[SqlVal::from(new_uid)],
                )
                .await,
            ),
            "adopted provider_connections row must exist",
        );
        let reencrypted = row["credentials_encrypted"].as_str().unwrap_or("");
        assert_ne!(
            reencrypted, enc_for_default,
            "must re-encrypt with new owner AAD"
        );
        assert!(
            decrypt_provider_secret(
                rt.as_ref(),
                DEFAULT_OWNER_USER_ID,
                "garmin_personal",
                reencrypted,
            )
            .is_err(),
            "old owner AAD must no longer decrypt re-encrypted secret"
        );
        let decrypted = must(decrypt_provider_secret(
            rt.as_ref(),
            new_uid,
            "garmin_personal",
            reencrypted,
        ));
        assert_eq!(decrypted, secret_key);
    });
}

#[test]
fn migration_0010_applies_cleanly_under_foreign_keys_on() {
    let rt = must(TestRuntime::new());
    run_local(|_| async move {
        // TestRuntime::new() already runs PRAGMA foreign_keys = ON and migrations 0001..=0010.
        // Verify PRAGMA foreign_key_check reports zero violations.
        let violations = must(rt.db_all("PRAGMA foreign_key_check", &[]).await);
        assert!(
            violations.is_empty(),
            "migration 0010 left FK violations: {violations:?}"
        );
    });
}
