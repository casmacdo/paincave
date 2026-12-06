use chrono::{TimeZone, Utc};
use paincave_worker::runtime::{Runtime, SqlVal, shift_day, today_utc_day};
use serde_json::json;

use crate::common::{mcp_call, mint_device_token, run_local};

#[test]
fn health_brief_with_hrv_deltas_running_acwr_laps_memory_notes_and_isolation() {
    run_local(|rt| async move {
        let runner_id = "user-runner-brief-1";
        let cyclist_id = "user-cyclist-brief-2";
        let runner_tok = "mcp_runner_brief_token_1234567890abcdef";
        let cyclist_tok = "mcp_cyclist_brief_token_1234567890abcdef";

        mint_device_token(&rt, runner_id, "mcp", runner_tok).await;
        mint_device_token(&rt, cyclist_id, "mcp", cyclist_tok).await;

        let today = today_utc_day(rt.as_ref());
        let tomorrow = shift_day(&today, 1).unwrap_or_else(|| today.clone());
        let day_after = shift_day(&today, 2).unwrap_or_else(|| today.clone());

        let _ = mcp_call(
            &rt,
            runner_tok,
            "log_threshold_update",
            json!({
                "effective_from": shift_day(&today, -30).unwrap_or_else(|| today.clone()),
                "threshold_pace_s_per_km": 270,
                "lthr_bpm": 174,
                "hrmax_bpm": 192,
                "weight_kg": 58,
            }),
        )
        .await;

        for i in (0..20i64).rev() {
            let day = shift_day(&today, -i).unwrap_or_else(|| today.clone());
            let recent = i < 7;
            let _ = rt
                .db_run(
                    "INSERT OR REPLACE INTO daily_biometrics
                      (user_id, day, hrv_rmssd_ms, hrv_status, resting_hr_bpm, sleep_duration_s, sleep_score, body_battery_high, source)
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'garmin_personal')",
                    &[
                        SqlVal::from(runner_id),
                        SqlVal::from(day),
                        SqlVal::from(if recent { 58.0 } else { 68.0 }),
                        SqlVal::from(if recent { "LOW" } else { "BALANCED" }),
                        SqlVal::from(if recent { 52 } else { 48 }),
                        SqlVal::from(if recent { 25200 } else { 28800 }),
                        SqlVal::from(if recent { 74 } else { 86 }),
                        SqlVal::from(if recent { 76 } else { 92 }),
                    ],
                )
                .await;
        }

        let latest_run_uuid = "550e8400-e29b-41d4-a716-446655449101";
        let runs = [
            ("550e8400-e29b-41d4-a716-446655449104", -24, 20000.0),
            ("550e8400-e29b-41d4-a716-446655449103", -17, 20000.0),
            ("550e8400-e29b-41d4-a716-446655449102", -10, 20000.0),
            (latest_run_uuid, -1, 30000.0),
        ];
        for (uuid, delta, dist) in runs {
            let d = shift_day(&today, delta).unwrap_or_else(|| today.clone());
            let _ = rt
                .db_run(
                    "INSERT INTO rides
                      (ride_uuid, user_id, sport, name, source, started_at, ride_day, duration_s, elapsed_s,
                       distance_m, avg_pace_s_per_km, gap_s_per_km, tss, avg_hr, ftp_snapshot, r2_fit_key, fit_bytes)
                     VALUES (?, ?, 'running', 'Threshold Progression Run', 'external_sync', ?, ?, 5400, 5400, ?, 285, 280, 95, 162, 250, ?, 0)",
                    &[
                        SqlVal::from(uuid),
                        SqlVal::from(runner_id),
                        SqlVal::from(format!("{d}T07:00:00Z")),
                        SqlVal::from(d),
                        SqlVal::from(dist),
                        SqlVal::from(format!("users/{runner_id}/fit/{uuid}.fit")),
                    ],
                )
                .await;
        }
        let _ = rt
            .db_run(
                "INSERT INTO activity_laps
                  (ride_uuid, user_id, lap_index, duration_s, distance_m, avg_pace_s_per_km, avg_hr)
                 VALUES (?, ?, 0, 285, 1000, 285, 158),
                        (?, ?, 1, 280, 1000, 280, 165)",
                &[
                    SqlVal::from(latest_run_uuid),
                    SqlVal::from(runner_id),
                    SqlVal::from(latest_run_uuid),
                    SqlVal::from(runner_id),
                ],
            )
            .await;

        let saved_note = mcp_call(
            &rt,
            runner_tok,
            "save_memory_note",
            json!({
                "category": "injury",
                "sport": "running",
                "content": "Mild left Achilles stiffness on cold mornings",
            }),
        )
        .await;
        let note_id = saved_note["structuredContent"]["note"]["id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let updated_note = mcp_call(
            &rt,
            runner_tok,
            "update_memory_note",
            json!({
                "note_id": note_id,
                "content": "Mild left Achilles stiffness resolving; keep morning warmups easy",
            }),
        )
        .await;
        assert!(
            updated_note["structuredContent"]["note"]["content"]
                .as_str()
                .unwrap_or("")
                .contains("resolving")
        );

        let created_run = mcp_call(
            &rt,
            runner_tok,
            "create_workout",
            json!({
                "spec": {
                    "schema_version": 1,
                    "sport": "running",
                    "name": "4x1k Threshold Intervals",
                    "category": "threshold",
                    "steps": [
                        { "type": "warmup", "duration_s": 600, "pace_zone": "easy" },
                        {
                            "type": "repeat",
                            "count": 4,
                            "steps": [
                                { "type": "interval", "distance_m": 1000, "pace_zone": "threshold" },
                                { "type": "recovery", "duration_s": 90, "pace_zone": "recovery" },
                            ]
                        },
                        { "type": "cooldown", "duration_s": 600, "pace_zone": "easy" },
                    ],
                }
            }),
        )
        .await;
        assert_eq!(created_run["structuredContent"]["sport"], json!("running"));
        let run_wid = created_run["structuredContent"]["workout_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let created_strength = mcp_call(
            &rt,
            runner_tok,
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
                        "exercises": [
                            { "name": "Romanian Deadlift", "movement_pattern": "hinge", "sets": 4, "reps": "6", "target_rpe_or_rir": "2 RIR", "rest_s": 150 },
                            { "name": "Split Squat", "movement_pattern": "lunge", "sets": 3, "reps": "8/side", "target_rpe_or_rir": "RPE 8", "rest_s": 120 },
                        ]
                    }]
                }
            }),
        )
        .await;
        assert_eq!(
            created_strength["structuredContent"]["sport"],
            json!("strength")
        );
        let str_wid = created_strength["structuredContent"]["workout_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let _ = mcp_call(
            &rt,
            runner_tok,
            "schedule_workout",
            json!({ "scheduled_date": tomorrow, "workout_id": run_wid }),
        )
        .await;
        let sched_str = mcp_call(
            &rt,
            runner_tok,
            "schedule_workout",
            json!({ "scheduled_date": day_after, "workout_id": str_wid }),
        )
        .await;
        let warnings = sched_str["structuredContent"]["warnings"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert!(warnings.iter().any(|w| {
            w.as_str()
                .unwrap_or("")
                .contains("Heavy lower-body strength")
        }));

        let brief = mcp_call(
            &rt,
            runner_tok,
            "get_health_and_training_brief",
            json!({ "days": 14 }),
        )
        .await;
        let b = &brief["structuredContent"];
        assert_eq!(b["readiness"]["hrv_7d_avg"], json!(58.0));
        assert!(b["readiness"]["hrv_delta_pct"].as_f64().unwrap_or(0.0) < 0.0);
        assert_eq!(b["readiness"]["body_battery_7d_avg"], json!(76.0));
        assert_eq!(b["training_load"]["running_7d_km"], json!(30.0));
        assert_eq!(b["training_load"]["running_28d_weekly_avg_km"], json!(22.5));
        assert_eq!(b["training_load"]["running_acwr"], json!(1.33));
        assert_eq!(b["active_memory_notes"].as_array().map(Vec::len), Some(1));
        assert!(
            b["recent_activities"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .any(|a| a["ride_uuid"] == json!(latest_run_uuid))
        );
        assert!(b["upcoming_calendar"].as_array().map(Vec::len).unwrap_or(0) >= 2);

        let bio_hist = mcp_call(
            &rt,
            runner_tok,
            "get_biometrics_history",
            json!({ "days": 30 }),
        )
        .await;
        assert_eq!(
            bio_hist["structuredContent"]["biometrics"]
                .as_array()
                .map(Vec::len),
            Some(20)
        );
        assert_eq!(
            bio_hist["structuredContent"]["summary"]["hrv_7d_avg"],
            json!(58.0)
        );

        let acts = mcp_call(
            &rt,
            runner_tok,
            "list_activities",
            json!({ "sport": "running", "days": 30 }),
        )
        .await;
        assert_eq!(
            acts["structuredContent"]["activities"]
                .as_array()
                .map(Vec::len),
            Some(4)
        );

        let act_detail = mcp_call(
            &rt,
            runner_tok,
            "get_activity_detail",
            json!({ "activity_uuid": latest_run_uuid }),
        )
        .await;
        assert_eq!(
            act_detail["structuredContent"]["laps"]
                .as_array()
                .map(Vec::len),
            Some(2)
        );
        assert_eq!(
            act_detail["structuredContent"]["laps"][1]["avg_pace_s_per_km"],
            json!(280.0)
        );

        let _ = mcp_call(
            &rt,
            runner_tok,
            "archive_memory_note",
            json!({ "note_id": note_id }),
        )
        .await;
        let brief_after =
            mcp_call(&rt, runner_tok, "get_health_and_training_brief", json!({})).await;
        assert_eq!(
            brief_after["structuredContent"]["active_memory_notes"]
                .as_array()
                .map(Vec::len),
            Some(0)
        );

        let cyclist_brief =
            mcp_call(&rt, cyclist_tok, "get_health_and_training_brief", json!({})).await;
        let cb = &cyclist_brief["structuredContent"];
        assert_eq!(cb["readiness"]["biometrics_days_available"], json!(0));
        assert_eq!(cb["training_load"]["running_7d_km"], json!(0.0));
        assert_eq!(cb["recent_activities"].as_array().map(Vec::len), Some(0));
        assert_eq!(cb["upcoming_calendar"].as_array().map(Vec::len), Some(0));
        assert_eq!(cb["active_memory_notes"].as_array().map(Vec::len), Some(0));
    });
}

#[test]
fn health_brief_uses_athlete_local_today_for_same_day_calendar() {
    run_local(|rt| async move {
        let user_id = "local-tz-brief-user";
        let token = "local-tz-brief-token";
        mint_device_token(&rt, user_id, "mcp", token).await;
        let now = match Utc.with_ymd_and_hms(2026, 12, 6, 1, 0, 0).single() {
            Some(now) => now,
            None => panic!("invalid test timestamp"),
        };
        rt.set_now(now);
        let profile = mcp_call(&rt, token, "get_athlete_context", json!({})).await;
        assert_eq!(profile["isError"], json!(false));
        if let Err(err) = rt
            .db_run(
                "UPDATE athlete_profile SET timezone = ? WHERE user_id = ?",
                &[SqlVal::from("America/Toronto"), SqlVal::from(user_id)],
            )
            .await
        {
            panic!("failed to set test timezone: {err}");
        }

        let workout = mcp_call(
            &rt,
            token,
            "create_workout",
            json!({
                "spec": {
                    "schema_version": 1,
                    "sport": "cycling",
                    "name": "Rolling Over-Unders",
                    "category": "sweet_spot",
                    "steps": [{ "type": "steady", "duration_s": 600, "target_ftp": 0.68 }]
                }
            }),
        )
        .await;
        assert_eq!(workout["isError"], json!(false));
        let workout_id = workout["structuredContent"]["workout_id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let scheduled = mcp_call(
            &rt,
            token,
            "schedule_workout",
            json!({
                "scheduled_date": "2026-12-05",
                "workout_id": workout_id
            }),
        )
        .await;
        assert_eq!(scheduled["isError"], json!(false));

        let brief = mcp_call(
            &rt,
            token,
            "get_health_and_training_brief",
            json!({ "days": 14 }),
        )
        .await;
        assert_eq!(brief["isError"], json!(false));
        assert!(
            brief["structuredContent"]["upcoming_calendar"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .any(|session| session["scheduled_date"] == json!("2026-12-05"))
        );
    });
}
