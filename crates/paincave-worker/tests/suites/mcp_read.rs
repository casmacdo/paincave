use paincave_worker::multipart::MultipartBuilder;
use paincave_worker::runtime::{HttpMethod, today_utc_day};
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
        assert_eq!(tools.len(), 24);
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
