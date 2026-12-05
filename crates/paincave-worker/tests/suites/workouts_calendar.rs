use paincave_core::fit::decode_fit_workout;
use paincave_worker::runtime::HttpMethod;
use serde_json::json;

use crate::common::{create_test_session, resp_text, resp_val, run_local};

#[test]
fn validates_guardrails_saves_workouts_exports_zwo_erg_fit_and_calendar_constraints() {
    run_local(|rt| async move {
        let cookie = create_test_session(
            &rt,
            "Workouts Owner",
            "workouts-owner@example.com",
            true,
            true,
        )
        .await;

        let _ = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/athlete/thresholds",
                vec![("Cookie", &cookie)],
                &json!({ "effective_from": "2026-11-01", "ftp_watts": 260 }),
            )
            .await;
        let _ = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/athlete/blocks",
                vec![("Cookie", &cookie)],
                &json!({
                    "name": "Base Block",
                    "phase": "base",
                    "start_date": "2026-11-01",
                    "weekly_hours_target": 7,
                    "constraints": { "tue_max_min": 45 },
                    "active": true,
                }),
            )
            .await;

        // Unsafe workout (>150% FTP for >120s)
        let bad = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/workouts",
                vec![("Cookie", &cookie)],
                &json!({
                    "schema_version": 1,
                    "name": "Unsafe",
                    "steps": [{ "type": "steady", "duration_s": 300, "target_ftp": 1.8 }],
                }),
            )
            .await;
        assert_eq!(bad.status, 400);

        let valid_workout = json!({
            "schema_version": 1,
            "name": "Tuesday Sweet Spot 2x15",
            "description": "Steady aerobic threshold development",
            "category": "sweet_spot",
            "steps": [
                { "type": "ramp", "label": "Warmup", "duration_s": 600, "start_ftp": 0.5, "end_ftp": 0.72 },
                {
                    "type": "repeat",
                    "count": 2,
                    "label": "SS",
                    "steps": [
                        { "type": "steady", "label": "Work", "duration_s": 900, "target_ftp": 0.9, "cadence_rpm": 90 },
                        { "type": "steady", "label": "Rest", "duration_s": 300, "target_ftp": 0.55 },
                    ]
                },
                { "type": "ramp", "label": "Cooldown", "duration_s": 300, "start_ftp": 0.55, "end_ftp": 0.4 },
            ]
        });

        let create_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/workouts",
                vec![("Cookie", &cookie)],
                &valid_workout,
            )
            .await;
        assert_eq!(create_res.status, 201);
        let created = resp_val(&create_res);
        let workout_id = created["workout"]["id"].as_str().unwrap_or("").to_owned();
        assert_eq!(created["workout"]["duration_s"], json!(3300));
        assert!(created["predicted"]["tss"].as_f64().unwrap_or(0.0) > 50.0);

        let mut overwritten = valid_workout.clone();
        overwritten["name"] = json!("Tuesday Sweet Spot Modifie");
        let put_res = rt
            .json_req(
                HttpMethod::Put,
                &format!("https://paincave.test/api/workouts/{workout_id}"),
                vec![("Cookie", &cookie)],
                &overwritten,
            )
            .await;
        assert_eq!(put_res.status, 200);
        let put_val = resp_val(&put_res);
        assert_eq!(put_val["workout"]["id"], json!(workout_id));
        assert_eq!(
            put_val["workout"]["name"],
            json!("Tuesday Sweet Spot Modifie")
        );

        let mut copied = overwritten.clone();
        copied["name"] = json!("Tuesday Sweet Spot Modifie - Copie");
        let copy_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/workouts",
                vec![("Cookie", &cookie)],
                &copied,
            )
            .await;
        assert_eq!(copy_res.status, 201);
        let copy_val = resp_val(&copy_res);
        let copy_id = copy_val["workout"]["id"].as_str().unwrap_or("").to_owned();
        assert!(!copy_id.is_empty());
        assert_ne!(copy_id, workout_id);
        assert_eq!(
            copy_val["workout"]["name"],
            json!("Tuesday Sweet Spot Modifie - Copie")
        );

        let original_res = rt
            .req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/workouts/{workout_id}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(original_res.status, 200);
        assert_eq!(
            resp_val(&original_res)["workout"]["name"],
            json!("Tuesday Sweet Spot Modifie")
        );

        let zwo = rt
            .req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/workouts/{workout_id}/export.zwo"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(zwo.status, 200);
        assert!(resp_text(&zwo).contains("<workout_file>"));

        let erg = rt
            .req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/workouts/{workout_id}/export.erg"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(erg.status, 200);
        assert!(resp_text(&erg).contains("FTP = 260"));

        let fit_res = rt
            .req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/workouts/{workout_id}/export.fit"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(fit_res.status, 200);
        assert!(
            fit_res
                .header("Content-Type")
                .unwrap_or("")
                .contains("application/vnd.ant.fit")
        );
        let fit_decoded = decode_fit_workout(&fit_res.body);
        assert!(fit_decoded.valid_header);
        assert!(fit_decoded.valid_header_crc);
        assert!(fit_decoded.valid_file_crc);
        assert_eq!(fit_decoded.file_type, Some(5));
        assert_eq!(
            fit_decoded.workout_name.as_deref(),
            Some("Tuesday Sweet Spot Modifie")
        );

        let flat_res = rt
            .req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/workouts/{workout_id}/flattened"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(flat_res.status, 200);
        assert_eq!(
            resp_val(&flat_res)["steps"].as_array().map(Vec::len),
            Some(6)
        );

        // Schedule on a Tuesday (2026-11-24) -> tue_max_min=45 warning
        let sched = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/calendar/sessions",
                vec![("Cookie", &cookie)],
                &json!({
                    "scheduled_date": "2026-11-24",
                    "workout_id": workout_id,
                    "coach_rationale": "Testing constraint check",
                }),
            )
            .await;
        assert_eq!(sched.status, 201);
        let sched_val = resp_val(&sched);
        let warnings = sched_val["warnings"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].as_str().unwrap_or("").contains("tue_max_min"));

        let cal = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/calendar?start=2026-11-23&end=2026-11-29",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(cal.status, 200);
        assert_eq!(
            resp_val(&cal)["planned_sessions"][0]["workout_name"],
            json!("Tuesday Sweet Spot Modifie")
        );

        // Archive removes from library
        let del = rt
            .req(
                HttpMethod::Delete,
                &format!("https://paincave.test/api/workouts/{workout_id}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(del.status, 200);

        let lib = rt
            .req(
                HttpMethod::Get,
                "https://paincave.test/api/workouts",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        let list = resp_val(&lib)["workouts"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert!(!list.iter().any(|w| w["id"] == json!(workout_id)));
    });
}
