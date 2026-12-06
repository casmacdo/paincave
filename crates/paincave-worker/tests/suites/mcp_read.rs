use paincave_worker::multipart::MultipartBuilder;
use paincave_worker::runtime::{HttpMethod, R2PutMeta, Runtime, SqlVal, shift_day, today_utc_day};
use serde_json::{Value, json};

use crate::common::{TEST_BRIDGE_TOKEN, TEST_MCP_TOKEN, mcp_call, resp_val, run_local};

fn build_minimal_fit(samples_count: u32, base_ts: u32) -> Vec<u8> {
    let mut data = Vec::new();
    // Def 0 -> global 20 (record): timestamp(253,4), hr(3,1), cad(4,1), power(7,2), speed(6,2)
    data.extend_from_slice(&[
        0x40, 0x00, 0x00, 20, 0, 5, 253, 4, 0x86, 3, 1, 0x02, 4, 1, 0x02, 7, 2, 0x84, 6, 2, 0x84,
    ]);
    for i in 0..samples_count {
        data.push(0x00);
        data.extend_from_slice(&(base_ts + i).to_le_bytes());
        data.push(140 + (i % 15) as u8);
        data.push(90);
        data.extend_from_slice(&(220u16 + (i % 20) as u16).to_le_bytes());
        data.extend_from_slice(&8500u16.to_le_bytes());
    }
    let mut out = vec![0u8; 14];
    out[0] = 14;
    out[1] = 0x20;
    out[2..4].copy_from_slice(&2100u16.to_le_bytes());
    out[4..8].copy_from_slice(&(data.len() as u32).to_le_bytes());
    out[8..12].copy_from_slice(b".FIT");
    out.extend_from_slice(&data);
    out.extend_from_slice(&[0u8, 0u8]);
    out
}

#[test]
fn challenges_unauthenticated_mcp_with_rfc9728_and_exercises_read_tools() {
    run_local(|rt| async move {
        let unauth = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/mcp",
                vec![],
                &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }),
            )
            .await;
        assert_eq!(unauth.status, 401);
        assert!(unauth.header("WWW-Authenticate").unwrap_or("").contains(
            r#"resource_metadata="https://paincave.test/.well-known/oauth-protected-resource""#
        ));

        let init1 = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/mcp",
                vec![("Authorization", &format!("Bearer {TEST_MCP_TOKEN}"))],
                &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-03-26" } }),
            )
            .await,
        );
        assert_eq!(init1["result"]["serverInfo"]["name"], json!("paincave-mcp"));
        assert_eq!(init1["result"]["protocolVersion"], json!("2025-03-26"));

        let init2 = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/mcp",
                vec![("Authorization", &format!("Bearer {TEST_MCP_TOKEN}"))],
                &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }),
            )
            .await,
        );
        assert_eq!(init2["result"]["protocolVersion"], json!("2025-06-18"));

        let list = resp_val(
            &rt.json_req(
                HttpMethod::Post,
                "https://paincave.test/mcp",
                vec![("Authorization", &format!("Bearer {TEST_MCP_TOKEN}"))],
                &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
            )
            .await,
        );
        let tools = list["result"]["tools"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(tools.len(), 30);
        assert!(
            tools
                .iter()
                .any(|t| t["name"] == json!("get_ride_timeseries"))
        );
        assert!(
            tools
                .iter()
                .any(|t| t["name"] == json!("get_training_history_summary"))
        );
        assert!(tools.iter().any(|t| t["name"] == json!("create_workout")));

        let today = today_utc_day(rt.as_ref());
        let _ = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "log_threshold_update",
            json!({ "effective_from": today, "ftp_watts": 260, "lthr_bpm": 172, "hrmax_bpm": 190, "weight_kg": 72 }),
        )
        .await;
        let _ = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "save_coaching_note",
            json!({ "category": "preference", "content": "Prefers 90rpm cadence" }),
        )
        .await;

        let golden: Value = serde_json::from_str(include_str!(
            "../../../paincave-core/fixtures/golden-ride.json"
        ))
        .unwrap_or_default();
        let created_w = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "create_workout",
            json!({ "spec": golden["workout_spec"] }),
        )
        .await;
        let workout_id = created_w["structuredContent"]["workout_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let ride_uuid = "550e8400-e29b-41d4-a716-446655440099";
        let fit_bytes = build_minimal_fit(45, 1_164_640_000);
        let exp = &golden["expected"];
        let summary = json!({
            "ride_uuid": ride_uuid,
            "name": golden["workout_spec"]["name"],
            "source": "indoor_bridge",
            "workout_id": workout_id,
            "started_at": format!("{today}T10:00:00Z"),
            "ride_day": today,
            "duration_s": exp["duration_s"],
            "elapsed_s": exp["elapsed_s"],
            "work_kj": exp["work_kj"],
            "avg_power": exp["avg_power"],
            "np_watts": exp["np_watts"],
            "intensity_factor": exp["intensity_factor"],
            "tss": 62,
            "variability_index": exp["variability_index"],
            "avg_hr": exp["avg_hr"],
            "max_hr": exp["max_hr"],
            "efficiency_factor": exp["efficiency_factor"],
            "pw_hr_decoupling": exp["pw_hr_decoupling"],
            "hrr_60s": exp["hrr_60s"],
            "time_gt_90_hrmax_s": exp["time_gt_90_hrmax_s"],
            "avg_cadence": exp["avg_cadence"],
            "compliance_pct": exp["compliance_pct"],
            "power_zones": exp["power_zones"],
            "hr_zones": exp["hr_zones"],
            "quality_flags": exp["quality_flags"],
            "ftp_snapshot": 260,
            "lthr_snapshot": 172,
            "hrmax_snapshot": 190,
            "weight_kg_snapshot": 72,
            "intervals": exp["intervals"],
            "peaks": exp["peaks"],
        });
        let (ct, body) = MultipartBuilder::new()
            .text(
                "summary",
                &serde_json::to_string(&summary).unwrap_or_default(),
            )
            .file("fit", "ride.fit", "application/vnd.ant.fit", &fit_bytes)
            .finish();
        let up = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![("X-Bridge-Token", TEST_BRIDGE_TOKEN), ("Content-Type", &ct)],
                body,
            )
            .await;
        assert_eq!(up.status, 201);

        let ctx_res = mcp_call(&rt, TEST_MCP_TOKEN, "get_athlete_context", json!({})).await;
        assert_eq!(
            ctx_res["structuredContent"]["latest_thresholds"]["ftp_watts"],
            json!(260)
        );
        assert!(
            !ctx_res["structuredContent"]["coaching_notes"]
                .as_array()
                .map(Vec::is_empty)
                .unwrap_or(true)
        );

        let fit_ov = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_fitness_overview",
            json!({ "days": 42 }),
        )
        .await;
        assert!(
            fit_ov["structuredContent"]["current_pmc"]["ctl"]
                .as_f64()
                .unwrap_or(0.0)
                > 0.0
        );

        // String & null argument coercion
        let fit_str = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_fitness_overview",
            json!({ "days": "42" }),
        )
        .await;
        assert_eq!(fit_str["isError"], json!(false));
        let fit_null = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_fitness_overview",
            json!({ "days": null }),
        )
        .await;
        assert_eq!(fit_null["isError"], json!(false));

        let recent = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "list_recent_rides",
            json!({ "days": "14", "limit": "5", "source": null }),
        )
        .await;
        assert_eq!(recent["isError"], json!(false));
        assert_eq!(
            recent["structuredContent"]["rides"][0]["ride_uuid"],
            json!(ride_uuid)
        );

        let prm_path = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/.well-known/oauth-protected-resource/mcp",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(prm_path.status, 200);
        assert_eq!(
            resp_val(&prm_path)["resource"],
            json!("https://paincave.test/mcp")
        );

        let unknown_mcp = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/mcp/unknown",
                vec![],
                vec![],
            )
            .await;
        assert_eq!(unknown_mcp.status, 404);

        let detail = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_ride_detail",
            json!({ "ride_uuid": ride_uuid }),
        )
        .await;
        assert_eq!(
            detail["structuredContent"]["intervals"]
                .as_array()
                .map(Vec::len),
            exp["intervals"].as_array().map(Vec::len)
        );
        assert_eq!(
            detail["structuredContent"]["workout"]["id"],
            json!(workout_id)
        );

        let ts = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_ride_timeseries",
            json!({ "ride_uuid": ride_uuid, "bucket_seconds": 15 }),
        )
        .await;
        assert_eq!(ts["structuredContent"]["raw_samples"], json!(45));
        assert_eq!(
            ts["structuredContent"]["points"].as_array().map(Vec::len),
            Some(3)
        );

        let cal = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_calendar",
            json!({ "start_date": today, "end_date": today }),
        )
        .await;
        assert!(
            !cal["structuredContent"]["completed_rides"]
                .as_array()
                .map(Vec::is_empty)
                .unwrap_or(true)
        );

        let lw = mcp_call(&rt, TEST_MCP_TOKEN, "list_workouts", json!({})).await;
        assert!(
            !lw["structuredContent"]["workouts"]
                .as_array()
                .map(Vec::is_empty)
                .unwrap_or(true)
        );

        let gw = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_workout",
            json!({ "workout_id": workout_id }),
        )
        .await;
        assert_eq!(gw["structuredContent"]["id"], json!(workout_id));
    });
}

#[test]
fn rejects_invalid_sports_and_inverted_calendar_ranges() {
    run_local(|rt| async move {
        let invalid_sport = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "list_activities",
            json!({ "sport": "invalid_sport" }),
        )
        .await;
        assert_eq!(invalid_sport["isError"], json!(true));
        assert!(
            invalid_sport["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("unknown sport")
        );

        let reversed = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_calendar",
            json!({
                "start_date": "2026-12-10",
                "end_date": "2026-12-01"
            }),
        )
        .await;
        assert_eq!(reversed["isError"], json!(true));
        assert!(
            reversed["content"][0]["text"]
                .as_str()
                .unwrap_or("")
                .contains("start_date must be on or before end_date")
        );
    });
}

struct SeedRide<'a> {
    uuid: &'a str,
    user_id: &'a str,
    day: &'a str,
    sport: &'a str,
    fit_bytes: i64,
    pace: Option<f64>,
}

async fn seed_ride(rt: &dyn Runtime, r: &SeedRide<'_>) {
    let res = rt
        .db_run(
            "INSERT INTO rides (ride_uuid, user_id, name, source, started_at, ride_day, r2_fit_key,
                                fit_bytes, duration_s, elapsed_s, tss, ftp_snapshot, sport,
                                avg_pace_s_per_km, efficiency_factor)
             VALUES (?, ?, ?, 'external_sync', ?, ?, ?, ?, 3600, 3600, 50, 250, ?, ?, 1.5)",
            &[
                SqlVal::from(r.uuid),
                SqlVal::from(r.user_id),
                SqlVal::from(format!("Ride {}", r.uuid)),
                SqlVal::from(format!("{}T08:00:00Z", r.day)),
                SqlVal::from(r.day),
                SqlVal::from(format!("rides/{}.fit", r.uuid)),
                SqlVal::from(r.fit_bytes),
                SqlVal::from(r.sport),
                SqlVal::from(r.pace),
            ],
        )
        .await;
    assert!(res.is_ok(), "seed ride failed: {res:?}");
}

async fn seed_drift(rt: &dyn Runtime, uuid: &str, step: i64, drift: Option<i64>) {
    let res = rt
        .db_run(
            "INSERT INTO ride_intervals (ride_uuid, step_index, label, mode, planned_duration_s,
                                         actual_duration_s, status, hr_drift_bpm)
             VALUES (?, ?, 'Step', 'erg', 300, 300, 'completed', ?)",
            &[SqlVal::from(uuid), SqlVal::from(step), SqlVal::from(drift)],
        )
        .await;
    assert!(res.is_ok(), "seed interval failed: {res:?}");
}

fn tool_text(res: &Value) -> String {
    res["content"][0]["text"].as_str().unwrap_or("").to_owned()
}

#[test]
fn compare_activities_preserves_order_reports_all_missing_and_scopes_user() {
    run_local(|rt| async move {
        let today = today_utc_day(rt.as_ref());
        for (uuid, user) in [
            ("a-1", "default_owner"),
            ("a-2", "default_owner"),
            ("a-3", "someone_else"),
        ] {
            seed_ride(
                rt.as_ref(),
                &SeedRide {
                    uuid,
                    user_id: user,
                    day: &today,
                    sport: "cycling",
                    fit_bytes: 0,
                    pace: None,
                },
            )
            .await;
        }

        let ok = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "compare_activities",
            json!({ "activity_uuids": ["a-2", "a-1", "a-2"] }),
        )
        .await;
        assert_eq!(ok["isError"], json!(false));
        let order: Vec<&str> = ok["structuredContent"]["activities"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x["ride_uuid"].as_str()).collect())
            .unwrap_or_default();
        assert_eq!(order, vec!["a-2", "a-1", "a-2"]);

        let missing = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "compare_activities",
            json!({ "activity_uuids": ["a-1", "nope", "a-3"] }),
        )
        .await;
        assert_eq!(missing["isError"], json!(true));
        assert_eq!(tool_text(&missing), "Activity not found: nope, a-3");
    });
}

#[test]
fn aerobic_trends_averages_interval_drift_in_one_grouped_query() {
    run_local(|rt| async move {
        let today = today_utc_day(rt.as_ref());
        for uuid in ["d-1", "d-2"] {
            seed_ride(
                rt.as_ref(),
                &SeedRide {
                    uuid,
                    user_id: "default_owner",
                    day: &today,
                    sport: "cycling",
                    fit_bytes: 0,
                    pace: None,
                },
            )
            .await;
        }
        seed_drift(rt.as_ref(), "d-1", 0, Some(2)).await;
        seed_drift(rt.as_ref(), "d-1", 1, Some(5)).await;
        seed_drift(rt.as_ref(), "d-1", 2, None).await;

        let res = mcp_call(&rt, TEST_MCP_TOKEN, "get_aerobic_trends", json!({})).await;
        assert_eq!(res["isError"], json!(false));
        let sc = &res["structuredContent"];
        assert_eq!(sc["count"], json!(2));
        let drift_for = |uuid: &str| {
            sc["points"]
                .as_array()
                .and_then(|p| p.iter().find(|x| x["ride_uuid"] == json!(uuid)))
                .map(|x| x["interval_hr_drift_bpm"].clone())
        };
        assert_eq!(drift_for("d-1"), Some(json!(3.5)));
        assert_eq!(drift_for("d-2"), Some(Value::Null));
        assert_eq!(sc["mean_interval_hr_drift_bpm"], json!(3.5));
    });
}

#[test]
fn history_summary_groups_by_year_month_and_sport_in_sql() {
    run_local(|rt| async move {
        let today = today_utc_day(rt.as_ref());
        let day = shift_day(&today, -400).unwrap_or_default();
        let year = day[..4].to_owned();
        let month = day[..7].to_owned();
        for (uuid, sport, pace) in [
            ("h-1", "running", Some(300.0)),
            ("h-2", "running", Some(280.0)),
            ("h-3", "cycling", None),
        ] {
            seed_ride(
                rt.as_ref(),
                &SeedRide {
                    uuid,
                    user_id: "default_owner",
                    day: &day,
                    sport,
                    fit_bytes: 0,
                    pace,
                },
            )
            .await;
        }
        seed_ride(
            rt.as_ref(),
            &SeedRide {
                uuid: "h-x",
                user_id: "someone_else",
                day: &day,
                sport: "running",
                fit_bytes: 0,
                pace: Some(200.0),
            },
        )
        .await;

        let res = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_training_history_summary",
            json!({}),
        )
        .await;
        assert_eq!(res["isError"], json!(false));
        let sc = &res["structuredContent"];
        assert_eq!(sc["total_activities"], json!(3));
        let yearly = sc["yearly_rollups"].as_array().cloned().unwrap_or_default();
        assert_eq!(yearly.len(), 2);
        assert_eq!(yearly[0]["year"], json!(year));
        assert_eq!(yearly[0]["sport"], json!("cycling"));
        assert_eq!(yearly[1]["sport"], json!("running"));
        assert_eq!(yearly[1]["sessions"], json!(2));
        assert_eq!(yearly[1]["hours"], json!(2.0));
        assert_eq!(yearly[1]["fastest_pace_s_per_km"], json!(280.0));
        let monthly = sc["monthly_rollups"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(monthly.len(), 2);
        assert_eq!(monthly[0]["month"], json!(month));
        assert_eq!(monthly[0]["sport"], json!("running"));

        let filtered = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_training_history_summary",
            json!({ "sport": "cycling" }),
        )
        .await;
        assert_eq!(filtered["structuredContent"]["total_activities"], json!(1));
    });
}

#[test]
fn calendar_span_is_capped_at_366_days() {
    run_local(|rt| async move {
        let ok = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_calendar",
            json!({ "start_date": "2026-01-01", "end_date": "2027-01-01" }),
        )
        .await;
        assert_eq!(ok["isError"], json!(false), "{}", tool_text(&ok));

        let too_long = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_calendar",
            json!({ "start_date": "2026-01-01", "end_date": "2027-01-02" }),
        )
        .await;
        assert_eq!(too_long["isError"], json!(true));
        assert!(tool_text(&too_long).contains("at most 366 days"));
    });
}

#[test]
fn timeseries_checks_fit_bytes_doubles_cadence_for_running_only_and_sanitizes_internal_errors() {
    run_local(|rt| async move {
        let today = today_utc_day(rt.as_ref());
        let fit = build_minimal_fit(30, 1_164_640_000);
        for (uuid, sport, fit_bytes) in [
            ("t-run", "running", fit.len() as i64),
            ("t-str", "strength", fit.len() as i64),
            ("t-none", "running", 0),
            ("t-bad", "cycling", 7),
        ] {
            seed_ride(
                rt.as_ref(),
                &SeedRide {
                    uuid,
                    user_id: "default_owner",
                    day: &today,
                    sport,
                    fit_bytes,
                    pace: None,
                },
            )
            .await;
        }
        for uuid in ["t-run", "t-str"] {
            let put = rt
                .r2_put(
                    &format!("rides/{uuid}.fit"),
                    fit.clone(),
                    R2PutMeta {
                        content_type: None,
                        custom: vec![],
                    },
                )
                .await;
            assert!(put.is_ok());
        }
        // Even if bytes exist in R2, fit_bytes == 0 means no telemetry.
        let _ = rt
            .r2_put(
                "rides/t-none.fit",
                fit.clone(),
                R2PutMeta {
                    content_type: None,
                    custom: vec![],
                },
            )
            .await;
        let _ = rt
            .r2_put(
                "rides/t-bad.fit",
                b"garbage".to_vec(),
                R2PutMeta {
                    content_type: None,
                    custom: vec![],
                },
            )
            .await;

        let cadence = |res: &Value| res["structuredContent"]["points"][0]["cadence_rpm"].clone();
        let run = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_ride_timeseries",
            json!({ "ride_uuid": "t-run" }),
        )
        .await;
        assert_eq!(run["isError"], json!(false), "{}", tool_text(&run));
        assert_eq!(cadence(&run), json!(180));
        let strength = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_ride_timeseries",
            json!({ "ride_uuid": "t-str" }),
        )
        .await;
        assert_eq!(cadence(&strength), json!(90));

        let none = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_ride_timeseries",
            json!({ "ride_uuid": "t-none" }),
        )
        .await;
        assert_eq!(none["isError"], json!(true));
        assert!(tool_text(&none).contains("FIT telemetry not available"));

        let bad = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "get_ride_timeseries",
            json!({ "ride_uuid": "t-bad" }),
        )
        .await;
        assert_eq!(bad["isError"], json!(true));
        assert_eq!(
            tool_text(&bad),
            "Internal error while processing the request"
        );
    });
}

#[test]
fn list_workouts_query_treats_like_wildcards_literally() {
    run_local(|rt| async move {
        for name in ["Sweet%Spot 2x20", "Sweet Spot 2x20", "Under_Over"] {
            let created = mcp_call(
                &rt,
                TEST_MCP_TOKEN,
                "create_workout",
                json!({ "spec": {
                    "schema_version": 1,
                    "sport": "cycling",
                    "name": name,
                    "category": "endurance",
                    "steps": [{ "type": "steady", "duration_s": 1800, "target_ftp": 0.6 }]
                }}),
            )
            .await;
            assert_eq!(created["isError"], json!(false), "{}", tool_text(&created));
        }
        let names = |res: &Value| -> Vec<String> {
            res["structuredContent"]["workouts"]
                .as_array()
                .map(|w| {
                    w.iter()
                        .filter_map(|x| x["name"].as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        let pct = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "list_workouts",
            json!({ "query": "sweet%spot" }),
        )
        .await;
        assert_eq!(names(&pct), vec!["Sweet%Spot 2x20".to_owned()]);
        let under = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "list_workouts",
            json!({ "query": "r_o" }),
        )
        .await;
        assert_eq!(names(&under), vec!["Under_Over".to_owned()]);
        let wildcard_only = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "list_workouts",
            json!({ "query": "%" }),
        )
        .await;
        assert_eq!(names(&wildcard_only), vec!["Sweet%Spot 2x20".to_owned()]);
    });
}

#[test]
fn export_workout_mrc_uses_percent_format_distinct_from_erg() {
    run_local(|rt| async move {
        let created = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "create_workout",
            json!({ "spec": {
                "schema_version": 1,
                "sport": "cycling",
                "name": "Export me",
                "category": "endurance",
                "steps": [{ "type": "steady", "duration_s": 1200, "target_ftp": 0.5 }]
            }}),
        )
        .await;
        let wid = created["structuredContent"]["workout_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        let mrc = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "export_workout",
            json!({ "workout_id": wid, "format": "mrc" }),
        )
        .await;
        assert_eq!(mrc["isError"], json!(false), "{}", tool_text(&mrc));
        let text = mrc["structuredContent"]["text"].as_str().unwrap_or("");
        assert!(text.contains("MINUTES PERCENT") && text.contains("0.000\t50.0"));
        let erg = mcp_call(
            &rt,
            TEST_MCP_TOKEN,
            "export_workout",
            json!({ "workout_id": wid, "format": "erg" }),
        )
        .await;
        assert!(
            erg["structuredContent"]["text"]
                .as_str()
                .unwrap_or("")
                .contains("MINUTES WATTS")
        );
    });
}
