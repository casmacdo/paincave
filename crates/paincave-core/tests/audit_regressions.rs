use chrono::Utc;
use paincave_core::fit::workout_encoder::{
    EncodeFitWorkoutOptions, decode_fit_workout, encode_workout_to_fit,
};
use paincave_core::fit::zip::unwrap_fit_zip_bytes_checked;
use paincave_core::import::{
    ArchiveSport, map_archive_sport_name, parse_garmin_wellness_export_json,
    parse_strava_activities_csv,
};
use paincave_core::physiology::cp::estimate_critical_power;
use paincave_core::physiology::mmp::compute_mmp_curve;
use paincave_core::physiology::{
    DailyPmcOptions, DailyTssInput, RunningMetricsOptions, RunningThresholds, compute_daily_pmc,
    compute_interval_executions, compute_ride_metrics, compute_running_metrics,
};
use paincave_core::protocol::{
    FlattenedStep, HrZoneSeconds, MmpPoint, OPEN_ENDED_STEP_DURATION_S, PowerZoneSeconds,
    QualityFlags, RideUploadSummary, RoutePoint, TelemetrySample, WorkoutStepMode,
};
use paincave_core::routes::parse_gpx_route;
use paincave_core::workout::guardrails::{
    RunGuardrailContext, StrengthGuardrailContext, validate_run_workout_guardrails,
    validate_strength_workout_guardrails, validate_workout_guardrails,
};
use paincave_core::workout::import::{ErgMrcImportOptions, import_erg_or_mrc_text};
use paincave_core::workout::strength_schema::{StrengthWorkoutSpec, is_heavy_lower_body_strength};
use paincave_core::workout::{
    AnyWorkoutSpec, AtomicStep, RunAtomicStep, RunAtomicStepType, RunWorkoutCategory,
    RunWorkoutSpec, RunWorkoutStep, SteadyStep, WorkoutCategory, WorkoutSpec, WorkoutStep,
};
use serde_json::json;

fn sample_base(t_s: u32) -> TelemetrySample {
    TelemetrySample {
        t_s,
        watts: None,
        hr_bpm: None,
        cadence_rpm: None,
        speed_kph: None,
        target_watts: None,
        step_index: None,
        erg_bias_pct: None,
        synthetic_route: false,
        lat_deg: None,
        lon_deg: None,
        elevation_m: None,
        distance_m: None,
        grade_pct: None,
        bearing_deg: None,
    }
}

#[test]
fn running_auto_splits_and_distance_dips_and_null_island_are_safe() {
    // Huge distance_m must not infinite-loop or OOM.
    let mut s0 = sample_base(0);
    s0.distance_m = Some(0.0);
    let mut s1 = sample_base(10);
    s1.distance_m = Some(1e20);
    let res = compute_running_metrics(
        &[s0, s1],
        &RunningThresholds::default(),
        &RunningMetricsOptions::default(),
    );
    assert!(res.distance_m <= 1_000_000.0);

    // Minor distance_m dip must not fall through to GPS/speed and double-count.
    let mut a = sample_base(0);
    a.distance_m = Some(100.0);
    a.speed_kph = Some(18.0);
    let mut b = sample_base(1);
    b.distance_m = Some(99.5);
    b.speed_kph = Some(18.0);
    let mut c = sample_base(2);
    c.distance_m = Some(103.0);
    c.speed_kph = Some(18.0);
    let dip_res = compute_running_metrics(
        &[a, b, c],
        &RunningThresholds::default(),
        &RunningMetricsOptions::default(),
    );
    assert!((dip_res.distance_m - 103.0).abs() < 0.2);

    // Null Island (0, 0) dropout must not add ~17,000 km.
    let mut g0 = sample_base(0);
    g0.lat_deg = Some(45.5017);
    g0.lon_deg = Some(-73.5673);
    let mut g1 = sample_base(1);
    g1.lat_deg = Some(0.0);
    g1.lon_deg = Some(0.0);
    let mut g2 = sample_base(2);
    g2.lat_deg = Some(45.5018);
    g2.lon_deg = Some(-73.5673);
    let gps_res = compute_running_metrics(
        &[g0, g1, g2],
        &RunningThresholds::default(),
        &RunningMetricsOptions::default(),
    );
    assert!(gps_res.distance_m < 100.0);
}

#[test]
fn pmc_incremental_ramp_rate_matches_full_recompute_under_7_days() {
    let inputs = vec![
        DailyTssInput {
            day: "2026-11-01".to_owned(),
            total_tss: 100.0,
        },
        DailyTssInput {
            day: "2026-11-02".to_owned(),
            total_tss: 100.0,
        },
        DailyTssInput {
            day: "2026-11-03".to_owned(),
            total_tss: 100.0,
        },
        DailyTssInput {
            day: "2026-11-04".to_owned(),
            total_tss: 100.0,
        },
    ];
    let full = compute_daily_pmc(&inputs, None).unwrap_or_default();
    assert_eq!(full.len(), 4);

    let inc = compute_daily_pmc(
        &inputs[3..],
        Some(DailyPmcOptions {
            start_day: Some("2026-11-04".to_owned()),
            end_day: Some("2026-11-04".to_owned()),
            initial_ctl: Some(full[2].ctl),
            initial_atl: Some(full[2].atl),
            prior_ctl_window: Some(vec![full[0].ctl, full[1].ctl, full[2].ctl]),
        }),
    )
    .unwrap_or_default();
    assert_eq!(inc.len(), 1);
    assert!((inc[0].ramp_rate_7d - full[3].ramp_rate_7d).abs() < 0.05);
}

#[test]
fn metrics_zero_thresholds_coasting_smoothing_and_hr_pause_gap() {
    // 60s of 0W coasting during a 200W ERG block must NOT trigger erg_smoothing_detected.
    let coasting: Vec<TelemetrySample> = (0..65)
        .map(|t| {
            let mut s = sample_base(t);
            s.watts = Some(0);
            s.target_watts = Some(200);
            s.hr_bpm = Some(130);
            s
        })
        .collect();
    let res = compute_ride_metrics(&coasting, 250, Some(0), Some(0), Some(70.0), None);
    assert!(!res.quality_flags.erg_smoothing_detected);
    assert_eq!(res.time_gt_90_hrmax_s, 0);

    // HR-only ride with a 1-hour pause gap must NOT double TSS.
    let mut hr_samples = Vec::new();
    for t in 0..300 {
        let mut s = sample_base(t);
        s.hr_bpm = Some(150);
        hr_samples.push(s);
    }
    for t in 3900..4200 {
        let mut s = sample_base(t);
        s.hr_bpm = Some(150);
        hr_samples.push(s);
    }
    let hr_res = compute_ride_metrics(&hr_samples, 250, Some(170), Some(190), Some(70.0), None);
    assert_eq!(hr_res.duration_s, 600);
    assert!(
        hr_res.tss < 25.0,
        "TSS should reflect 10min active, got {}",
        hr_res.tss
    );
}

#[test]
fn cp_and_mmp_edge_cases() {
    let curve = compute_mmp_curve(&[200.0; 10], Some(70.0));
    assert!(!curve.is_empty());
    assert!(curve.iter().all(|p| p.watts == 200));

    // Collinear points must clamp r_squared <= 1.0.
    let cp_val = 250.0_f64;
    let wp = 15_000.0_f64;
    let peaks: Vec<MmpPoint> = [120u32, 300, 600, 1200]
        .into_iter()
        .map(|d| MmpPoint {
            duration_s: d,
            watts: (cp_val + wp / f64::from(d)).round() as u16,
            w_per_kg: None,
        })
        .collect();
    let est = estimate_critical_power(&peaks);
    assert!(est.is_some());
    if let Some(e) = est {
        assert!((0.0..=1.0).contains(&e.r_squared));
    }
}

#[test]
fn skipped_open_ended_route_step_passes_ride_upload_summary_validation() {
    let steps = vec![
        FlattenedStep {
            step_index: 0,
            label: "Warmup".to_owned(),
            start_offset_s: 0,
            duration_s: 60,
            mode: WorkoutStepMode::Erg,
            watts_start: Some(150),
            watts_end: Some(150),
            grade_pct: None,
            resistance_pct: None,
            cadence_rpm: None,
            text_cue: None,
            is_work_interval: false,
        },
        FlattenedStep {
            step_index: 1,
            label: "Route: Mont-Royal".to_owned(),
            start_offset_s: 60,
            duration_s: OPEN_ENDED_STEP_DURATION_S,
            mode: WorkoutStepMode::Slope,
            watts_start: None,
            watts_end: None,
            grade_pct: Some(2.0),
            resistance_pct: None,
            cadence_rpm: None,
            text_cue: None,
            is_work_interval: false,
        },
    ];
    let samples: Vec<TelemetrySample> = (0..60)
        .map(|t| {
            let mut s = sample_base(t);
            s.watts = Some(150);
            s.step_index = Some(0);
            s
        })
        .collect();
    let intervals = compute_interval_executions(&samples, &steps);
    assert_eq!(intervals.len(), 1);

    let summary = RideUploadSummary {
        ride_uuid: "550e8400-e29b-41d4-a716-446655440000".to_owned(),
        name: "Test Ride".to_owned(),
        source: "indoor_bridge".to_owned(),
        workout_id: None,
        planned_session_id: None,
        started_at: Utc::now().to_rfc3339(),
        ride_day: Utc::now().format("%Y-%m-%d").to_string(),
        duration_s: 60,
        elapsed_s: 60,
        work_kj: 9.0,
        distance_m: None,
        elevation_gain_m: None,
        elevation_loss_m: None,
        avg_power: Some(150),
        np_watts: Some(150),
        intensity_factor: Some(0.6),
        tss: 0.6,
        variability_index: Some(1.0),
        avg_hr: None,
        max_hr: None,
        efficiency_factor: None,
        pw_hr_decoupling: None,
        hrr_60s: None,
        time_gt_90_hrmax_s: 0,
        avg_cadence: None,
        compliance_pct: Some(100.0),
        power_zones: PowerZoneSeconds::default(),
        hr_zones: HrZoneSeconds::default(),
        quality_flags: QualityFlags::default(),
        ftp_snapshot: 250,
        lthr_snapshot: Some(170),
        hrmax_snapshot: Some(190),
        weight_kg_snapshot: Some(70.0),
        rpe: None,
        feel: None,
        notes: String::new(),
        upload_strava: None,
        intervals,
        peaks: Vec::new(),
    };
    assert!(summary.validate().is_ok());

    // Empty JSON objects must deserialize via #[serde(default)].
    assert!(serde_json::from_str::<PowerZoneSeconds>("{}").is_ok());
    assert!(serde_json::from_str::<HrZoneSeconds>("{}").is_ok());
    assert!(serde_json::from_str::<QualityFlags>("{}").is_ok());
    assert!(
        RoutePoint {
            lat_deg: 0.0,
            lon_deg: 0.0,
            elevation_m: 10.0
        }
        .validate()
        .is_err()
    );
}

#[test]
fn guardrails_block_split_repeat_intensity_and_hidden_lower_body_strength() {
    let spec: WorkoutSpec = serde_json::from_value(json!({
        "schema_version": 1,
        "sport": "cycling",
        "name": "Split Bypass",
        "description": "",
        "category": "anaerobic",
        "steps": [{
            "type": "repeat",
            "count": 10,
            "label": "Sprints",
            "steps": [{
                "type": "steady",
                "duration_s": 120,
                "target_ftp": 2.0,
                "label": "Hard"
            }]
        }]
    }))
    .unwrap_or_else(|e| panic!("{e}"));
    let gr = validate_workout_guardrails(&spec, 250);
    assert!(!gr.valid);
    assert!(gr.errors.iter().any(|e| e.contains(">150% FTP")));

    let str_spec: StrengthWorkoutSpec = serde_json::from_value(json!({
        "schema_version": 1,
        "sport": "strength",
        "name": "Sneaky Squats",
        "description": "",
        "category": "upper_body",
        "estimated_duration_min": 45,
        "blocks": [{
            "block_type": "main",
            "label": "Main",
            "exercises": [{
                "name": "Back Squat",
                "movement_pattern": "squat",
                "sets": 6,
                "reps": 5,
                "rest_s": 120,
                "target_rpe_or_rir": "RIR 1"
            }]
        }]
    }))
    .unwrap_or_else(|e| panic!("{e}"));
    assert!(is_heavy_lower_body_strength(&str_spec));
    let sgr = validate_strength_workout_guardrails(&str_spec, &StrengthGuardrailContext::default());
    assert!(sgr.valid);

    // Run guardrail with NaN/Inf recent_weekly_km must not panic or produce NaN.
    let run_spec = RunWorkoutSpec {
        schema_version: 1,
        sport: "running".to_owned(),
        name: "Easy Run".to_owned(),
        description: String::new(),
        category: RunWorkoutCategory::Easy,
        steps: vec![RunWorkoutStep::Atomic(RunAtomicStep {
            step_type: RunAtomicStepType::Steady,
            duration_s: Some(1800),
            distance_m: None,
            pace_zone: None,
            pace_range_s_per_km: Some([f64::NAN, 300.0]),
            hr_zone: None,
            hr_range_bpm: None,
            rpe: None,
            open_target: None,
            label: Some("Easy".to_owned()),
            text_cue: None,
        })],
    };
    let rgr = validate_run_workout_guardrails(
        &run_spec,
        &RunGuardrailContext {
            threshold_pace_s_per_km: Some(f64::NAN),
            recent_weekly_km: Some(f64::INFINITY),
            planned_week_km_before_this: Some(f64::NAN),
            ..Default::default()
        },
    );
    assert!(rgr.predicted.tss.is_finite());
    assert!(rgr.predicted.avg_pace_s_per_km.is_finite());
}

#[test]
fn archive_french_commas_sports_and_garmin_sentinels() {
    assert_eq!(
        map_archive_sport_name("Course à pied").0,
        ArchiveSport::Running
    );
    assert_eq!(map_archive_sport_name("Vélo").0, ArchiveSport::Cycling);
    assert_eq!(
        map_archive_sport_name("Musculation").0,
        ArchiveSport::Strength
    );

    let csv = "Activity ID,Activity Date,Activity Name,Activity Type,Elapsed Time,Moving Time,Distance,Elevation Gain,Average Heart Rate,Average Watts\n\
               42,\"2026-05-01 08:00:00\",Sortie,Vélo,3600,3600,\"12,5\",\"312,4\",0,\"185,3\"\n";
    let rows = parse_strava_activities_csv(csv);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].sport, ArchiveSport::Cycling);
    assert_eq!(rows[0].distance_m, Some(12_500.0));
    assert_eq!(rows[0].elevation_gain_m, Some(312.4));
    assert_eq!(rows[0].avg_hr, None);
    assert_eq!(rows[0].avg_power, Some(185));

    let wellness = parse_garmin_wellness_export_json(&json!([{
        "calendarDate": "2026-05-01",
        "averageStressLevel": -1,
        "restingHeartRate": -2,
        "lastNightAvg": -5.0,
        "weight": -10.0,
        "bodyBatteryLowestValue": -1
    }]));
    assert_eq!(wellness.len(), 1);
    assert_eq!(wellness[0].stress_avg, None);
    assert_eq!(wellness[0].resting_hr_bpm, None);
    assert_eq!(wellness[0].hrv_rmssd_ms, None);
    assert_eq!(wellness[0].weight_kg, None);
    assert_eq!(wellness[0].body_battery_low, None);
}

#[test]
fn gpx_name_respects_closing_trk_boundary_and_erg_description_does_not_flip_mode() {
    let gpx = r#"<gpx><trk><trkseg>
        <trkpt lat="45.5017" lon="-73.5673"><ele>50</ele></trkpt>
        <trkpt lat="45.5027" lon="-73.5673"><ele>55</ele></trkpt>
    </trkseg></trk><wpt lat="45.5017" lon="-73.5673"><name>Coffee Shop</name></wpt></gpx>"#;
    let route = parse_gpx_route(gpx, "mont-royal.gpx").unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(route.name, "mont royal");

    let erg = "[COURSE HEADER]\n\
               VERSION = 2\n\
               UNITS = ENGLISH\n\
               DESCRIPTION = 20 minutes at 90 percent FTP\n\
               FILE NAME = test.erg\n\
               FTP = 250\n\
               MINUTES WATTS\n\
               [END COURSE HEADER]\n\
               [COURSE DATA]\n\
               0.00 200\n\
               10.00 200\n\
               [END COURSE DATA]\n";
    let imported = import_erg_or_mrc_text(erg, &ErgMrcImportOptions::default())
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(imported.description, "20 minutes at 90 percent FTP");
    if let WorkoutStep::Atomic(AtomicStep::Steady(st)) = &imported.steps[0] {
        assert!(st.target_ftp.is_some_and(|f| (f - 0.8).abs() < 0.02));
    } else {
        panic!("expected steady step");
    }
}

#[test]
fn fit_workout_french_transliteration_and_zip_macos_metadata_skip() {
    let spec = AnyWorkoutSpec::Cycling(WorkoutSpec {
        schema_version: 1,
        sport: Some("cycling".to_owned()),
        name: "Échauffement — Récupération".to_owned(),
        description: String::new(),
        category: WorkoutCategory::Endurance,
        steps: vec![WorkoutStep::Atomic(AtomicStep::Steady(SteadyStep {
            duration_s: 600,
            target_ftp: Some(0.65),
            target_watts: None,
            cadence_rpm: None,
            label: Some("Échauffement".to_owned()),
            text_cue: None,
        }))],
    });
    let fit_bytes = encode_workout_to_fit(&spec, &EncodeFitWorkoutOptions::default());
    let decoded = decode_fit_workout(&fit_bytes);
    assert!(decoded.valid_header && decoded.valid_file_crc);
    assert_eq!(
        decoded.workout_name.as_deref(),
        Some("Echauffement - Recuperation")
    );

    // Local-header-only ZIP with directory entry + __MACOSX/._ride.fit + real ride.fit.
    let mut zip_buf = Vec::new();
    let push_local = |buf: &mut Vec<u8>, name: &str, payload: &[u8]| {
        buf.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        buf.extend_from_slice(&20u16.to_le_bytes()); // version
        buf.extend_from_slice(&0u16.to_le_bytes()); // flags
        buf.extend_from_slice(&0u16.to_le_bytes()); // store
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(&(name.len() as u16).to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend_from_slice(name.as_bytes());
        buf.extend_from_slice(payload);
    };
    push_local(&mut zip_buf, "activities/", &[]);
    push_local(
        &mut zip_buf,
        "__MACOSX/._ride.fit",
        &[0x00, 0x05, 0x16, 0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    );
    push_local(&mut zip_buf, "activities/ride.fit", &fit_bytes);

    let extracted = unwrap_fit_zip_bytes_checked(&zip_buf).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(extracted, fit_bytes);
}
