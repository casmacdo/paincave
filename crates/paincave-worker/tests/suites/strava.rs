use std::cell::Cell;
use std::rc::Rc;

use paincave_worker::multipart::{MultipartBuilder, parse_multipart};
use paincave_worker::runtime::{
    HttpMethod, HttpResponseOut, Runtime, now_unix_s, pct_encode, today_utc_day,
};
use paincave_worker::services::strava_client::{
    StravaRideDescriptionInput, StravaWorkIntervalInfo, format_strava_ride_description,
};
use serde_json::{Value, json};
use url::Url;

use crate::common::{TEST_BRIDGE_TOKEN, create_test_session, resp_val, run_local};

#[test]
fn enforces_csrf_state_refreshes_tokens_and_uploads_fit_idempotently() {
    run_local(|rt| async move {
        let cookie =
            create_test_session(&rt, "Strava Owner", "strava-owner@example.com", true, true).await;

        let status0 = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/strava/status",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(status0["configured"], json!(true));
        assert_eq!(status0["connected"], json!(false));

        let connect = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/strava/connect",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(connect.status, 302);
        let state_cookie = connect
            .header_all("Set-Cookie")
            .into_iter()
            .find_map(|hdr| hdr.split(';').next().map(str::trim))
            .filter(|kv| kv.starts_with("__Secure-paincave_strava_state="))
            .unwrap_or("")
            .to_owned();
        assert!(!state_cookie.is_empty());
        let cb_cookies = format!("{cookie}; {state_cookie}");
        let location = connect.header("Location").unwrap_or("").to_owned();
        let auth_url = Url::parse(&location).ok();
        assert!(auth_url.is_some());
        let state_nonce = auth_url
            .as_ref()
            .and_then(|u| {
                u.query_pairs()
                    .find(|(k, _)| k == "state")
                    .map(|(_, v)| v.into_owned())
            })
            .unwrap_or_default();
        assert!(state_nonce.len() >= 24);
        let redir_uri = auth_url.as_ref().and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "redirect_uri")
                .map(|(_, v)| v.into_owned())
        });
        assert_eq!(
            redir_uri.as_deref(),
            Some("https://paincave.test/api/strava/callback")
        );

        // Missing state/code returns 400 even unauthenticated; present params without session return 401
        let missing_params_cb = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/strava/callback",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(missing_params_cb.status, 400);

        let unauth_cb = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/strava/callback?code=fake-code&state=forged-state",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(unauth_cb.status, 401);

        let forged = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/strava/callback?code=fake-code&state=forged-state",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(forged.status, 400);

        let token_calls = Rc::new(Cell::new(0usize));
        let refresh_calls = Rc::new(Cell::new(0usize));
        let upload_calls = Rc::new(Cell::new(0usize));
        let last_auth = Rc::new(std::cell::RefCell::new(String::new()));
        let last_dtype = Rc::new(std::cell::RefCell::new(String::new()));

        let tc = Rc::clone(&token_calls);
        let rc = Rc::clone(&refresh_calls);
        let uc = Rc::clone(&upload_calls);
        let la = Rc::clone(&last_auth);
        let ld = Rc::clone(&last_dtype);
        let now_s = now_unix_s(rt.as_ref());

        rt.set_http_mock(move |req| {
            if req.url == "https://www.strava.com/oauth/token" {
                tc.set(tc.get() + 1);
                let form_str = String::from_utf8_lossy(req.body.as_deref().unwrap_or(&[]));
                let mut grant = String::new();
                for (k, v) in url::form_urlencoded::parse(form_str.as_bytes()) {
                    if k == "grant_type" {
                        grant = v.into_owned();
                    }
                }
                if grant == "authorization_code" {
                    let body = json!({
                        "access_token": "strava-expired-access",
                        "refresh_token": "strava-refresh-1",
                        "expires_at": now_s - 10,
                        "scope": "activity:write,read",
                        "athlete": { "id": 987654 },
                    })
                    .to_string()
                    .into_bytes();
                    return HttpResponseOut {
                        status: 200,
                        headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
                        body,
                    };
                }
                if grant == "refresh_token" {
                    rc.set(rc.get() + 1);
                    let body = json!({
                        "access_token": "strava-fresh-access-2",
                        "refresh_token": "strava-refresh-2",
                        "expires_at": now_s + 21600,
                        "scope": "activity:write,read",
                    })
                    .to_string()
                    .into_bytes();
                    return HttpResponseOut {
                        status: 200,
                        headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
                        body,
                    };
                }
            }

            if req.url == "https://www.strava.com/api/v3/uploads" {
                uc.set(uc.get() + 1);
                *la.borrow_mut() = req
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();
                let ct = req
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                if let Some(body) = req.body.as_deref()
                    && let Ok(parts) = parse_multipart(ct, body)
                    && let Some(dt) = parts.iter().find(|p| p.name == "data_type")
                {
                    *ld.borrow_mut() = String::from_utf8_lossy(&dt.data).into_owned();
                }
                return HttpResponseOut {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
                    body: br#"{"id":424242,"id_str":"424242","activity_id":999888,"status":"Your activity is ready.","error":null}"#.to_vec(),
                };
            }

            HttpResponseOut {
                status: 404,
                headers: vec![],
                body: vec![],
            }
        });

        // Callback without session or without state cookie must fail cleanly
        let no_session_cb = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/api/strava/callback?code=auth-code-123&state={}",
                    pct_encode(&state_nonce)
                ),
                vec![("Cookie", &state_cookie)],
                vec![],
            )
            .await;
        assert_eq!(no_session_cb.status, 401);

        let no_state_cookie_cb = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/api/strava/callback?code=auth-code-123&state={}",
                    pct_encode(&state_nonce)
                ),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(no_state_cookie_cb.status, 400);

        let cb = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/api/strava/callback?code=auth-code-123&state={}",
                    pct_encode(&state_nonce)
                ),
                vec![("Cookie", &cb_cookies)],
                vec![],
            )
            .await;
        assert_eq!(cb.status, 302);
        assert_eq!(cb.header("Location"), Some("/#settings"));
        assert_eq!(token_calls.get(), 1);

        // Verify Strava OAuth tokens are encrypted at rest in D1
        let stored_row = rt
            .db_first(
                "SELECT access_token, refresh_token FROM provider_connections WHERE provider = 'strava'",
                &[],
            )
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        assert!(
            stored_row
                .get("access_token")
                .and_then(|v| v.as_str())
                .is_some_and(|s| s.starts_with("enc:v2:"))
        );
        assert!(
            stored_row
                .get("refresh_token")
                .and_then(|v| v.as_str())
                .is_some_and(|s| s.starts_with("enc:v2:"))
        );

        let replay = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/api/strava/callback?code=auth-code-123&state={}",
                    pct_encode(&state_nonce)
                ),
                vec![("Cookie", &cb_cookies)],
                vec![],
            )
            .await;
        assert_eq!(replay.status, 400);

        let status1 = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/strava/status",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(status1["connected"], json!(true));
        assert_eq!(status1["athlete_external_id"], json!("987654"));

        // Ride ingest triggers background refresh + upload
        let golden: Value = serde_json::from_str(include_str!(
            "../../../paincave-core/fixtures/golden-ride.json"
        ))
        .unwrap_or_default();
        let exp = &golden["expected"];
        let th = &golden["thresholds"];
        let ride_uuid = "550e8400-e29b-41d4-a716-446655440099";
        let today = today_utc_day(rt.as_ref());
        let summary = json!({
            "ride_uuid": ride_uuid,
            "name": "Strava Auto Upload Verification Ride",
            "source": "indoor_bridge",
            "started_at": format!("{today}T14:00:00Z"),
            "ride_day": today,
            "duration_s": exp["duration_s"],
            "elapsed_s": exp["elapsed_s"],
            "work_kj": exp["work_kj"],
            "avg_power": exp["avg_power"],
            "np_watts": exp["np_watts"],
            "intensity_factor": exp["intensity_factor"],
            "tss": exp["tss"],
            "variability_index": exp["variability_index"],
            "avg_hr": exp["avg_hr"],
            "max_hr": exp["max_hr"],
            "efficiency_factor": exp["efficiency_factor"],
            "pw_hr_decoupling": exp["pw_hr_decoupling"],
            "hrr_60s": exp["hrr_60s"],
            "time_gt_90_hrmax_s": exp["time_gt_90_hrmax_s"],
            "avg_cadence": exp["avg_cadence"],
            "compliance_pct": 98.2,
            "power_zones": exp["power_zones"],
            "hr_zones": exp["hr_zones"],
            "quality_flags": exp["quality_flags"],
            "ftp_snapshot": th["ftp_watts"],
            "lthr_snapshot": th["lthr_bpm"],
            "hrmax_snapshot": th["hrmax_bpm"],
            "weight_kg_snapshot": th["weight_kg"],
            "notes": "Uploaded by automated Strava test",
            "intervals": exp["intervals"],
            "peaks": exp["peaks"],
        });
        let dummy_fit = vec![14u8, 0x10, 0, 0, 1, 2, 3, 4, 0x2e, 0x46, 0x49, 0x54];
        let sum_str = serde_json::to_string(&summary).unwrap_or_default();

        let (ct1, b1) = MultipartBuilder::new()
            .text("summary", &sum_str)
            .file("fit", "ride.fit", "application/vnd.ant.fit", &dummy_fit)
            .finish();
        let up = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![
                    ("X-Bridge-Token", TEST_BRIDGE_TOKEN),
                    ("Content-Type", &ct1),
                ],
                b1,
            )
            .await;
        assert_eq!(up.status, 201);
        rt.flush_background().await;

        let detail = resp_val(
            &rt.req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/rides/{ride_uuid}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(refresh_calls.get(), 0);
        assert_eq!(upload_calls.get(), 0);
        assert_eq!(detail["ride"]["strava_upload_status"], json!("pending"));

        // Save RPE & Upload triggers the explicit outbound action once.
        let patched = rt
            .json_req(
                HttpMethod::Patch,
                &format!("https://paincave.test/api/rides/{ride_uuid}"),
                vec![("Cookie", &cookie)],
                &json!({ "rpe": 7, "upload_strava": true }),
            )
            .await;
        assert_eq!(patched.status, 200);
        let patched_detail = resp_val(&patched);
        assert_eq!(patched_detail["ride"]["rpe"], json!(7));
        assert_eq!(
            patched_detail["ride"]["strava_upload_status"],
            json!("uploaded")
        );
        assert_eq!(patched_detail["ride"]["strava_upload_id"], json!("424242"));
        assert_eq!(
            patched_detail["ride"]["strava_activity_id"],
            json!("999888")
        );
        assert_eq!(refresh_calls.get(), 1);
        assert_eq!(upload_calls.get(), 1);
        assert_eq!(last_auth.borrow().as_str(), "Bearer strava-fresh-access-2");
        assert_eq!(last_dtype.borrow().as_str(), "fit");

        // Duplicate idempotent retry must not re-upload
        let (ct2, b2) = MultipartBuilder::new()
            .text("summary", &sum_str)
            .file("fit", "ride.fit", "application/vnd.ant.fit", &dummy_fit)
            .finish();
        let dup = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![
                    ("X-Bridge-Token", TEST_BRIDGE_TOKEN),
                    ("Content-Type", &ct2),
                ],
                b2,
            )
            .await;
        assert_eq!(dup.status, 200);
        rt.flush_background().await;
        assert_eq!(upload_calls.get(), 1);

        // Explicit retry on an already-uploaded ride short-circuits idempotently without re-uploading
        let retry = rt
            .req(
                HttpMethod::Post,
                &format!("https://paincave.test/api/strava/retry/{ride_uuid}"),
                vec![("X-Bridge-Token", TEST_BRIDGE_TOKEN)],
                vec![],
            )
            .await;
        assert_eq!(retry.status, 200);
        let r_val = resp_val(&retry);
        assert_eq!(r_val["status"], json!("uploaded"));
        assert_eq!(r_val["upload_id"], json!("424242"));
        assert_eq!(refresh_calls.get(), 1);
        assert_eq!(upload_calls.get(), 1);

        // Immediate Strava upload via upload_strava=true on POST /api/rides
        let uuid_imm = "550e8400-e29b-41d4-a716-446655440097";
        let mut summary_imm = summary.clone();
        summary_imm["ride_uuid"] = json!(uuid_imm);
        summary_imm["upload_strava"] = json!(true);
        let (ct_imm, b_imm) = MultipartBuilder::new()
            .text(
                "summary",
                &serde_json::to_string(&summary_imm).unwrap_or_default(),
            )
            .file("fit", "ride.fit", "application/vnd.ant.fit", &dummy_fit)
            .finish();
        let up_imm = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![
                    ("X-Bridge-Token", TEST_BRIDGE_TOKEN),
                    ("Content-Type", &ct_imm),
                ],
                b_imm,
            )
            .await;
        assert_eq!(up_imm.status, 201);
        assert_eq!(resp_val(&up_imm)["strava_upload_status"], json!("uploaded"));
        assert_eq!(upload_calls.get(), 2);

        // Explicitly skipping Strava via upload_strava=false on POST /api/rides
        let uuid_skip = "550e8400-e29b-41d4-a716-446655440098";
        let mut summary_skip = summary;
        summary_skip["ride_uuid"] = json!(uuid_skip);
        summary_skip["upload_strava"] = json!(false);
        let (ct_skip, b_skip) = MultipartBuilder::new()
            .text(
                "summary",
                &serde_json::to_string(&summary_skip).unwrap_or_default(),
            )
            .file("fit", "ride.fit", "application/vnd.ant.fit", &dummy_fit)
            .finish();
        let up_skip = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![
                    ("X-Bridge-Token", TEST_BRIDGE_TOKEN),
                    ("Content-Type", &ct_skip),
                ],
                b_skip,
            )
            .await;
        assert_eq!(up_skip.status, 201);
        assert_eq!(resp_val(&up_skip)["strava_upload_status"], json!("skipped"));
        assert_eq!(upload_calls.get(), 2);

        let disconnect = rt
            .req(
                HttpMethod::Delete,
                "https://paincave.test/api/strava/disconnect",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(disconnect.status, 200);
        assert_eq!(resp_val(&disconnect)["connected"], json!(false));

        let status_after_disconnect = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/strava/status",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(status_after_disconnect["connected"], json!(false));
    });
}

#[test]
fn handles_public_app_url_and_bridge_mode_json_and_description_format() {
    run_local(|rt| async move {
        let cookie =
            create_test_session(&rt, "Strava URL", "strava-url@example.com", true, true).await;

        rt.set_env(
            "PUBLIC_APP_URL",
            Some("https://paincave.example.workers.dev"),
        );
        let conn = rt
            .req(
                HttpMethod::Get,
                "http://127.0.0.1:8787/api/strava/connect",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(conn.status, 302);
        let loc = Url::parse(conn.header("Location").unwrap_or("")).ok();
        let redir = loc.as_ref().and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "redirect_uri")
                .map(|(_, v)| v.into_owned())
        });
        assert_eq!(
            redir.as_deref(),
            Some("https://paincave.example.workers.dev/api/strava/callback")
        );

        rt.set_env("PUBLIC_APP_URL", Some("not-a-valid-url"));
        let bad = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/strava/connect",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(bad.status, 500);
        rt.set_env("PUBLIC_APP_URL", None);

        let bridge_json = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/strava/connect?mode=json",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(bridge_json.status, 200);
        assert!(
            resp_val(&bridge_json)["authorize_url"]
                .as_str()
                .unwrap_or("")
                .starts_with("https://www.strava.com/oauth/authorize")
        );
    });

    let desc = format_strava_ride_description(
        &StravaRideDescriptionInput {
            notes: "Legs felt snappy after warmup".to_owned(),
            duration_s: 3600,
            work_kj: 642.4,
            avg_power: Some(218),
            np_watts: Some(234),
            intensity_factor: Some(0.9),
            tss: 81.2,
            avg_hr: Some(158),
            compliance_pct: Some(97.4),
            rpe: Some(7),
            feel: Some(4),
        },
        &[
            StravaWorkIntervalInfo {
                label: "Rep 1".to_owned(),
                actual_duration_s: 480,
                actual_avg_watts: Some(260),
            },
            StravaWorkIntervalInfo {
                label: "Rep 2".to_owned(),
                actual_duration_s: 480,
                actual_avg_watts: Some(264),
            },
        ],
    );
    assert!(desc.contains("Legs felt snappy after warmup"));
    assert!(desc.contains("NP 234W · IF 0.90 · TSS 81 · 642 kJ · Avg HR 158 bpm · Compliance 97%"));
    assert!(desc.contains("Work intervals: 2 (16m @ 262W avg)"));
    assert!(desc.contains("RPE 7/10 · Feel 4/5"));
}
