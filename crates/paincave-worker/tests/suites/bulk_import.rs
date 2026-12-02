use paincave_core::import::{
    ArchiveActivityParams, ArchiveExternalProvider, ArchiveSport, build_archive_activity_item,
};
use paincave_worker::runtime::HttpMethod;
use serde_json::{Value, json};

use crate::common::{create_test_session, mcp_call, resp_val, run_local};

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
            json!({ "ok": true, "imported": 2, "skipped": 0, "biometrics_upserted": 1 })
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
