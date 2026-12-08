use paincave_core::fit::decode_fit_workout;
use paincave_worker::runtime::{
    HttpMethod, Runtime, SqlRow, SqlVal, row_f64, shift_day, today_utc_day,
};
use paincave_worker::services::pmc_store::project_pmc_with_planned_sessions;
use paincave_worker::services::workouts_service::{
    ScheduleExclusion, check_schedule_warnings_excluding, create_workout_record,
};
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

fn must<T, E: std::fmt::Display>(r: Result<T, E>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("unexpected error: {e}"),
    }
}

async fn insert_run_ride(
    rt: &dyn Runtime,
    user_id: &str,
    uuid: &str,
    day: &str,
    distance_m: f64,
    intensity_factor: f64,
) {
    must(
rt.db_run(
        "INSERT INTO rides
          (ride_uuid, user_id, sport, name, source, started_at, ride_day, duration_s, elapsed_s,
           distance_m, intensity_factor, tss, ftp_snapshot, r2_fit_key, fit_bytes)
         VALUES (?, ?, 'running', 'Logged Run', 'external_sync', ?, ?, 3600, 3600, ?, ?, 50, 250, ?, 0)",
        &[
            SqlVal::from(uuid),
            SqlVal::from(user_id),
            SqlVal::from(format!("{day}T07:00:00Z")),
            SqlVal::from(day),
            SqlVal::from(distance_m),
            SqlVal::from(intensity_factor),
            SqlVal::from(format!("users/{user_id}/fit/{uuid}.fit")),
        ],
    )
    .await,
);
}

async fn insert_planned(
    rt: &dyn Runtime,
    user_id: &str,
    id: &str,
    day: &str,
    workout_id: &str,
    status: &str,
    ride_uuid: Option<&str>,
) {
    must(
rt.db_run(
        "INSERT INTO planned_sessions (id, user_id, scheduled_date, workout_id, status, completed_ride_uuid)
         VALUES (?, ?, ?, ?, ?, ?)",
        &[
            SqlVal::from(id),
            SqlVal::from(user_id),
            SqlVal::from(day),
            SqlVal::from(workout_id),
            SqlVal::from(status),
            SqlVal::from(ride_uuid),
        ],
    )
    .await,
);
}

async fn create_run(rt: &dyn Runtime, user_id: &str, spec: serde_json::Value) -> (String, SqlRow) {
    let prepared = must(
        paincave_worker::services::workouts_service::prepare_and_validate_workout(
            rt, user_id, spec,
        )
        .await,
    );
    let (json_row, _, _) = must(create_workout_record(rt, user_id, prepared, "user").await);
    let id = json_row["id"].as_str().unwrap_or("").to_owned();
    let row = match must(
        rt.db_first(
            "SELECT * FROM workouts WHERE id = ? AND user_id = ?",
            &[SqlVal::from(id.as_str()), SqlVal::from(user_id)],
        )
        .await,
    ) {
        Some(r) => r,
        None => panic!("workout {id} missing"),
    };
    (id, row)
}

#[test]
fn schedule_warnings_count_completed_rides_and_honor_exclusions() {
    run_local(|rt| async move {
        let rt = rt.as_ref();
        let user = "sched-warn-user";
        // Wednesday of ISO week 2026-11-16..2026-11-22; trailing 4-week avg is 10 km/week.
        let day = "2026-11-18";

        for (i, d) in ["2026-10-21", "2026-10-28", "2026-11-04", "2026-11-11"]
            .iter()
            .enumerate()
        {
            insert_run_ride(rt, user, &format!("trail-{i}"), d, 10_000.0, 0.7).await;
        }

        let (easy_id, easy_row) = create_run(
            rt,
            user,
            json!({
                "schema_version": 1, "sport": "running", "name": "Easy 5k", "category": "easy",
                "steps": [{ "type": "steady", "distance_m": 5000, "pace_zone": "easy" }]
            }),
        )
        .await;
        let (quality_id, quality_row) = create_run(
            rt,
            user,
            json!({
                "schema_version": 1, "sport": "running", "name": "Threshold Run", "category": "threshold",
                "steps": [
                    { "type": "warmup", "duration_s": 600, "pace_zone": "easy" },
                    { "type": "interval", "duration_s": 1200, "pace_zone": "threshold" },
                    { "type": "cooldown", "duration_s": 600, "pace_zone": "easy" }
                ]
            }),
        )
        .await;

        let warn = |row: &SqlRow, excl: ScheduleExclusion<'static>| {
            let row = row.clone();
            async move { must(check_schedule_warnings_excluding(rt, user, day, &row, excl).await) }
        };
        let has = |ws: &[String], needle: &str| ws.iter().any(|w| w.contains(needle));

        // Baseline: nothing scheduled or completed this week.
        let ws = warn(&easy_row, ScheduleExclusion::None).await;
        assert!(!has(&ws, "Weekly running volume"), "{ws:?}");

        // A completed (unplanned) 20 km run earlier in the week counts toward the volume.
        insert_run_ride(rt, user, "wk-ride-1", "2026-11-16", 20_000.0, 0.7).await;
        let ws = warn(&easy_row, ScheduleExclusion::None).await;
        assert!(has(&ws, "25.0 km vs 10.0 km"), "{ws:?}");

        // A completed planned session is counted once, by its actual ride distance.
        insert_run_ride(rt, user, "wk-ride-2", "2026-11-17", 3_000.0, 0.7).await;
        insert_planned(
            rt,
            user,
            "ps-done",
            "2026-11-17",
            &easy_id,
            "completed",
            Some("wk-ride-2"),
        )
        .await;
        let ws = warn(&easy_row, ScheduleExclusion::None).await;
        assert!(has(&ws, "28.0 km vs 10.0 km"), "{ws:?}");

        // A planned session on the target date is dropped when it is being replaced.
        insert_planned(rt, user, "ps-same-day", day, &easy_id, "planned", None).await;
        let ws = warn(&easy_row, ScheduleExclusion::None).await;
        assert!(has(&ws, "33.0 km vs 10.0 km"), "{ws:?}");
        let ws = warn(&easy_row, ScheduleExclusion::PlannedOnDate(day)).await;
        assert!(has(&ws, "28.0 km vs 10.0 km"), "{ws:?}");
        let ws = warn(&easy_row, ScheduleExclusion::Session("ps-same-day")).await;
        assert!(has(&ws, "28.0 km vs 10.0 km"), "{ws:?}");

        // Back-to-back quality: a completed hard run the day before (no planned session) interferes.
        let ws = warn(&quality_row, ScheduleExclusion::None).await;
        assert!(!has(&ws, "Back-to-back quality"), "{ws:?}");
        insert_run_ride(rt, user, "hard-ride", "2026-11-17", 8_000.0, 0.95).await;
        let ws = warn(&quality_row, ScheduleExclusion::None).await;
        assert!(has(&ws, "Back-to-back quality"), "{ws:?}");

        // A planned quality run the day before interferes unless it is the session being moved.
        insert_planned(
            rt,
            user,
            "ps-quality",
            "2026-11-19",
            &quality_id,
            "planned",
            None,
        )
        .await;
        must(
            rt.db_run(
                "DELETE FROM rides WHERE ride_uuid = 'hard-ride' AND user_id = ?",
                &[SqlVal::from(user)],
            )
            .await,
        );
        let ws = warn(&quality_row, ScheduleExclusion::None).await;
        assert!(has(&ws, "Back-to-back quality"), "{ws:?}");
        let ws = warn(&quality_row, ScheduleExclusion::Session("ps-quality")).await;
        assert!(!has(&ws, "Back-to-back quality"), "{ws:?}");
    });
}

#[test]
fn same_day_planned_pmc_adds_actual_and_starts_at_yesterday() {
    run_local(|rt| async move {
        let rt = rt.as_ref();
        let today = today_utc_day(rt);
        let yesterday = shift_day(&today, -1).unwrap_or_else(|| today.clone());
        let user = "same-day-pmc-user";

        must(
            rt.db_run(
                "INSERT INTO daily_pmc
                   (user_id, day, total_tss, ctl, atl, tsb, ramp_rate_7d)
                 VALUES (?, ?, 0, 30, 10, 20, 0)",
                &[SqlVal::from(user), SqlVal::from(yesterday.as_str())],
            )
            .await,
        );
        must(
            rt.db_run(
                "INSERT INTO daily_pmc
                   (user_id, day, total_tss, ctl, atl, tsb, ramp_rate_7d)
                 VALUES (?, ?, 100, 35, 12, 23, 0)",
                &[SqlVal::from(user), SqlVal::from(today.as_str())],
            )
            .await,
        );

        let (workout_id, _) = create_run(
            rt,
            user,
            json!({
                "schema_version": 1,
                "sport": "running",
                "name": "Same Day Easy 5k",
                "category": "easy",
                "steps": [{ "type": "steady", "distance_m": 5000, "pace_zone": "easy" }]
            }),
        )
        .await;
        insert_planned(
            rt,
            user,
            "ps-same-day-pmc",
            &today,
            &workout_id,
            "planned",
            None,
        )
        .await;

        let planned_row = must(
            rt.db_first(
                "SELECT COALESCE(SUM(w.predicted_tss), 0) AS planned_tss
                 FROM planned_sessions ps
                 INNER JOIN workouts w ON w.id = ps.workout_id
                 WHERE ps.user_id = ? AND ps.status = 'planned' AND ps.scheduled_date = ?",
                &[SqlVal::from(user), SqlVal::from(today.as_str())],
            )
            .await,
        )
        .unwrap_or_default();
        let planned_tss = row_f64(&planned_row, "planned_tss");
        assert!(planned_tss > 0.0);

        let points = must(project_pmc_with_planned_sessions(rt, user, &today).await);
        let today_point = points
            .iter()
            .find(|point| point.day == today)
            .unwrap_or_else(|| panic!("missing projected today point: {points:?}"));

        assert!((today_point.total_tss - (100.0 + planned_tss)).abs() < 0.1);
        let expected_ctl = 30.0 + ((100.0 + planned_tss) - 30.0) / 42.0;
        let expected_atl = 10.0 + ((100.0 + planned_tss) - 10.0) / 7.0;
        assert!((today_point.ctl - expected_ctl).abs() < 0.1);
        assert!((today_point.atl - expected_atl).abs() < 0.1);
        assert!((today_point.tsb - (30.0 - 10.0)).abs() < 0.1);
    });
}
