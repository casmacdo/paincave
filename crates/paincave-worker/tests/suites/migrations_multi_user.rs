use paincave_worker::runtime::Runtime;
use serde_json::json;

use crate::common::run_local;

#[test]
fn supports_isolated_multi_user_profiles_biometrics_laps_and_external_dedup() {
    run_local(|rt| async move {
        let def = rt
            .db_first(
                "SELECT user_id, features_json FROM athlete_profile WHERE user_id = 'default_owner'",
                &[],
            )
            .await
            .ok()
            .flatten();
        assert!(def.is_some());
        if let Some(d) = def {
            assert_eq!(d["user_id"], json!("default_owner"));
            assert!(
                d["features_json"]
                    .as_str()
                    .unwrap_or("")
                    .contains("indoor_trainer")
            );
        }

        let batch = vec![
            (
                "INSERT INTO athlete_profile (user_id, display_name, primary_sports_json, features_json)
                 VALUES ('u_a', 'Cyclist A', '[\"cycling\",\"strength\"]', '{\"indoor_trainer\":true}')"
                    .to_owned(),
                vec![],
            ),
            (
                "INSERT INTO athlete_profile (user_id, display_name, primary_sports_json, features_json)
                 VALUES ('u_b', 'Runner B', '[\"running\",\"strength\"]', '{\"indoor_trainer\":false}')"
                    .to_owned(),
                vec![],
            ),
            (
                "INSERT INTO athlete_thresholds (id, user_id, effective_from, ftp_watts, threshold_pace_s_per_km, lthr_bpm)
                 VALUES ('th_b', 'u_b', '2026-11-01', NULL, 275.0, 174)"
                    .to_owned(),
                vec![],
            ),
            (
                "INSERT INTO daily_pmc (user_id, day, total_tss, ctl, atl, tsb, ramp_rate_7d)
                 VALUES ('u_a', '2026-11-20', 80, 60, 70, -10, 3.2)"
                    .to_owned(),
                vec![],
            ),
            (
                "INSERT INTO daily_pmc (user_id, day, total_tss, ctl, atl, tsb, ramp_rate_7d)
                 VALUES ('u_b', '2026-11-20', 55, 42, 48, -6, 2.1)"
                    .to_owned(),
                vec![],
            ),
            (
                "INSERT INTO daily_biometrics (user_id, day, hrv_rmssd_ms, hrv_status, resting_hr_bpm, sleep_duration_s, sleep_score, body_battery_high)
                 VALUES ('u_b', '2026-11-20', 62.5, 'balanced', 49, 28200, 86, 92)"
                    .to_owned(),
                vec![],
            ),
            (
                "INSERT INTO rides (
                   ride_uuid, user_id, sport, sub_sport, external_provider, external_id,
                   name, source, started_at, ride_day, r2_fit_key, fit_bytes,
                   duration_s, elapsed_s, distance_m, elevation_gain_m, avg_pace_s_per_km, gap_s_per_km,
                   pa_hr_decoupling, tss, ftp_snapshot, threshold_pace_snapshot
                 ) VALUES (
                   'run-uuid-1', 'u_b', 'running', 'road', 'garmin_personal', 'g-1001',
                   'Morning 10K Tempo', 'external_sync', '2026-11-20T12:00:00Z', '2026-11-20',
                   'users/u_b/activities/run-uuid-1.fit', 1024,
                   2700, 2720, 10000, 85, 270, 266, 2.1, 68, 0, 275.0
                 )"
                    .to_owned(),
                vec![],
            ),
            (
                "INSERT INTO activity_laps (user_id, ride_uuid, lap_index, duration_s, distance_m, avg_pace_s_per_km, avg_hr)
                 VALUES ('u_b', 'run-uuid-1', 0, 272, 1000, 272, 158)"
                    .to_owned(),
                vec![],
            ),
            (
                "INSERT INTO provider_connections (user_id, provider, credentials_encrypted)
                 VALUES ('u_b', 'garmin_personal', 'enc:v1:abc')"
                    .to_owned(),
                vec![],
            ),
            (
                "INSERT INTO user_device_tokens (token_hash, user_id, label, scope)
                 VALUES ('hash-imp-1', 'u_a', 'Archive Importer', 'importer')"
                    .to_owned(),
                vec![],
            ),
        ];
        assert!(rt.db_batch(batch).await.is_ok());

        let dup_res = rt
            .db_run(
                "INSERT INTO rides (
                   ride_uuid, user_id, sport, external_provider, external_id,
                   name, source, started_at, ride_day, r2_fit_key, duration_s, elapsed_s, ftp_snapshot
                 ) VALUES (
                   'run-uuid-dup', 'u_b', 'running', 'garmin_personal', 'g-1001',
                   'Duplicate Run', 'external_sync', '2026-11-20T12:00:00Z', '2026-11-20',
                   'users/u_b/activities/dup.fit', 2700, 2700, 0
                 )",
                &[],
            )
            .await;
        assert!(dup_res.is_err());

        let th = rt
            .db_first(
                "SELECT ftp_watts, threshold_pace_s_per_km FROM athlete_thresholds WHERE id = 'th_b'",
                &[],
            )
            .await
            .ok()
            .flatten();
        assert!(th.is_some());
        if let Some(t) = th {
            assert!(t["ftp_watts"].is_null());
            assert_eq!(t["threshold_pace_s_per_km"], json!(275.0));
        }

        let bio = rt
            .db_first(
                "SELECT hrv_rmssd_ms, sleep_score FROM daily_biometrics WHERE user_id = 'u_b' AND day = '2026-11-20'",
                &[],
            )
            .await
            .ok()
            .flatten();
        assert_eq!(
            bio.map(|r| (r["hrv_rmssd_ms"].clone(), r["sleep_score"].clone())),
            Some((json!(62.5), json!(86)))
        );
    });
}

#[test]
fn migration_0008_adds_tss_source_default() {
    run_local(|rt| async move {
        rt.db_run(
            "INSERT INTO rides (
               ride_uuid, user_id, sport, name, source, started_at, ride_day,
               r2_fit_key, duration_s, elapsed_s, ftp_snapshot
             ) VALUES (
               'migration-0008-ride', 'default_owner', 'cycling', 'Migration Test',
               'manual_fit', '2026-12-01T12:00:00Z', '2026-12-01',
               '', 3600, 3600, 250
             )",
            &[],
        )
        .await
        .unwrap_or_else(|e| panic!("insert migration ride: {e}"));

        let row = rt
            .db_first(
                "SELECT tss_source FROM rides WHERE ride_uuid = 'migration-0008-ride'",
                &[],
            )
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        assert_eq!(row["tss_source"].as_str(), Some("duration_fallback"));
    });
}
