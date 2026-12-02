use paincave_worker::runtime::{HttpMethod, today_utc_day};
use serde_json::{Value, json};

use crate::common::{create_test_session, mcp_call, resp_val, run_local};

#[test]
fn isolates_rides_workouts_notes_device_tokens_and_mcp_between_two_users() {
    run_local(|rt| async move {
        rt.set_env(
            "ALLOWED_USER_EMAILS",
            Some("cyclist-a@example.com, runner-b@example.com"),
        );
        let cookie_a =
            create_test_session(&rt, "Cyclist A", "cyclist-a@example.com", true, true).await;
        let cookie_b =
            create_test_session(&rt, "Runner B", "runner-b@example.com", false, false).await;

        let prof_a = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/athlete/profile",
                vec![("Cookie", &cookie_a)],
                vec![],
            )
            .await,
        );
        let prof_b = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/athlete/profile",
                vec![("Cookie", &cookie_b)],
                vec![],
            )
            .await,
        );
        assert_eq!(prof_a["profile"]["features"]["indoor_trainer"], json!(true));
        assert_eq!(
            prof_b["profile"]["features"]["indoor_trainer"],
            json!(false)
        );

        let golden_raw: Value = serde_json::from_str(include_str!(
            "../../../paincave-core/fixtures/golden-ride.json"
        ))
        .unwrap_or_default();

        let w_a_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/workouts",
                vec![("Cookie", &cookie_a)],
                &golden_raw["workout_spec"],
            )
            .await;
        assert_eq!(w_a_res.status, 201);
        let workout_a_id = resp_val(&w_a_res)["workout"]["id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let note_a_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/athlete/notes",
                vec![("Cookie", &cookie_a)],
                &json!({ "category": "injury", "content": "User A private knee note" }),
            )
            .await;
        assert_eq!(note_a_res.status, 201);

        let ride_a_uuid = "550e8400-e29b-41d4-a716-446655441111";
        let today = today_utc_day(rt.as_ref());
        let ride_a_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![("Cookie", &cookie_a)],
                &json!({
                    "ride_uuid": ride_a_uuid,
                    "name": "User A Secret Threshold Ride",
                    "source": "manual_fit",
                    "workout_id": workout_a_id,
                    "started_at": format!("{today}T10:00:00Z"),
                    "ride_day": today,
                    "duration_s": 3600,
                    "elapsed_s": 3600,
                    "work_kj": 700,
                    "avg_power": 210,
                    "np_watts": 225,
                    "intensity_factor": 0.9,
                    "tss": 81,
                    "variability_index": 1.07,
                    "avg_hr": 158,
                    "max_hr": 179,
                    "efficiency_factor": 1.42,
                    "pw_hr_decoupling": 2.4,
                    "hrr_60s": 32,
                    "time_gt_90_hrmax_s": 120,
                    "avg_cadence": 90,
                    "compliance_pct": 98,
                    "power_zones": { "z1": 600, "z2": 1200, "z3": 600, "z4": 1200, "z5": 0, "z6": 0, "z7": 0 },
                    "hr_zones": { "z1": 600, "z2": 1200, "z3": 600, "z4": 1200, "z5": 0 },
                    "quality_flags": {
                        "power_dropouts_s": 0,
                        "hr_dropouts_s": 0,
                        "erg_smoothing_detected": false,
                    },
                    "ftp_snapshot": 250,
                    "notes": "Private A ride",
                    "intervals": [],
                    "peaks": [],
                }),
            )
            .await;
        assert_eq!(ride_a_res.status, 201);

        // User B sees none of User A's REST resources
        let rides_b = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/rides",
                vec![("Cookie", &cookie_b)],
                vec![],
            )
            .await,
        );
        assert_eq!(rides_b["rides"].as_array().map(Vec::len), Some(0));

        let ride_detail_b = rt
            .req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/rides/{ride_a_uuid}"),
                vec![("Cookie", &cookie_b)],
                vec![],
            )
            .await;
        assert_eq!(ride_detail_b.status, 404);

        let workout_detail_b = rt
            .req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/workouts/{workout_a_id}"),
                vec![("Cookie", &cookie_b)],
                vec![],
            )
            .await;
        assert_eq!(workout_detail_b.status, 404);

        let notes_b = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/athlete/notes",
                vec![("Cookie", &cookie_b)],
                vec![],
            )
            .await,
        );
        assert_eq!(notes_b["notes"].as_array().map(Vec::len), Some(0));

        // Per-user MCP tokens isolate MCP calls
        let tok_a_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/tokens",
                vec![("Cookie", &cookie_a)],
                &json!({ "label": "User A MCP", "scope": "mcp" }),
            )
            .await;
        assert_eq!(tok_a_res.status, 201);
        let tok_a = resp_val(&tok_a_res)["token"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let tok_b_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/auth/tokens",
                vec![("Cookie", &cookie_b)],
                &json!({ "label": "User B MCP", "scope": "mcp" }),
            )
            .await;
        assert_eq!(tok_b_res.status, 201);
        let tok_b = resp_val(&tok_b_res)["token"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let mcp_a = mcp_call(&rt, &tok_a, "list_recent_rides", json!({ "days": 7 })).await;
        assert_eq!(
            mcp_a["structuredContent"]["rides"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(
            mcp_a["structuredContent"]["rides"][0]["ride_uuid"],
            json!(ride_a_uuid)
        );

        let mcp_b = mcp_call(&rt, &tok_b, "list_recent_rides", json!({ "days": 7 })).await;
        assert_eq!(
            mcp_b["structuredContent"]["rides"].as_array().map(Vec::len),
            Some(0)
        );

        let mcp_b_detail = mcp_call(
            &rt,
            &tok_b,
            "get_ride_detail",
            json!({ "ride_uuid": ride_a_uuid }),
        )
        .await;
        assert_eq!(mcp_b_detail["isError"], json!(true));
    });
}
