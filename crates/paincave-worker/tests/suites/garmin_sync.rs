use std::cell::Cell;
use std::io::Write;
use std::rc::Rc;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use flate2::Compression;
use flate2::write::DeflateEncoder;
use paincave_core::crypto::{decrypt_secret, encrypt_secret};
use paincave_core::fit::unwrap_fit_zip_bytes;
use paincave_worker::runtime::{
    HttpMethod, HttpResponseOut, Runtime, SqlVal, now_unix_s, shift_day, today_utc_day,
};
use paincave_worker::services::garmin_client::GARMIN_PERSONAL_API_BASE;
use paincave_worker::services::garmin_sync::{GarminSyncOptions, sync_garmin_user};
use serde_json::json;

use crate::common::{create_test_session, resp_val, run_local};

fn build_run_fit_bytes() -> Vec<u8> {
    let mut data = Vec::new();
    // Session msg 18: start_time(2,4), sport(5,1)=1(running), total_timer_time(8,4), total_distance(9,4), total_ascent(22,2)
    data.extend_from_slice(&[
        0x40, 0, 0, 18, 0, 5, 2, 4, 0x86, 5, 1, 0x00, 8, 4, 0x86, 9, 4, 0x86, 22, 2, 0x84,
    ]);
    data.push(0x00);
    data.extend_from_slice(&1_150_000_000u32.to_le_bytes());
    data.push(1);
    data.extend_from_slice(&1_500_000u32.to_le_bytes());
    data.extend_from_slice(&500_000u32.to_le_bytes());
    data.extend_from_slice(&45u16.to_le_bytes());

    // Lap msg 19: total_timer_time(8,4), total_distance(9,4), avg_heart_rate(15,1)
    data.extend_from_slice(&[0x41, 0, 0, 19, 0, 3, 8, 4, 0x86, 9, 4, 0x86, 15, 1, 0x02]);
    data.push(0x01);
    data.extend_from_slice(&300_000u32.to_le_bytes());
    data.extend_from_slice(&100_000u32.to_le_bytes());
    data.push(158);

    let mut out = vec![0u8; 14];
    out[0] = 14;
    out[1] = 0x20;
    out[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
    out[8..12].copy_from_slice(b".FIT");
    out.extend_from_slice(&data);
    out.extend_from_slice(&[0u8, 0u8]);
    out
}

fn build_auto_lap_run_fit_bytes() -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&[
        0x40, 0, 0, 18, 0, 4, 2, 4, 0x86, 5, 1, 0x00, 8, 4, 0x86, 9, 4, 0x86,
    ]);
    data.push(0x00);
    data.extend_from_slice(&1_150_000_000u32.to_le_bytes());
    data.push(1);
    data.extend_from_slice(&1_800_000u32.to_le_bytes());
    data.extend_from_slice(&300_000u32.to_le_bytes());

    data.extend_from_slice(&[
        0x41, 0, 0, 20, 0, 4, 253, 4, 0x86, 3, 1, 0x02, 4, 1, 0x02, 5, 4, 0x86,
    ]);
    for i in 0..=30u32 {
        data.push(0x01);
        data.extend_from_slice(&(1_150_000_000u32 + i * 60).to_le_bytes());
        data.push(172);
        data.push(180);
        data.extend_from_slice(&(i * 100 * 100).to_le_bytes());
    }

    let mut out = vec![0u8; 14];
    out[0] = 14;
    out[1] = 0x20;
    out[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
    out[8..12].copy_from_slice(b".FIT");
    out.extend_from_slice(&data);
    out.extend_from_slice(&[0u8, 0u8]);
    out
}

fn build_mobility_fit_bytes() -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&[
        0x40, 0, 0, 18, 0, 6, 2, 4, 0x86, 5, 1, 0x00, 6, 1, 0x00, 8, 4, 0x86, 9, 4, 0x86, 22, 2,
        0x84,
    ]);
    data.push(0x00);
    data.extend_from_slice(&1_150_000_000u32.to_le_bytes());
    data.push(10);
    data.push(43);
    data.extend_from_slice(&1_800_000u32.to_le_bytes());
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&0u16.to_le_bytes());

    let mut out = vec![0u8; 14];
    out[0] = 14;
    out[1] = 0x20;
    out[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
    out[8..12].copy_from_slice(b".FIT");
    out.extend_from_slice(&data);
    out.extend_from_slice(&[0u8, 0u8]);
    out
}

#[test]
fn unwraps_streaming_bit3_data_descriptor_zip_and_aes_gcm_roundtrip() {
    let fit_bytes = build_run_fit_bytes();
    let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
    let _ = enc.write_all(&fit_bytes);
    let compressed = enc.finish().unwrap_or_default();

    let fname = b"24992576207_ACTIVITY.fit";
    let mut zip = Vec::new();
    // Local file header with bit-3 data descriptor (0x0808) & comp_size = 0
    zip.extend_from_slice(&0x04034b50u32.to_le_bytes());
    zip.extend_from_slice(&20u16.to_le_bytes());
    zip.extend_from_slice(&0x0808u16.to_le_bytes());
    zip.extend_from_slice(&8u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u32.to_le_bytes());
    zip.extend_from_slice(&0u32.to_le_bytes());
    zip.extend_from_slice(&0u32.to_le_bytes());
    zip.extend_from_slice(&(fname.len() as u16).to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(fname);
    zip.extend_from_slice(&compressed);
    // Data descriptor
    zip.extend_from_slice(&0x08074b50u32.to_le_bytes());
    zip.extend_from_slice(&0u32.to_le_bytes());
    zip.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    zip.extend_from_slice(&(fit_bytes.len() as u32).to_le_bytes());

    let cd_offset = zip.len() as u32;
    zip.extend_from_slice(&0x02014b50u32.to_le_bytes());
    zip.extend_from_slice(&20u16.to_le_bytes());
    zip.extend_from_slice(&20u16.to_le_bytes());
    zip.extend_from_slice(&0x0808u16.to_le_bytes());
    zip.extend_from_slice(&8u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u32.to_le_bytes());
    zip.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
    zip.extend_from_slice(&(fit_bytes.len() as u32).to_le_bytes());
    zip.extend_from_slice(&(fname.len() as u16).to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u32.to_le_bytes());
    zip.extend_from_slice(&0u32.to_le_bytes());
    zip.extend_from_slice(fname);
    let cd_size = (zip.len() as u32) - cd_offset;

    zip.extend_from_slice(&0x06054b50u32.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&1u16.to_le_bytes());
    zip.extend_from_slice(&1u16.to_le_bytes());
    zip.extend_from_slice(&cd_size.to_le_bytes());
    zip.extend_from_slice(&cd_offset.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());

    let extracted = unwrap_fit_zip_bytes(&zip);
    assert_eq!(extracted, fit_bytes);

    let secret = "test-master-secret-0123456789abcdef";
    let enc_str = encrypt_secret("garmin-personal-key-xyz-9999", secret).unwrap_or_default();
    assert!(enc_str.starts_with("enc:v1:"));
    assert!(!enc_str.contains("garmin-personal-key"));
    assert_eq!(
        decrypt_secret(&enc_str, secret).ok().as_deref(),
        Some("garmin-personal-key-xyz-9999")
    );
}

#[test]
fn garmin_connect_jwt_cache_fit_laps_biometrics_and_429_handling() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_USER_EMAILS", Some("runner@example.com"));
        let cookie = create_test_session(&rt, "Runner", "runner@example.com", true, true).await;
        let today = today_utc_day(rt.as_ref());
        let now_s = now_unix_s(rt.as_ref());

        let token_calls = Rc::new(Cell::new(0usize));
        let fit_calls = Rc::new(Cell::new(0usize));
        let rate_limit = Rc::new(Cell::new(false));

        let tc = Rc::clone(&token_calls);
        let fc = Rc::clone(&fit_calls);
        let rl = Rc::clone(&rate_limit);
        let today_clone = today.clone();

        rt.set_http_mock(move |req| {
            let token_url = format!(
                "{GARMIN_PERSONAL_API_BASE}/personalapitoken-service/personal-api/personal-api-key/token"
            );
            if req.url == token_url {
                tc.set(tc.get() + 1);
                let auth_hdr = req
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                assert_eq!(auth_hdr, "ApiKey garmin-live-test-key-123456");
                let accept_hdr = req
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("accept"))
                    .map(|(_, v)| v.as_str())
                    .unwrap_or("");
                assert_ne!(accept_hdr, "application/json");
                let payload = URL_SAFE_NO_PAD
                    .encode(json!({ "sub": "garmin-user", "exp": now_s + 86400 }).to_string());
                return HttpResponseOut {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "text/plain".to_owned())],
                    body: format!("eyJhbGciOiJSUzI1NiJ9.{payload}.sig").into_bytes(),
                };
            }

            if req.url.starts_with(&format!(
                "{GARMIN_PERSONAL_API_BASE}/activitylist-service/activities/search/activities"
            )) {
                if rl.get() {
                    return HttpResponseOut {
                        status: 429,
                        headers: vec![("Retry-After".to_owned(), "60".to_owned())],
                        body: b"Too Many Requests".to_vec(),
                    };
                }
                return HttpResponseOut {
                    status: 200,
                    headers: vec![("Content-Type".to_owned(), "application/json".to_owned())],
                    body: json!([
                        {
                            "activityId": 90012345,
                            "activityName": "Morning 5K Progression",
                            "activityType": { "typeKey": "running" },
                            "startTimeGMT": format!("{today_clone} 07:30:00"),
                            "duration": 1500,
                            "distance": 5000,
                            "elevationGain": 45,
                            "averageHR": 158,
                            "maxHR": 176,
                            "averageRunningCadenceInStepsPerMinute": 176,
                        }
                    ])
                    .to_string()
                    .into_bytes(),
                };
            }

            if req.url == format!("{GARMIN_PERSONAL_API_BASE}/download-service/files/activity/90012345") {
                fc.set(fc.get() + 1);
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: build_run_fit_bytes(),
                };
            }

            if req.url.starts_with(&format!("{GARMIN_PERSONAL_API_BASE}/usersummary-service/v2/dailysummaries")) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!([{
                        "calendarDate": today_clone,
                        "restingHeartRate": 48,
                        "totalSteps": 11200,
                        "averageStressLevel": 24,
                        "bodyBatteryHighestValue": 94,
                        "bodyBatteryLowestValue": 41,
                    }])
                    .to_string()
                    .into_bytes(),
                };
            }

            if req.url.starts_with(&format!("{GARMIN_PERSONAL_API_BASE}/hrv-service/hrv/daily/")) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!({ "hrvSummaries": [{ "calendarDate": today_clone, "lastNightAvg": 66, "status": "BALANCED" }] })
                        .to_string()
                        .into_bytes(),
                };
            }

            if req.url.starts_with(&format!("{GARMIN_PERSONAL_API_BASE}/sleep-service/sleep/dailySleepSummariesByDate")) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!([{
                        "calendarDate": today_clone,
                        "sleepTimeSeconds": 28800,
                        "deepSleepSeconds": 5400,
                        "remSleepSeconds": 6600,
                        "sleepScores": { "overall": { "value": 88 } },
                    }])
                    .to_string()
                    .into_bytes(),
                };
            }

            if req.url.starts_with(&format!("{GARMIN_PERSONAL_API_BASE}/wellness-service/wellness/bodyBattery/reports/daily")) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!([{ "date": today_clone, "charged": 62, "bodyBatteryValuesArray": [[1700000000000i64, 41], [1700028800000i64, 94]] }])
                        .to_string()
                        .into_bytes(),
                };
            }

            HttpResponseOut {
                status: 200,
                headers: vec![],
                body: json!({ "dailyWeightSummaries": [{ "summaryDate": today_clone, "latestWeight": { "weight": 64500 } }] })
                    .to_string()
                    .into_bytes(),
            }
        });

        let conn = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/garmin/connect",
                vec![("Cookie", &cookie)],
                &json!({ "api_key": "garmin-live-test-key-123456" }),
            )
            .await;
        assert_eq!(conn.status, 200);
        assert_eq!(token_calls.get(), 1);

        let sync1 = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/api/garmin/sync",
                vec![("Cookie", &cookie)],
                &json!({ "days": 2 }),
            )
            .await,
        );
        assert_eq!(sync1["ok"], json!(true));
        assert_eq!(sync1["activities_imported"], json!(1));
        assert_eq!(sync1["biometrics_upserted"], json!(1));
        assert_eq!(token_calls.get(), 1);
        assert_eq!(fit_calls.get(), 1);

        let sync2 = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/api/garmin/sync",
                vec![("Cookie", &cookie)],
                &json!({ "days": 2 }),
            )
            .await,
        );
        assert_eq!(sync2["activities_imported"], json!(0));
        assert_eq!(sync2["activities_skipped"], json!(1));
        assert_eq!(fit_calls.get(), 1);

        let rides = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/rides?sport=running",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(rides["rides"].as_array().map(Vec::len), Some(1));
        assert_eq!(rides["rides"][0]["distance_m"], json!(5000.0));
        let ride_uuid = rides["rides"][0]["ride_uuid"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let detail = resp_val(
            &rt.req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/rides/{ride_uuid}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(detail["laps"].as_array().map(Vec::len), Some(1));
        assert_eq!(detail["laps"][0]["avg_hr"], json!(158));

        let bio = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/fitness/biometrics?days=14",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(bio["biometrics"].as_array().map(Vec::len), Some(1));
        assert_eq!(bio["biometrics"][0]["hrv_rmssd_ms"], json!(66.0));
        assert_eq!(bio["biometrics"][0]["sleep_score"], json!(88));

        let range_sync = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/garmin/sync",
                vec![("Cookie", &cookie)],
                &json!({ "start_date": today, "end_date": today, "skip_pmc_recompute": true }),
            )
            .await;
        assert_eq!(range_sync.status, 200);
        assert_eq!(resp_val(&range_sync)["activities_skipped"], json!(1));

        rate_limit.set(true);
        let sync429 = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/garmin/sync",
                vec![("Cookie", &cookie)],
                &json!({ "days": 2 }),
            )
            .await;
        assert_eq!(sync429.status, 429);
        let status_after = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/garmin/status",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert!(
            status_after["last_error"]
                .as_str()
                .unwrap_or("")
                .contains("429")
        );
    });
}

#[test]
fn parses_garmin_v2_nested_dailysummaries_filters_empty_rows_and_paginates() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_USER_EMAILS", Some("v2-athlete@example.com"));
        let cookie =
            create_test_session(&rt, "V2 Athlete", "v2-athlete@example.com", true, true).await;
        let today = today_utc_day(rt.as_ref());
        let yesterday = shift_day(&today, -1).unwrap_or_else(|| today.clone());
        let now_s = now_unix_s(rt.as_ref());

        let bb_calls = Rc::new(Cell::new(0usize));
        let hrv_calls = Rc::new(Cell::new(0usize));
        let sleep_calls = Rc::new(Cell::new(0usize));
        let bc = Rc::clone(&bb_calls);
        let hc = Rc::clone(&hrv_calls);
        let sc = Rc::clone(&sleep_calls);
        let t_str = today.clone();
        let y_str = yesterday.clone();

        rt.set_http_mock(move |req| {
            if req.url == format!("{GARMIN_PERSONAL_API_BASE}/personalapitoken-service/personal-api/personal-api-key/token") {
                let payload = URL_SAFE_NO_PAD
                    .encode(json!({ "sub": "garmin-v2", "exp": now_s + 86400 }).to_string());
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: format!("eyJhbGciOiJSUzI1NiJ9.{payload}.sig").into_bytes(),
                };
            }
            if req.url.starts_with(&format!("{GARMIN_PERSONAL_API_BASE}/activitylist-service/activities/search/activities")) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!([
                        {
                            "activityId": 9100001,
                            "activityName": "Morning Run 1",
                            "activityType": { "typeKey": "running" },
                            "startTimeGMT": format!("{t_str} 07:00:00"),
                            "duration": 1500,
                            "distance": 5000,
                        },
                        {
                            "activityId": 9100002,
                            "activityName": "Afternoon Run 2",
                            "activityType": { "typeKey": "running" },
                            "startTimeGMT": format!("{t_str} 16:00:00"),
                            "duration": 1500,
                            "distance": 5000,
                        }
                    ])
                    .to_string()
                    .into_bytes(),
                };
            }
            if req.url.contains("/download-service/files/activity/") {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: build_run_fit_bytes(),
                };
            }
            if req.url.starts_with(&format!("{GARMIN_PERSONAL_API_BASE}/usersummary-service/v2/dailysummaries")) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!({
                        "data": [
                            {
                                "calendarDate": y_str,
                                "heartRate": { "restingValue": 49 },
                                "movement": { "steps": 9850 },
                                "stress": { "avgLevel": 26 },
                                "bodyBattery": { "maxValue": 91, "minValue": 22, "chargedValue": 64 },
                            },
                            { "calendarDate": t_str },
                        ]
                    })
                    .to_string()
                    .into_bytes(),
                };
            }
            if req.url.starts_with(&format!("{GARMIN_PERSONAL_API_BASE}/hrv-service/hrv/daily/")) {
                hc.set(hc.get() + 1);
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: br#"{"hrvSummaries":[]}"#.to_vec(),
                };
            }
            if req.url.starts_with(&format!("{GARMIN_PERSONAL_API_BASE}/sleep-service/sleep/dailySleepSummariesByDate")) {
                sc.set(sc.get() + 1);
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!({
                        "dailySleepDTO": {
                            "calendarDate": y_str,
                            "sleepTimeSeconds": 27000,
                            "sleepScores": { "overall": { "value": 83 } },
                        }
                    })
                    .to_string()
                    .into_bytes(),
                };
            }
            if req.url.starts_with(&format!("{GARMIN_PERSONAL_API_BASE}/wellness-service/wellness/bodyBattery/reports/daily")) {
                bc.set(bc.get() + 1);
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: b"[]".to_vec(),
                };
            }
            HttpResponseOut {
                status: 200,
                headers: vec![],
                body: br#"{"dailyWeightSummaries":[]}"#.to_vec(),
            }
        });

        let _ = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/garmin/connect",
                vec![("Cookie", &cookie)],
                &json!({ "api_key": "garmin-v2-test-key-123456" }),
            )
            .await;

        let uid = rt
            .db_first("SELECT id FROM user ORDER BY createdAt DESC LIMIT 1", &[])
            .await
            .ok()
            .flatten()
            .and_then(|r| r["id"].as_str().map(ToOwned::to_owned))
            .unwrap_or_default();

        // Pre-insert legacy all-null row for today
        let _ = rt
            .db_run(
                "INSERT INTO daily_biometrics (user_id, day, source) VALUES (?, ?, 'garmin_personal')",
                &[SqlVal::from(uid.as_str()), SqlVal::from(today.as_str())],
            )
            .await;

        let p1 = sync_garmin_user(
            rt.as_ref(),
            &uid,
            GarminSyncOptions {
                start_date: Some(yesterday.clone()),
                end_date: Some(today.clone()),
                max_activities: Some(1),
                include_biometrics: Some(true),
                skip_pmc_recompute: true,
                ..Default::default()
            },
        )
        .await
        .unwrap_or_else(|e| panic!("page1 failed: {e}"));
        assert!(p1.ok);
        assert_eq!(p1.activities_imported, 1);
        assert!(p1.has_more);
        assert_eq!(p1.remaining_activities, 1);
        assert_eq!(p1.biometrics_upserted, 1);
        assert_eq!(bb_calls.get(), 1);

        let p2 = sync_garmin_user(
            rt.as_ref(),
            &uid,
            GarminSyncOptions {
                start_date: Some(yesterday.clone()),
                end_date: Some(today.clone()),
                max_activities: Some(1),
                include_biometrics: Some(false),
                skip_pmc_recompute: true,
                ..Default::default()
            },
        )
        .await
        .unwrap_or_else(|e| panic!("page2 failed: {e}"));
        assert!(p2.ok);
        assert_eq!(p2.activities_imported, 1);
        assert_eq!(p2.activities_skipped, 1);
        assert!(!p2.has_more);
        assert_eq!(hrv_calls.get(), 1);
        assert_eq!(sleep_calls.get(), 1);

        let bio = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/fitness/biometrics?days=14",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(bio["summary"]["latest"]["day"], json!(yesterday));
        assert_eq!(bio["summary"]["latest"]["resting_hr_bpm"], json!(49));
        assert_eq!(bio["summary"]["latest"]["body_battery_high"], json!(91));
        assert_eq!(bio["summary"]["latest"]["sleep_score"], json!(83));
        assert_eq!(bio["summary"]["resting_hr_7d_avg"], json!(49.0));
        assert_eq!(bio["summary"]["sleep_score_7d_avg"], json!(83.0));
    });
}

#[test]
fn garmin_evening_utc_maps_to_toronto_ride_day_and_caps_explicit_range() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_USER_EMAILS", Some("garmin-tz@example.com"));
        let cookie =
            create_test_session(&rt, "Garmin TZ", "garmin-tz@example.com", true, true).await;
        let now_s = now_unix_s(rt.as_ref());

        let uid = rt
            .db_first("SELECT id FROM user ORDER BY createdAt DESC LIMIT 1", &[])
            .await
            .ok()
            .flatten()
            .and_then(|r| r["id"].as_str().map(ToOwned::to_owned))
            .unwrap_or_default();
        let _ = rt
            .db_run(
                "UPDATE athlete_profile SET timezone = 'America/Toronto' WHERE user_id = ?",
                &[SqlVal::from(uid.as_str())],
            )
            .await;

        rt.set_http_mock(move |req| {
            if req.url == format!(
                "{GARMIN_PERSONAL_API_BASE}/personalapitoken-service/personal-api/personal-api-key/token"
            ) {
                let payload = URL_SAFE_NO_PAD
                    .encode(json!({ "sub": "garmin-tz", "exp": now_s + 86400 }).to_string());
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: format!("eyJhbGciOiJSUzI1NiJ9.{payload}.sig").into_bytes(),
                };
            }
            if req.url.starts_with(&format!(
                "{GARMIN_PERSONAL_API_BASE}/activitylist-service/activities/search/activities"
            )) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!([{
                        "activityId": 9200001,
                        "activityName": "Evening Toronto Run",
                        "activityType": { "typeKey": "running" },
                        "startTimeGMT": "2026-07-15 02:30:00",
                        "duration": 1800,
                        "distance": 3000,
                    }])
                    .to_string()
                    .into_bytes(),
                };
            }
            if req.url == format!(
                "{GARMIN_PERSONAL_API_BASE}/download-service/files/activity/9200001"
            ) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: build_auto_lap_run_fit_bytes(),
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
                &json!({ "api_key": "garmin-tz-test-key-123456" }),
            )
            .await;
        assert_eq!(conn.status, 200);

        let sync = sync_garmin_user(
            rt.as_ref(),
            &uid,
            GarminSyncOptions {
                start_date: Some("2026-07-14".to_owned()),
                end_date: Some("2026-07-15".to_owned()),
                include_biometrics: Some(false),
                skip_pmc_recompute: true,
                ..Default::default()
            },
        )
        .await
        .unwrap_or_else(|e| panic!("sync failed: {e}"));
        assert!(sync.ok);
        assert_eq!(sync.activities_imported, 1);

        let rides = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/rides?sport=running",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(rides["rides"][0]["ride_day"], json!("2026-07-14"));
        let ride_uuid = rides["rides"][0]["ride_uuid"].as_str().unwrap_or("");
        let detail = resp_val(
            &rt.req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/rides/{ride_uuid}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert!(detail["laps"].as_array().map(Vec::len).unwrap_or(0) >= 3);

        let too_long = sync_garmin_user(
            rt.as_ref(),
            &uid,
            GarminSyncOptions {
                start_date: Some("2026-07-01".to_owned()),
                end_date: Some("2026-10-15".to_owned()),
                include_biometrics: Some(false),
                ..Default::default()
            },
        )
        .await;
        assert!(
            too_long
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default()
                .contains("90 days"),
            "explicit range must be capped at 90 days"
        );
    });
}

#[test]
fn garmin_maps_mobility_and_populates_running_auto_laps() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_USER_EMAILS", Some("garmin-sports@example.com"));
        let cookie = create_test_session(
            &rt,
            "Garmin Sports",
            "garmin-sports@example.com",
            true,
            true,
        )
        .await;
        let now_s = now_unix_s(rt.as_ref());

        let uid = rt
            .db_first("SELECT id FROM user ORDER BY createdAt DESC LIMIT 1", &[])
            .await
            .ok()
            .flatten()
            .and_then(|r| r["id"].as_str().map(ToOwned::to_owned))
            .unwrap_or_default();

        rt.set_http_mock(move |req| {
            if req.url == format!(
                "{GARMIN_PERSONAL_API_BASE}/personalapitoken-service/personal-api/personal-api-key/token"
            ) {
                let payload = URL_SAFE_NO_PAD
                    .encode(json!({ "sub": "garmin-sports", "exp": now_s + 86400 }).to_string());
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: format!("eyJhbGciOiJSUzI1NiJ9.{payload}.sig").into_bytes(),
                };
            }
            if req.url.starts_with(&format!(
                "{GARMIN_PERSONAL_API_BASE}/activitylist-service/activities/search/activities"
            )) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: json!([
                        {
                            "activityId": 9300001,
                            "activityName": "No-Lap Run",
                            "activityType": { "typeKey": "running" },
                            "startTimeGMT": "2026-08-01 12:00:00",
                            "duration": 1800,
                            "distance": 3000,
                        },
                        {
                            "activityId": 9300002,
                            "activityName": "Yoga Mobility",
                            "activityType": { "typeKey": "mobility" },
                            "startTimeGMT": "2026-08-01 13:00:00",
                            "duration": 1800,
                            "distance": 0,
                        }
                    ])
                    .to_string()
                    .into_bytes(),
                };
            }
            if req.url == format!(
                "{GARMIN_PERSONAL_API_BASE}/download-service/files/activity/9300001"
            ) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: build_auto_lap_run_fit_bytes(),
                };
            }
            if req.url == format!(
                "{GARMIN_PERSONAL_API_BASE}/download-service/files/activity/9300002"
            ) {
                return HttpResponseOut {
                    status: 200,
                    headers: vec![],
                    body: build_mobility_fit_bytes(),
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
                &json!({ "api_key": "garmin-sports-test-key-123456" }),
            )
            .await;
        assert_eq!(conn.status, 200);

        let sync = sync_garmin_user(
            rt.as_ref(),
            &uid,
            GarminSyncOptions {
                start_date: Some("2026-08-01".to_owned()),
                end_date: Some("2026-08-01".to_owned()),
                include_biometrics: Some(false),
                skip_pmc_recompute: true,
                ..Default::default()
            },
        )
        .await
        .unwrap_or_else(|e| panic!("sync failed: {e}"));
        assert!(sync.ok);
        assert_eq!(sync.activities_imported, 2);

        let running = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/rides?sport=running",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(running["rides"].as_array().map(Vec::len), Some(1));
        let run_uuid = running["rides"][0]["ride_uuid"].as_str().unwrap_or("");
        let run_detail = resp_val(
            &rt.req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/rides/{run_uuid}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert!(run_detail["laps"].as_array().map(Vec::len).unwrap_or(0) >= 3);

        let mobility = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/rides?sport=mobility",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(mobility["rides"].as_array().map(Vec::len), Some(1));
    });
}
