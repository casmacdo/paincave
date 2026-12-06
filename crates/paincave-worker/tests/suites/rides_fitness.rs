use paincave_worker::multipart::MultipartBuilder;
use paincave_worker::runtime::{HttpMethod, Runtime, SqlVal, today_utc_day};
use paincave_worker::services::fitness_service::get_fitness_overview;
use serde_json::{Value, json};

use crate::common::{TEST_BRIDGE_TOKEN, create_test_session, resp_val, run_local};

fn build_minimal_30s_fit() -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();
    // Def local 0 -> global 20 (record): timestamp(253,4), hr(3,1), cad(4,1), power(7,2)
    data.extend_from_slice(&[
        0x40, 0x00, 0x00, 20, 0, 4, 253, 4, 0x86, 3, 1, 0x02, 4, 1, 0x02, 7, 2, 0x84,
    ]);
    for i in 0..30u32 {
        data.push(0x00);
        data.extend_from_slice(&(1_164_640_000 + i).to_le_bytes());
        data.push(148);
        data.push(90);
        data.extend_from_slice(&240u16.to_le_bytes());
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
fn ingests_fit_and_summary_idempotently_recomputes_pmc_and_deletes_cleanly() {
    run_local(|rt| async move {
        let cookie =
            create_test_session(&rt, "Rides Owner", "rides-owner@example.com", true, true).await;
        let ride_uuid = "550e8400-e29b-41d4-a716-446655440001";
        let today = today_utc_day(rt.as_ref());

        let golden: Value = serde_json::from_str(include_str!(
            "../../../paincave-core/fixtures/golden-ride.json"
        ))
        .unwrap_or_default();

        let w_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/workouts",
                vec![("Cookie", &cookie)],
                &golden["workout_spec"],
            )
            .await;
        assert_eq!(w_res.status, 201);
        let workout_id = resp_val(&w_res)["workout"]["id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let s_res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/calendar/sessions",
                vec![("Cookie", &cookie)],
                &json!({ "scheduled_date": today, "workout_id": workout_id }),
            )
            .await;
        assert_eq!(s_res.status, 201);
        let session_id = resp_val(&s_res)["session"]["id"]
            .as_str()
            .unwrap_or("")
            .to_owned();

        let exp = &golden["expected"];
        let th = &golden["thresholds"];
        let summary = json!({
            "ride_uuid": ride_uuid,
            "name": golden["workout_spec"]["name"],
            "source": "indoor_bridge",
            "workout_id": workout_id,
            "planned_session_id": session_id,
            "started_at": format!("{today}T12:00:00Z"),
            "ride_day": today,
            "duration_s": exp["duration_s"],
            "elapsed_s": exp["elapsed_s"],
            "work_kj": exp["work_kj"],
            "avg_power": exp["avg_power"],
            "np_watts": exp["np_watts"],
            "intensity_factor": exp["intensity_factor"],
            "tss": 84,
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
            "ftp_snapshot": th["ftp_watts"],
            "lthr_snapshot": th["lthr_bpm"],
            "hrmax_snapshot": th["hrmax_bpm"],
            "weight_kg_snapshot": th["weight_kg"],
            "rpe": 7,
            "feel": 4,
            "notes": "Solid threshold blocks",
            "intervals": exp["intervals"],
            "peaks": exp["peaks"],
        });
        let dummy_fit = vec![14u8, 0x10, 0, 0, 1, 2, 3, 4, 0x2e, 0x46, 0x49, 0x54];
        let sum_str = serde_json::to_string(&summary).unwrap_or_default();

        let (ct_bad, body_bad) = MultipartBuilder::new()
            .text("summary", &sum_str)
            .file("fit", "ride.fit", "application/vnd.ant.fit", &dummy_fit)
            .finish();
        let bad_auth = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![("X-Bridge-Token", "wrong-token"), ("Content-Type", &ct_bad)],
                body_bad,
            )
            .await;
        assert_eq!(bad_auth.status, 401);

        let (ct1, body1) = MultipartBuilder::new()
            .text("summary", &sum_str)
            .file("fit", "ride.fit", "application/vnd.ant.fit", &dummy_fit)
            .finish();
        let up1 = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![
                    ("X-Bridge-Token", TEST_BRIDGE_TOKEN),
                    ("Content-Type", &ct1),
                ],
                body1,
            )
            .await;
        assert_eq!(up1.status, 201);
        let up1_val = resp_val(&up1);
        assert_eq!(up1_val["idempotent"], json!(false));
        assert_eq!(up1_val["fit_bytes"], json!(dummy_fit.len()));
        let r2_key = up1_val["r2_fit_key"].as_str().unwrap_or("").to_owned();

        let (ct2, body2) = MultipartBuilder::new()
            .text("summary", &sum_str)
            .file("fit", "ride.fit", "application/vnd.ant.fit", &dummy_fit)
            .finish();
        let up2 = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![
                    ("X-Bridge-Token", TEST_BRIDGE_TOKEN),
                    ("Content-Type", &ct2),
                ],
                body2,
            )
            .await;
        assert_eq!(up2.status, 200);
        assert_eq!(resp_val(&up2)["idempotent"], json!(true));

        let fit_dl = rt
            .req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/rides/{ride_uuid}/fit"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(fit_dl.status, 200);
        assert_eq!(fit_dl.body, dummy_fit);

        let detail = resp_val(
            &rt.req(
                HttpMethod::Get,
                &format!("https://paincave.test/api/rides/{ride_uuid}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert_eq!(detail["ride"]["tss"], json!(84.0));
        assert_eq!(
            detail["intervals"].as_array().map(Vec::len),
            exp["intervals"].as_array().map(Vec::len)
        );
        assert_eq!(
            detail["peaks"].as_array().map(Vec::len),
            exp["peaks"].as_array().map(Vec::len)
        );

        let patched = rt
            .json_req(
                HttpMethod::Patch,
                &format!("https://paincave.test/api/rides/{ride_uuid}"),
                vec![("Cookie", &cookie)],
                &json!({ "rpe": 8, "notes": "Updated RPE", "upload_strava": true }),
            )
            .await;
        assert_eq!(patched.status, 200);
        let p_val = resp_val(&patched);
        assert_eq!(p_val["ride"]["rpe"], json!(8));
        assert_eq!(p_val["ride"]["notes"], json!("Updated RPE"));

        let ov = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/fitness/overview?days=42",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert!((ov["current_pmc"]["ctl"].as_f64().unwrap_or(0.0) - (84.0 / 42.0)).abs() < 0.05);
        assert!((ov["current_pmc"]["atl"].as_f64().unwrap_or(0.0) - (84.0 / 7.0)).abs() < 0.05);
        assert!(ov["mmp_42d"].as_array().map(Vec::len).unwrap_or(0) >= 8);
        assert_eq!(ov["weekly_rollups"][0]["tss"], json!(84.0));

        let del = rt
            .req(
                HttpMethod::Delete,
                &format!("https://paincave.test/api/rides/{ride_uuid}"),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(del.status, 200);
        assert!(!rt.r2_has(&r2_key));

        let ov_after = resp_val(
            &rt.req(
                HttpMethod::Get,
                "https://paincave.test/api/fitness/overview?days=42",
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await,
        );
        assert!((ov_after["current_pmc"]["ctl"].as_f64().unwrap_or(1.0)).abs() < 0.01);
        assert!((ov_after["current_pmc"]["atl"].as_f64().unwrap_or(1.0)).abs() < 0.01);
    });
}

#[test]
fn ingests_ride_even_when_workout_or_session_deleted_and_decodes_timeseries() {
    run_local(|rt| async move {
        let cookie = create_test_session(&rt, "TS Owner", "ts-owner@example.com", true, true).await;
        let ride_uuid = "550e8400-e29b-41d4-a716-446655440003";
        let today = today_utc_day(rt.as_ref());
        let fit_bytes = build_minimal_30s_fit();

        let summary = json!({
            "ride_uuid": ride_uuid,
            "name": "Timeseries Test Ride",
            "source": "manual_fit",
            "workout_id": "missing-workout-id",
            "planned_session_id": "missing-planned-session-id",
            "started_at": format!("{today}T12:00:00Z"),
            "ride_day": today,
            "duration_s": 30,
            "elapsed_s": 30,
            "work_kj": 7.2,
            "distance_m": 250.5,
            "elevation_gain_m": 12.4,
            "elevation_loss_m": 4.2,
            "avg_power": 240,
            "np_watts": 240,
            "intensity_factor": 0.92,
            "tss": 1,
            "variability_index": 1,
            "avg_hr": 148,
            "max_hr": 148,
            "efficiency_factor": 1.62,
            "pw_hr_decoupling": null,
            "hrr_60s": null,
            "time_gt_90_hrmax_s": 0,
            "avg_cadence": 90,
            "compliance_pct": null,
            "power_zones": { "z1": 0, "z2": 0, "z3": 0, "z4": 30, "z5": 0, "z6": 0, "z7": 0 },
            "hr_zones": { "z1": 0, "z2": 30, "z3": 0, "z4": 0, "z5": 0 },
            "quality_flags": { "power_dropouts_s": 0, "hr_dropouts_s": 0, "erg_smoothing_detected": false },
            "ftp_snapshot": 260,
            "rpe": null,
            "feel": null,
            "notes": "",
            "intervals": [],
            "peaks": [],
        });

        let (ct, body) = MultipartBuilder::new()
            .text(
                "summary",
                &serde_json::to_string(&summary).unwrap_or_default(),
            )
            .file(
                "fit",
                "timeseries.fit",
                "application/vnd.ant.fit",
                &fit_bytes,
            )
            .finish();
        let up = rt
            .req(
                HttpMethod::Post,
                "https://paincave.test/api/rides",
                vec![("Cookie", &cookie), ("Content-Type", &ct)],
                body,
            )
            .await;
        assert_eq!(up.status, 201);

        let row = rt
            .db_first(
                "SELECT workout_id, distance_m, elevation_gain_m, elevation_loss_m FROM rides WHERE ride_uuid = ?",
                &[SqlVal::from(ride_uuid)],
            )
            .await
            .ok()
            .flatten();
        assert!(row.as_ref().is_some_and(|r| {
            r["workout_id"].is_null()
                && r["distance_m"] == json!(250.5)
                && r["elevation_gain_m"] == json!(12.4)
                && r["elevation_loss_m"] == json!(4.2)
        }));

        let ts = rt
            .req(
                HttpMethod::Get,
                &format!(
                    "https://paincave.test/api/rides/{ride_uuid}/timeseries?bucket_seconds=10"
                ),
                vec![("Cookie", &cookie)],
                vec![],
            )
            .await;
        assert_eq!(ts.status, 200);
        let ts_val = resp_val(&ts);
        assert_eq!(ts_val["raw_samples"], json!(30));
        assert_eq!(ts_val["bucket_seconds"], json!(10));
        assert_eq!(ts_val["points"].as_array().map(Vec::len), Some(3));
        assert_eq!(ts_val["points"][0]["watts"], json!(240));
        assert_eq!(ts_val["points"][0]["hr_bpm"], json!(148));
    });
}

#[test]
fn stores_polar_resting_hrv_as_daily_biometrics() {
    run_local(|rt| async move {
        let cookie =
            create_test_session(&rt, "Polar Owner", "polar-owner@example.com", true, true).await;
        let today = today_utc_day(rt.as_ref());

        let res = rt
            .json_req(
                HttpMethod::Post,
                "https://paincave.test/api/fitness/biometrics/polar",
                vec![("Cookie", &cookie)],
                &json!({
                    "day": today,
                    "hrv_rmssd_ms": 52.4,
                    "average_hr_bpm": 58,
                    "rr_count": 300,
                    "duration_s": 300
                }),
            )
            .await;
        assert_eq!(res.status, 200);
        assert_eq!(resp_val(&res)["ok"], json!(true));

        let row = rt
            .db_first(
                "SELECT hrv_rmssd_ms, hrv_status, resting_hr_bpm, source, raw_json
                 FROM daily_biometrics
                 WHERE user_id = (SELECT id FROM user ORDER BY createdAt ASC LIMIT 1)
                   AND day = ?",
                &[SqlVal::from(today)],
            )
            .await
            .ok()
            .flatten();
        assert!(row.as_ref().is_some_and(|r| {
            r["hrv_rmssd_ms"] == json!(52.4)
                && r["hrv_status"] == json!("polar_resting")
                && r["resting_hr_bpm"] == json!(58)
                && r["source"] == json!("polar_h10")
        }));
    });
}

#[test]
fn mmp_peak_pairs_watts_with_w_per_kg_across_weight_changes() {
    run_local(|rt| async move {
        let today = today_utc_day(rt.as_ref());
        let day_a =
            paincave_worker::runtime::shift_day(&today, -10).unwrap_or_else(|| today.clone());
        let day_b =
            paincave_worker::runtime::shift_day(&today, -20).unwrap_or_else(|| today.clone());
        let user = "mmp-weight-user";

        let insert_a = rt
            .db_run(
                "INSERT INTO rides
                   (ride_uuid, user_id, sport, name, source, started_at, ride_day,
                    r2_fit_key, fit_bytes, duration_s, elapsed_s, tss, ftp_snapshot,
                    weight_kg_snapshot)
                 VALUES (?, ?, 'cycling', 'Heavy 300W', 'external_sync', ?, ?, 'r2://a', 0,
                         3600, 3600, 80, 250, 80)",
                &[
                    SqlVal::from("mmp-heavy"),
                    SqlVal::from(user),
                    SqlVal::from(format!("{day_a}T12:00:00Z").as_str()),
                    SqlVal::from(day_a.as_str()),
                ],
            )
            .await;
        assert!(insert_a.is_ok());
        let insert_b = rt
            .db_run(
                "INSERT INTO rides
                   (ride_uuid, user_id, sport, name, source, started_at, ride_day,
                    r2_fit_key, fit_bytes, duration_s, elapsed_s, tss, ftp_snapshot,
                    weight_kg_snapshot)
                 VALUES (?, ?, 'cycling', 'Light 280W', 'external_sync', ?, ?, 'r2://b', 0,
                         3600, 3600, 70, 250, 70)",
                &[
                    SqlVal::from("mmp-light"),
                    SqlVal::from(user),
                    SqlVal::from(format!("{day_b}T12:00:00Z").as_str()),
                    SqlVal::from(day_b.as_str()),
                ],
            )
            .await;
        assert!(insert_b.is_ok());

        let peak_a = rt
            .db_run(
                "INSERT INTO ride_peaks (ride_uuid, duration_s, watts, w_per_kg)
                 VALUES ('mmp-heavy', 300, 300, 3.75)",
                &[],
            )
            .await;
        assert!(peak_a.is_ok());
        let peak_b = rt
            .db_run(
                "INSERT INTO ride_peaks (ride_uuid, duration_s, watts, w_per_kg)
                 VALUES ('mmp-light', 300, 280, 4.0)",
                &[],
            )
            .await;
        assert!(peak_b.is_ok());

        let overview = get_fitness_overview(rt.as_ref(), user, 42)
            .await
            .unwrap_or_else(|e| panic!("fitness overview failed: {e}"));
        let peak = overview["mmp_42d"]
            .as_array()
            .and_then(|points| {
                points
                    .iter()
                    .find(|point| point["duration_s"].as_u64() == Some(300))
            })
            .unwrap_or_else(|| panic!("missing 300s MMP: {overview:?}"));
        assert_eq!(peak["watts"], json!(300));
        assert!((peak["w_per_kg"].as_f64().unwrap_or(0.0) - 3.75).abs() < 0.01);
    });
}
