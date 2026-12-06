use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use paincave_core::import::ArchiveLapSummary;
use paincave_core::import::{
    ArchiveActivityParams, ArchiveExternalProvider, ArchiveSport, build_archive_activity_item,
};
use paincave_worker::runtime::{HttpMethod, Runtime, SqlVal, row_i64, row_opt_f64, row_str};
use paincave_worker::services::rides_service::{
    BiometricsUpsertRow, upsert_daily_biometrics_batch,
};
use serde_json::{Value, json};

use crate::common::{TestRuntime, create_test_session, mcp_call, resp_val, run_local};

async fn importer_token(rt: &std::rc::Rc<TestRuntime>) -> String {
    rt.set_env("ALLOWED_USER_EMAILS", Some("owner@example.com"));
    let cookie = create_test_session(rt, "Owner", "owner@example.com", true, true).await;
    resp_val(
        &rt.json_req(
            HttpMethod::Post,
            "https://paincave.test/api/auth/tokens",
            vec![("Cookie", &cookie)],
            &json!({ "label": "Local Archive CLI", "scope": "importer" }),
        )
        .await,
    )["token"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

fn simple_item(uuid: &str, external_id: &str) -> paincave_core::import::NormalizedArchiveBatchItem {
    build_archive_activity_item(ArchiveActivityParams {
        ride_uuid: uuid.to_owned(),
        external_provider: ArchiveExternalProvider::StravaArchive,
        external_id: external_id.to_owned(),
        name: "Easy Run".to_owned(),
        started_at: "2025-03-01T12:00:00Z".to_owned(),
        sport: ArchiveSport::Running,
        sub_sport: None,
        duration_s: Some(1800),
        elapsed_s: Some(1800),
        distance_m: Some(5000.0),
        elevation_gain_m: None,
        avg_hr: Some(150),
        max_hr: None,
        avg_power: None,
        notes: None,
        ftp_watts: None,
        threshold_pace_s_per_km: Some(280.0),
        lthr_bpm: None,
        hrmax_bpm: None,
        weight_kg: None,
        fit_bytes: None,
        gpx_xml: None,
    })
    .unwrap_or_else(|e| panic!("item failed: {e}"))
}

async fn count(rt: &std::rc::Rc<TestRuntime>, sql: &str) -> i64 {
    match rt.db_first(sql, &[]).await {
        Ok(Some(row)) => row_i64(&row, "n"),
        other => panic!("count query failed: {other:?}"),
    }
}

#[test]
fn import_batch_validates_everything_before_writing() {
    run_local(|rt| async move {
        let tok = importer_token(&rt).await;
        let url = "https://paincave.test/api/import/batch";
        let good = simple_item("550e8400-e29b-41d4-a716-446655440a01", "ok-1");
        let bad = simple_item("550e8400-e29b-41d4-a716-446655440a02", "bad-b64");

        let mut bad_json = serde_json::to_value(&bad).unwrap_or_default();
        bad_json["fit_base64"] = json!("!!!not base64!!!");
        let resp = rt
            .json_req(
                HttpMethod::Post,
                url,
                vec![("X-Importer-Token", &tok)],
                &json!({ "activities": [good, bad_json], "biometrics": [] }),
            )
            .await;
        assert_eq!(resp.status, 400);
        let msg = String::from_utf8_lossy(&resp.body).into_owned();
        assert!(
            msg.contains("activities[1]") && msg.contains("bad-b64"),
            "{msg}"
        );

        let big = STANDARD.encode(vec![0u8; 13 * 1024 * 1024]);
        let mut a =
            serde_json::to_value(simple_item("550e8400-e29b-41d4-a716-446655440a03", "big-1"))
                .unwrap_or_default();
        a["fit_base64"] = json!(big.clone());
        let mut b =
            serde_json::to_value(simple_item("550e8400-e29b-41d4-a716-446655440a04", "big-2"))
                .unwrap_or_default();
        b["fit_base64"] = json!(big);
        let resp = rt
            .json_req(
                HttpMethod::Post,
                url,
                vec![("X-Importer-Token", &tok)],
                &json!({ "activities": [a, b], "biometrics": [] }),
            )
            .await;
        assert_eq!(resp.status, 413);

        let resp = rt
            .json_req(
                HttpMethod::Post,
                url,
                vec![("X-Importer-Token", &tok)],
                &json!({
                    "activities": [simple_item("550e8400-e29b-41d4-a716-446655440a05", "ok-2")],
                    "biometrics": [{ "day": "2025-02-30", "resting_hr_bpm": 50 }],
                }),
            )
            .await;
        assert_eq!(resp.status, 400);

        assert_eq!(count(&rt, "SELECT COUNT(*) AS n FROM rides").await, 0);
        assert_eq!(
            count(&rt, "SELECT COUNT(*) AS n FROM daily_biometrics").await,
            0
        );
    });
}

#[test]
fn reimport_repairs_missing_child_rows_and_stores_empty_fit_key() {
    run_local(|rt| async move {
        let tok = importer_token(&rt).await;
        let mut item = simple_item("550e8400-e29b-41d4-a716-446655440b01", "repair-1");
        item.tss_source = Some("hr".to_owned());
        item.laps = (0..3)
            .map(|i| ArchiveLapSummary {
                lap_index: i,
                duration_s: 600,
                distance_m: Some(1666.0),
                avg_pace_s_per_km: None,
                gap_s_per_km: None,
                avg_power: None,
                avg_hr: Some(150),
                max_hr: None,
                avg_cadence: None,
                elevation_gain_m: None,
                elevation_loss_m: None,
            })
            .collect();
        let body = json!({ "activities": [item], "biometrics": [] });
        let url = "https://paincave.test/api/import/batch";

        let first = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                url,
                vec![("X-Importer-Token", &tok)],
                &body,
            )
            .await,
        );
        assert_eq!(first["imported"], json!(1));
        assert_eq!(
            count(&rt, "SELECT COUNT(*) AS n FROM activity_laps").await,
            3
        );

        let row = rt
            .db_first("SELECT r2_fit_key, tss_source FROM rides", &[])
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        assert_eq!(row_str(&row, "r2_fit_key"), "");
        assert_eq!(row_str(&row, "tss_source"), "hr");

        rt.db_batch(vec![("DELETE FROM activity_laps".to_owned(), vec![])])
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let second = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                url,
                vec![("X-Importer-Token", &tok)],
                &body,
            )
            .await,
        );
        assert_eq!(second["skipped"], json!(1));
        assert_eq!(
            count(&rt, "SELECT COUNT(*) AS n FROM activity_laps").await,
            3
        );
    });
}

#[test]
fn biometrics_upsert_filters_impossible_values_and_guards_source() {
    run_local(|rt| async move {
        let _ = importer_token(&rt).await;
        let user_id = match rt.db_first("SELECT id FROM user LIMIT 1", &[]).await {
            Ok(Some(r)) => row_str(&r, "id"),
            other => panic!("no user: {other:?}"),
        };
        let first = BiometricsUpsertRow {
            day: "2026-01-10".to_owned(),
            hrv_rmssd_ms: Some(55.0),
            source: Some("garmin_personal".to_owned()),
            ..Default::default()
        };
        upsert_daily_biometrics_batch(rt.as_ref(), &user_id, &[first])
            .await
            .unwrap_or_else(|e| panic!("{e}"));

        let junk = BiometricsUpsertRow {
            day: "2026-01-10".to_owned(),
            spo2_avg: Some(150.0),
            weight_kg: Some(5.0),
            sleep_score: Some(400),
            hrv_rmssd_ms: Some(0.0),
            raw_json: Some("x".repeat(40 * 1024)),
            source: Some("other_source".to_owned()),
            ..Default::default()
        };
        upsert_daily_biometrics_batch(rt.as_ref(), &user_id, &[junk])
            .await
            .unwrap_or_else(|e| panic!("{e}"));
        let row = rt
            .db_first(
                "SELECT source, hrv_rmssd_ms, spo2_avg, weight_kg, sleep_score, raw_json
                 FROM daily_biometrics WHERE user_id = ? AND day = '2026-01-10'",
                &[SqlVal::from(user_id.as_str())],
            )
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        assert_eq!(row_str(&row, "source"), "garmin_personal");
        assert_eq!(row_opt_f64(&row, "hrv_rmssd_ms"), Some(55.0));
        assert_eq!(row_opt_f64(&row, "spo2_avg"), None);
        assert_eq!(row_opt_f64(&row, "weight_kg"), None);
        assert_eq!(row_opt_f64(&row, "sleep_score"), None);
        assert_eq!(row_str(&row, "raw_json"), "{}");

        let bad_day = BiometricsUpsertRow {
            day: "2026-13-01".to_owned(),
            ..Default::default()
        };
        assert!(
            upsert_daily_biometrics_batch(rt.as_ref(), &user_id, &[bad_day])
                .await
                .is_err()
        );
    });
}

#[test]
fn imports_multi_year_archive_idempotently_rebuilds_pmc_and_serves_history_tool() {
    run_local(|rt| async move {
        rt.set_env("ALLOWED_USER_EMAILS", Some("owner@example.com"));
        let cookie = create_test_session(&rt, "Owner", "owner@example.com", true, true).await;

        let imp_tok = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/tokens",
                vec![("Cookie", &cookie)],
                &json!({ "label": "Local Archive CLI", "scope": "importer" }),
            )
            .await,
        )["token"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let mcp_tok = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/tokens",
                vec![("Cookie", &cookie)],
                &json!({ "label": "MCP", "scope": "mcp" }),
            )
            .await,
        )["token"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let a1 = build_archive_activity_item(ArchiveActivityParams {
            ride_uuid: "550e8400-e29b-41d4-a716-446655442024".to_owned(),
            external_provider: ArchiveExternalProvider::StravaArchive,
            external_id: "strava-2024-1".to_owned(),
            name: "2024 Base Ride".to_owned(),
            started_at: "2024-06-15T12:00:00Z".to_owned(),
            sport: ArchiveSport::Cycling,
            sub_sport: None,
            duration_s: Some(5400),
            elapsed_s: Some(5400),
            distance_m: Some(48000.0),
            elevation_gain_m: None,
            avg_hr: Some(148),
            max_hr: None,
            avg_power: Some(215),
            notes: None,
            ftp_watts: Some(250),
            threshold_pace_s_per_km: None,
            lthr_bpm: None,
            hrmax_bpm: None,
            weight_kg: None,
            fit_bytes: None,
            gpx_xml: None,
        })
        .unwrap_or_else(|e| panic!("item 1 failed: {e}"));

        let a2 = build_archive_activity_item(ArchiveActivityParams {
            ride_uuid: "550e8400-e29b-41d4-a716-446655442026".to_owned(),
            external_provider: ArchiveExternalProvider::StravaArchive,
            external_id: "strava-2026-1".to_owned(),
            name: "2026 Tempo 10K".to_owned(),
            started_at: "2026-09-10T11:00:00Z".to_owned(),
            sport: ArchiveSport::Running,
            sub_sport: None,
            duration_s: Some(2700),
            elapsed_s: Some(2700),
            distance_m: Some(10000.0),
            elevation_gain_m: None,
            avg_hr: Some(162),
            max_hr: None,
            avg_power: None,
            notes: None,
            ftp_watts: None,
            threshold_pace_s_per_km: Some(270.0),
            lthr_bpm: None,
            hrmax_bpm: None,
            weight_kg: None,
            fit_bytes: None,
            gpx_xml: None,
        })
        .unwrap_or_else(|e| panic!("item 2 failed: {e}"));

        let imp1 = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/api/import/batch",
                vec![("X-Importer-Token", &imp_tok)],
                &json!({
                    "source": "strava_archive",
                    "activities": [a1, a2],
                    "biometrics": [
                        { "day": "2026-09-10", "hrv_rmssd_ms": 58, "resting_hr_bpm": 50, "sleep_score": 82 }
                    ],
                }),
            )
            .await,
        );
        assert_eq!(
            imp1,
            json!({
                "ok": true,
                "imported": 2,
                "skipped": 0,
                "biometrics_upserted": 1,
                "failed": []
            })
        );

        let mut dup_a1 = a1;
        dup_a1.summary.ride_uuid = "550e8400-e29b-41d4-a716-446655449900".to_owned();
        let mut dup_a2 = a2;
        dup_a2.summary.ride_uuid = "550e8400-e29b-41d4-a716-446655449901".to_owned();

        let imp2 = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/api/import/batch",
                vec![("X-Importer-Token", &imp_tok)],
                &json!({
                    "source": "strava_archive",
                    "activities": [dup_a1, dup_a2],
                    "biometrics": [],
                }),
            )
            .await,
        );
        assert_eq!(imp2["imported"], json!(0));
        assert_eq!(imp2["skipped"], json!(2));

        let pmc_res = resp_val(
            &rt.req(
                HttpMethod::Post,
                "https://paincave.test/api/import/rebuild-pmc",
                vec![("X-Importer-Token", &imp_tok)],
                vec![],
            )
            .await,
        );
        assert_eq!(pmc_res["ok"], json!(true));
        assert_eq!(pmc_res["earliest_day"], json!("2024-06-15"));
        assert!(pmc_res["days_computed"].as_u64().unwrap_or(0) > 100);

        let hist = mcp_call(
            &rt,
            &mcp_tok,
            "get_training_history_summary",
            json!({ "years": 5 }),
        )
        .await;
        assert_eq!(hist["isError"], json!(false));
        let sc: &Value = &hist["structuredContent"];
        assert_eq!(sc["total_activities"], json!(2));
        assert_eq!(sc["yearly_rollups"].as_array().map(Vec::len), Some(2));
    });
}

#[test]
fn import_batch_reports_partial_failures_without_stopping_later_items() {
    run_local(|rt| async move {
        let tok = importer_token(&rt).await;
        rt.db_run(
            "INSERT INTO user (id, name, email, emailVerified, createdAt, updatedAt)
             VALUES ('other-user', 'Other', 'other@example.com', 1, '2026-01-01', '2026-01-01')",
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("insert other user: {e}"));
        rt.db_run(
            "INSERT INTO rides (
               ride_uuid, user_id, sport, name, source, started_at, ride_day,
               r2_fit_key, duration_s, elapsed_s, ftp_snapshot
             ) VALUES (
               '550e8400-e29b-41d4-a716-446655440099', 'other-user', 'running',
               'Other Ride', 'external_sync', '2026-01-01T12:00:00Z', '2026-01-01',
               '', 1800, 1800, 250
             )",
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("insert cross-user ride: {e}"));

        let bad = simple_item("550e8400-e29b-41d4-a716-446655440099", "bad-owner");
        let good = simple_item("550e8400-e29b-41d4-a716-446655440098", "good-after-failure");
        let resp = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/import/batch",
                vec![("X-Importer-Token", &tok)],
                &json!({ "activities": [bad, good], "biometrics": [] }),
            )
            .await;
        assert_eq!(resp.status, 207);
        let val = resp_val(&resp);
        assert_eq!(val["ok"], json!(false));
        assert_eq!(val["imported"], json!(1));
        assert_eq!(val["skipped"], json!(0));
        assert_eq!(val["failed"].as_array().map(Vec::len), Some(1));
        assert_eq!(val["failed"][0]["index"], json!(0));
        assert_eq!(val["failed"][0]["external_id"], json!("bad-owner"));
    });
}

#[test]
fn import_batch_chunks_more_than_100_laps() {
    run_local(|rt| async move {
        let tok = importer_token(&rt).await;
        let mut item = simple_item("550e8400-e29b-41d4-a716-446655440097", "many-laps");
        item.laps = (0..150)
            .map(|lap_index| ArchiveLapSummary {
                lap_index,
                duration_s: 12,
                distance_m: Some(40.0),
                avg_pace_s_per_km: Some(300.0),
                gap_s_per_km: None,
                avg_power: None,
                avg_hr: Some(150),
                max_hr: None,
                avg_cadence: None,
                elevation_gain_m: None,
                elevation_loss_m: None,
            })
            .collect();
        let resp = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/import/batch",
                vec![("X-Importer-Token", &tok)],
                &json!({ "activities": [item], "biometrics": [] }),
            )
            .await;
        assert_eq!(resp.status, 200);
        let val = resp_val(&resp);
        assert_eq!(val["imported"], json!(1));
        assert_eq!(
            count(&rt, "SELECT COUNT(*) AS n FROM activity_laps").await,
            150
        );
    });
}
