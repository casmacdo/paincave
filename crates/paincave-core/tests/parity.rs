use std::io::Write;

use chrono::{DateTime, Utc};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use serde::Deserialize;

use paincave_core::crypto::{
    decrypt_secret, encrypt_secret, encrypt_secret_with_iv, generate_secure_token_hex,
    generate_uuid_v4, hmac_sha256_base64, sha256_base64url, sha256_hex, timing_safe_compare,
};
use paincave_core::fit::{
    DecodedFitWorkout, EncodeFitWorkoutOptions, NormalizedFitSport, decode_fit_workout,
    downsample_records, encode_cycling_fit, encode_workout_to_fit, parse_fit_records,
    unwrap_fit_zip_bytes,
};
use paincave_core::import::archive::parse_strava_activities_csv_with_now;
use paincave_core::import::{
    ArchiveActivityParams, ArchiveExternalProvider, ArchiveSport, build_archive_activity_item,
    map_archive_sport_name, parse_garmin_wellness_export_json,
};
use paincave_core::physiology::{
    CriticalPowerEstimate, DailyPmcOptions, DailyPmcPoint, DailyTssInput, RideMetricsResult,
    RunningMetricsOptions, RunningMetricsResult, RunningThresholds, compute_daily_pmc,
    compute_ride_metrics, compute_running_grade_factor, compute_running_metrics,
    estimate_critical_power,
};
use paincave_core::protocol::{
    AthleteThresholds, BridgeCommand, FlattenedStep, RideUploadSummary, RoutePayload, RoutePoint,
    TelemetrySample, UploadStatus, WorkoutStepMode,
};
use paincave_core::routes::{
    AnalyzedRoute, BuiltInRoutePreset, built_in_route_presets, parse_gpx_route,
};
use paincave_core::workout::import::ErgMrcFormat;
use paincave_core::workout::{
    AnyWorkoutSpec, ErgMrcImportOptions, GuardrailResult, RunGuardrailContext, RunGuardrailResult,
    RunWorkoutSpec, StrengthGuardrailContext, StrengthGuardrailResult, StrengthWorkoutSpec,
    WorkoutCategory, WorkoutSpec, flatten_run_workout, flatten_workout, import_erg_or_mrc_text,
    import_workout_file, import_zwo_xml, to_erg_text, to_zwo_xml, validate_run_workout_guardrails,
    validate_strength_workout_guardrails, validate_workout_guardrails,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct GoldenRideExpected {
    #[serde(flatten)]
    metrics: RideMetricsResult,
    cp_estimate: CriticalPowerEstimate,
}

#[derive(Deserialize)]
struct GoldenRideFixture {
    thresholds: AthleteThresholds,
    workout_spec: WorkoutSpec,
    planned_steps: Vec<FlattenedStep>,
    samples: Vec<TelemetrySample>,
    expected: GoldenRideExpected,
}

#[derive(Deserialize)]
struct GradeFactorCase {
    grade_pct: f64,
    factor: f64,
}

#[derive(Deserialize)]
struct GoldenRunningFixture {
    samples: Vec<TelemetrySample>,
    thresholds: RunningThresholds,
    expected: RunningMetricsResult,
    grade_factors: Vec<GradeFactorCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenPmcOptions {
    start_day: String,
    end_day: String,
    initial_ctl: f64,
    initial_atl: f64,
    prior_ctl_window: Vec<f64>,
}

#[derive(Deserialize)]
struct GoldenPmcFixture {
    inputs: Vec<DailyTssInput>,
    options: GoldenPmcOptions,
    expected: Vec<DailyPmcPoint>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoldenDecodedFitWorkout {
    valid_header: bool,
    valid_header_crc: bool,
    valid_file_crc: bool,
    file_type: Option<u8>,
    sport: Option<u8>,
    sub_sport: Option<u8>,
    workout_name: Option<String>,
    num_valid_steps: Option<u16>,
    steps: Vec<paincave_core::fit::workout_encoder::DecodedFitWorkoutStep>,
}

impl From<GoldenDecodedFitWorkout> for DecodedFitWorkout {
    fn from(g: GoldenDecodedFitWorkout) -> Self {
        Self {
            valid_header: g.valid_header,
            valid_header_crc: g.valid_header_crc,
            valid_file_crc: g.valid_file_crc,
            file_type: g.file_type,
            sport: g.sport,
            sub_sport: g.sub_sport,
            workout_name: g.workout_name,
            num_valid_steps: g.num_valid_steps,
            steps: g.steps,
        }
    }
}

#[derive(Deserialize)]
struct GoldenWorkoutsFixture {
    bike_spec: WorkoutSpec,
    bike_flattened_250: Vec<FlattenedStep>,
    bike_guardrail_260: GuardrailResult,
    bike_zwo_250: String,
    bike_erg_250: String,
    bike_zwo_reimport: WorkoutSpec,
    bike_erg_reimport: WorkoutSpec,
    bike_fit_bytes: Vec<u8>,
    bike_fit_decoded: GoldenDecodedFitWorkout,
    run_spec: RunWorkoutSpec,
    run_flattened_270: Vec<paincave_core::workout::FlattenedRunStep>,
    run_guardrail: RunGuardrailResult,
    run_fit_bytes: Vec<u8>,
    run_fit_decoded: GoldenDecodedFitWorkout,
    strength_spec: StrengthWorkoutSpec,
    strength_guardrail: StrengthGuardrailResult,
    strength_fit_bytes: Vec<u8>,
    strength_fit_decoded: GoldenDecodedFitWorkout,
}

#[derive(Deserialize)]
struct GoldenRoutesFixture {
    gpx_xml: String,
    gpx_parsed: AnalyzedRoute,
    presets: Vec<BuiltInRoutePreset>,
}

#[derive(Deserialize)]
struct GoldenCryptoFixture {
    aes_master: String,
    aes_plaintext: String,
    aes_encrypted: String,
    session_secret: String,
    session_token: String,
    session_sig_base64: String,
    pkce_verifier: String,
    pkce_challenge_s256: String,
}

#[test]
fn parity_golden_ride_and_cp() -> TestResult {
    let raw = include_str!("../fixtures/golden-ride.json");
    let fixture: GoldenRideFixture = serde_json::from_str(raw)?;

    let flattened = flatten_workout(&fixture.workout_spec, fixture.thresholds.ftp_watts)
        .map_err(|e| format!("flatten failed: {e}"))?;
    assert_eq!(flattened, fixture.planned_steps);

    let metrics = compute_ride_metrics(
        &fixture.samples,
        fixture.thresholds.ftp_watts,
        fixture.thresholds.lthr_bpm,
        fixture.thresholds.hrmax_bpm,
        fixture.thresholds.weight_kg,
        Some(&fixture.planned_steps),
    );
    assert_eq!(metrics, fixture.expected.metrics);

    let cp = estimate_critical_power(&metrics.peaks)
        .ok_or("expected valid critical power estimate from golden-ride peaks")?;
    assert_eq!(cp, fixture.expected.cp_estimate);
    Ok(())
}

#[test]
fn parity_golden_running_and_grade_factor() -> TestResult {
    let raw = include_str!("../fixtures/golden-running.json");
    let fixture: GoldenRunningFixture = serde_json::from_str(raw)?;

    for gf in &fixture.grade_factors {
        let actual = compute_running_grade_factor(gf.grade_pct);
        assert!(
            (actual - gf.factor).abs() < 1e-12,
            "grade {}%: expected {}, got {}",
            gf.grade_pct,
            gf.factor,
            actual
        );
    }

    let metrics = compute_running_metrics(
        &fixture.samples,
        &fixture.thresholds,
        &RunningMetricsOptions::default(),
    );
    assert_eq!(metrics, fixture.expected);
    Ok(())
}

#[test]
fn parity_golden_pmc() -> TestResult {
    let raw = include_str!("../fixtures/golden-pmc.json");
    let fixture: GoldenPmcFixture = serde_json::from_str(raw)?;

    let actual = compute_daily_pmc(
        &fixture.inputs,
        Some(DailyPmcOptions {
            start_day: Some(fixture.options.start_day),
            end_day: Some(fixture.options.end_day),
            initial_ctl: Some(fixture.options.initial_ctl),
            initial_atl: Some(fixture.options.initial_atl),
            prior_ctl_window: Some(fixture.options.prior_ctl_window),
        }),
    )
    .map_err(|e| format!("compute_daily_pmc failed: {e}"))?;

    assert_eq!(actual, fixture.expected);
    Ok(())
}

#[test]
fn parity_golden_workouts_fit_zwo_erg_guardrails() -> TestResult {
    let raw = include_str!("../fixtures/golden-workouts.json");
    let fixture: GoldenWorkoutsFixture = serde_json::from_str(raw)?;

    let flattened_bike = flatten_workout(&fixture.bike_spec, 250)?;
    assert_eq!(flattened_bike, fixture.bike_flattened_250);

    let guardrail_bike = validate_workout_guardrails(&fixture.bike_spec, 260);
    assert_eq!(guardrail_bike, fixture.bike_guardrail_260);

    let zwo = to_zwo_xml(&fixture.bike_spec, 250)?;
    assert_eq!(zwo, fixture.bike_zwo_250);

    let erg = to_erg_text(&fixture.bike_spec, 250)?;
    assert_eq!(erg, fixture.bike_erg_250);

    let zwo_reimport = import_zwo_xml(&zwo, "fallback.zwo")?;
    assert_eq!(zwo_reimport, fixture.bike_zwo_reimport);

    let erg_reimport = import_erg_or_mrc_text(
        &erg,
        &ErgMrcImportOptions {
            fallback_name: Some("4x8m Threshold.erg".to_string()),
            ..Default::default()
        },
    )?;
    assert_eq!(erg_reimport, fixture.bike_erg_reimport);

    let bike_fit = encode_workout_to_fit(
        &AnyWorkoutSpec::Cycling(fixture.bike_spec),
        &EncodeFitWorkoutOptions {
            ftp_watts: Some(260),
            created_at_iso: Some("2026-05-12T08:00:00Z".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(bike_fit, fixture.bike_fit_bytes);
    assert_eq!(
        decode_fit_workout(&bike_fit),
        DecodedFitWorkout::from(fixture.bike_fit_decoded)
    );

    let run_flattened = match flatten_run_workout(&fixture.run_spec, 270.0) {
        Ok(flat) => flat,
        Err(e) => panic!("run flatten failed: {e}"),
    };
    assert_eq!(run_flattened, fixture.run_flattened_270);

    let run_guardrail = validate_run_workout_guardrails(
        &fixture.run_spec,
        &RunGuardrailContext {
            threshold_pace_s_per_km: Some(270.0),
            lthr_bpm: None,
            hrmax_bpm: None,
            recent_weekly_km: Some(30.0),
            planned_week_km_before_this: Some(28.0),
            adjacent_quality_run: true,
        },
    );
    assert_eq!(run_guardrail, fixture.run_guardrail);

    let run_fit = encode_workout_to_fit(
        &AnyWorkoutSpec::Running(fixture.run_spec),
        &EncodeFitWorkoutOptions {
            threshold_pace_s_per_km: Some(270.0),
            created_at_iso: Some("2026-05-12T08:00:00Z".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(run_fit, fixture.run_fit_bytes);
    assert_eq!(
        decode_fit_workout(&run_fit),
        DecodedFitWorkout::from(fixture.run_fit_decoded)
    );

    let strength_guardrail = validate_strength_workout_guardrails(
        &fixture.strength_spec,
        &StrengthGuardrailContext {
            adjacent_key_endurance_session: Some("5x1k Threshold Cruise (2026-05-12)".to_string()),
        },
    );
    assert_eq!(strength_guardrail, fixture.strength_guardrail);

    let strength_fit = encode_workout_to_fit(
        &AnyWorkoutSpec::Strength(fixture.strength_spec),
        &EncodeFitWorkoutOptions {
            created_at_iso: Some("2026-05-12T08:00:00Z".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(strength_fit, fixture.strength_fit_bytes);
    assert_eq!(
        decode_fit_workout(&strength_fit),
        DecodedFitWorkout::from(fixture.strength_fit_decoded)
    );
    Ok(())
}

#[test]
fn parity_golden_routes_and_presets() -> TestResult {
    let raw = include_str!("../fixtures/golden-routes.json");
    let fixture: GoldenRoutesFixture = serde_json::from_str(raw)?;

    let parsed = parse_gpx_route(&fixture.gpx_xml, "fallback.gpx")?;
    assert_eq!(parsed, fixture.gpx_parsed);
    let actual_presets = built_in_route_presets();
    assert_eq!(actual_presets.len(), fixture.presets.len());
    for (actual, expected) in actual_presets.iter().zip(fixture.presets.iter()) {
        assert_eq!(actual.id, expected.id);
        assert_eq!(actual.name, expected.name);
        assert_eq!(actual.description, expected.description);
        assert_eq!(actual.loop_route, expected.loop_route);
        assert_eq!(
            actual.distance_m, expected.distance_m,
            "preset {} distance",
            actual.id
        );
        assert_eq!(
            actual.total_ascent_m, expected.total_ascent_m,
            "preset {} ascent",
            actual.id
        );
        assert_eq!(
            actual.total_descent_m, expected.total_descent_m,
            "preset {} descent",
            actual.id
        );
        assert_eq!(
            actual.max_grade_pct, expected.max_grade_pct,
            "preset {} grade",
            actual.id
        );
        assert_eq!(
            actual.min_elevation_m, expected.min_elevation_m,
            "preset {} min_elev",
            actual.id
        );
        assert_eq!(
            actual.max_elevation_m, expected.max_elevation_m,
            "preset {} max_elev",
            actual.id
        );
        assert_eq!(
            actual.points.len(),
            expected.points.len(),
            "preset {} points len",
            actual.id
        );
        for (idx, (a, e)) in actual.points.iter().zip(expected.points.iter()).enumerate() {
            assert_eq!(a, e, "preset {} point {idx}", actual.id);
        }
    }
    Ok(())
}

#[test]
fn parity_golden_crypto_vectors() -> TestResult {
    let raw = include_str!("../fixtures/golden-crypto.json");
    let fixture: GoldenCryptoFixture = serde_json::from_str(raw)?;

    let iv = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
    let encrypted = encrypt_secret_with_iv(&fixture.aes_plaintext, &fixture.aes_master, &iv)?;
    assert_eq!(encrypted, fixture.aes_encrypted);

    let decrypted = decrypt_secret(&fixture.aes_encrypted, &fixture.aes_master)?;
    assert_eq!(decrypted, fixture.aes_plaintext);

    let random_enc = encrypt_secret("oauth-refresh-token-xyz", &fixture.aes_master)?;
    assert_eq!(
        decrypt_secret(&random_enc, &fixture.aes_master)?,
        "oauth-refresh-token-xyz"
    );
    assert!(decrypt_secret(&random_enc, "wrong-master-secret").is_err());

    let sig = hmac_sha256_base64(&fixture.session_secret, &fixture.session_token);
    assert_eq!(sig, fixture.session_sig_base64);

    let challenge = sha256_base64url(fixture.pkce_verifier.as_bytes());
    assert_eq!(challenge, fixture.pkce_challenge_s256);

    assert!(timing_safe_compare("abc-123", "abc-123"));
    assert!(!timing_safe_compare("abc-123", "abc-124"));
    assert!(!timing_safe_compare("short", "longer"));

    let uuid = generate_uuid_v4();
    assert_eq!(uuid.len(), 36);
    assert_ne!(uuid, generate_uuid_v4());

    let token = generate_secure_token_hex(16);
    assert_eq!(token.len(), 32);
    assert_eq!(sha256_hex(b"hello").len(), 64);
    Ok(())
}

fn push_zip_u16(buf: &mut Vec<u8>, v: u16) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_zip_u32(buf: &mut Vec<u8>, v: u32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn make_zip_bytes(entries: &[(&str, &[u8], u16)], bit3_streaming: bool) -> TestResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut cd = Vec::new();

    for &(name, data, method) in entries {
        let compressed = match method {
            0 => data.to_vec(),
            8 => {
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(data)?;
                enc.finish()?
            }
            _ => return Err("unsupported compression method".into()),
        };

        let local_offset = out.len() as u32;
        let flags: u16 = if bit3_streaming { 0x0008 } else { 0 };

        // Local file header (30 bytes + name)
        push_zip_u32(&mut out, 0x0403_4b50);
        push_zip_u16(&mut out, 20);
        push_zip_u16(&mut out, flags);
        push_zip_u16(&mut out, method);
        push_zip_u16(&mut out, 0);
        push_zip_u16(&mut out, 0);
        push_zip_u32(&mut out, 0);
        push_zip_u32(
            &mut out,
            if bit3_streaming {
                0
            } else {
                compressed.len() as u32
            },
        );
        push_zip_u32(&mut out, if bit3_streaming { 0 } else { data.len() as u32 });
        push_zip_u16(&mut out, name.len() as u16);
        push_zip_u16(&mut out, 0);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&compressed);

        if bit3_streaming {
            push_zip_u32(&mut out, 0x0807_4b50);
            push_zip_u32(&mut out, 0);
            push_zip_u32(&mut out, compressed.len() as u32);
            push_zip_u32(&mut out, data.len() as u32);
        }

        // Central directory header (46 bytes + name)
        push_zip_u32(&mut cd, 0x0201_4b50);
        push_zip_u16(&mut cd, 20);
        push_zip_u16(&mut cd, 20);
        push_zip_u16(&mut cd, flags);
        push_zip_u16(&mut cd, method);
        push_zip_u16(&mut cd, 0);
        push_zip_u16(&mut cd, 0);
        push_zip_u32(&mut cd, 0);
        push_zip_u32(&mut cd, compressed.len() as u32);
        push_zip_u32(&mut cd, data.len() as u32);
        push_zip_u16(&mut cd, name.len() as u16);
        push_zip_u16(&mut cd, 0);
        push_zip_u16(&mut cd, 0);
        push_zip_u16(&mut cd, 0);
        push_zip_u16(&mut cd, 0);
        push_zip_u32(&mut cd, 0);
        push_zip_u32(&mut cd, local_offset);
        cd.extend_from_slice(name.as_bytes());
    }

    let cd_offset = out.len() as u32;
    let cd_size = cd.len() as u32;
    out.extend_from_slice(&cd);

    // EOCD (22 bytes)
    push_zip_u32(&mut out, 0x0605_4b50);
    push_zip_u16(&mut out, 0);
    push_zip_u16(&mut out, 0);
    push_zip_u16(&mut out, entries.len() as u16);
    push_zip_u16(&mut out, entries.len() as u16);
    push_zip_u32(&mut out, cd_size);
    push_zip_u32(&mut out, cd_offset);
    push_zip_u16(&mut out, 0);

    Ok(out)
}

#[test]
fn fit_activity_roundtrip_and_zip_unwrapping() -> TestResult {
    let raw_ride = include_str!("../fixtures/golden-ride.json");
    let fixture: GoldenRideFixture = serde_json::from_str(raw_ride)?;
    let started_at: DateTime<Utc> = "2026-11-15T14:30:00Z".parse()?;

    let fit_bytes = encode_cycling_fit(started_at, &fixture.samples, &fixture.expected.metrics);
    assert_eq!(&fit_bytes[8..12], b".FIT");

    let parsed = parse_fit_records(&fit_bytes)?;
    assert_eq!(parsed.sport, NormalizedFitSport::Cycling);
    assert_eq!(
        parsed.start_time_iso.as_deref(),
        Some("2026-11-15T14:30:00.000Z")
    );
    assert_eq!(parsed.samples.len(), fixture.samples.len());
    assert_eq!(parsed.samples[0].watts, fixture.samples[0].watts);
    assert_eq!(parsed.samples[500].hr_bpm, fixture.samples[500].hr_bpm);

    let downsampled = downsample_records(&parsed.samples, 60);
    assert_eq!(downsampled.len(), 20);

    // Passthrough on non-ZIP .fit bytes
    assert_eq!(unwrap_fit_zip_bytes(&fit_bytes), fit_bytes);

    // Standard deflated ZIP picking .fit over metadata file
    let std_zip = make_zip_bytes(
        &[
            ("notes.txt", b"hello world", 0),
            ("activity/ride_1.FIT", &fit_bytes, 8),
        ],
        false,
    )?;
    assert_eq!(unwrap_fit_zip_bytes(&std_zip), fit_bytes);

    // Garmin bit-3 streaming data descriptor ZIP (local comp_size = 0)
    let bit3_zip = make_zip_bytes(&[("123456_ACTIVITY.fit", &fit_bytes, 8)], true)?;
    assert_eq!(unwrap_fit_zip_bytes(&bit3_zip), fit_bytes);

    Ok(())
}

#[test]
fn workout_import_guardrail_and_archive_edge_cases() -> TestResult {
    let zwo_with_intervals = r#"
<workout_file>
  <name>VO2 5x3</name>
  <description>Hard aerobic intervals</description>
  <sportType>bike</sportType>
  <workout>
    <Warmup Duration="300" PowerLow="0.5" PowerHigh="0.7" Cadence="90"/>
    <IntervalsT Repeat="5" OnDuration="180" OnPower="1.15" OffDuration="180" OffPower="0.50" Cadence="100" CadenceResting="85"/>
    <FreeRide Duration="300" Cadence="85"/>
  </workout>
</workout_file>
"#;
    let parsed_zwo = import_workout_file("vo2_5x3.zwo", zwo_with_intervals, None)?;
    assert_eq!(parsed_zwo.name, "VO2 5x3");
    assert_eq!(parsed_zwo.category, WorkoutCategory::Vo2max);
    let flat_zwo = flatten_workout(&parsed_zwo, 250)?;
    assert_eq!(
        flat_zwo.iter().map(|s| s.duration_s).sum::<u32>(),
        300 + 5 * 360 + 300
    );

    let mrc_text = "\
[COURSE HEADER]
VERSION = 2
UNITS = ENGLISH
DESCRIPTION = Sweet Spot 2x10
MINUTES WATTS
[END COURSE HEADER]
[COURSE DATA]
0.0\t55
5.0\t75
5.0\t88
15.0\t88
15.0\t55
20.0\t55
[END COURSE DATA]";
    let parsed_mrc = import_workout_file("sweet_spot.mrc", mrc_text, Some(260))?;
    assert_eq!(parsed_mrc.name, "sweet spot");
    let explicit_mrc = import_erg_or_mrc_text(
        mrc_text,
        &ErgMrcImportOptions {
            fallback_name: Some("SS".to_string()),
            fallback_ftp_watts: Some(260),
            format_hint: Some(ErgMrcFormat::Mrc),
        },
    )?;
    assert_eq!(explicit_mrc.name, "SS");

    // Guardrail rejects too-short session (<300s) and extreme intensity
    let bad_spec = WorkoutSpec {
        schema_version: 1,
        sport: None,
        name: "Too Hard Too Short".to_string(),
        description: String::new(),
        category: WorkoutCategory::Sprint,
        steps: vec![paincave_core::workout::WorkoutStep::Atomic(
            paincave_core::workout::AtomicStep::Steady(paincave_core::workout::SteadyStep {
                duration_s: 180,
                target_ftp: Some(1.6),
                target_watts: None,
                label: None,
                cadence_rpm: None,
                text_cue: None,
            }),
        )],
    };
    let bad_guard = validate_workout_guardrails(&bad_spec, 250);
    assert!(!bad_guard.valid);
    assert!(bad_guard.errors.len() >= 2);

    // Strava CSV + Garmin wellness + archive normalization
    let csv = "Activity ID,Activity Date,Activity Name,Activity Type,Elapsed Time,Moving Time,Distance,Elevation Gain,Average Heart Rate,Max Heart Rate,Average Watts,Filename\n\
               1001,\"May 12, 2026, 7:30:00 AM\",Morning Spin,Virtual Ride,1800,1800,25000,120,145,168,210,activities/1001.fit.gz\n";
    let rows = parse_strava_activities_csv_with_now(csv, Utc::now());
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].sport, ArchiveSport::Cycling);
    assert_eq!(rows[0].ride_day, "2026-05-12");

    let (mapped_sport, _) = map_archive_sport_name("Trail Running");
    assert_eq!(mapped_sport, ArchiveSport::Running);

    let wellness_val: serde_json::Value = serde_json::from_str(
        r#"[{"calendarDate":"2026-05-12","restingHeartRate":44,"sleepTimeSeconds":27000,"weight":72500}]"#,
    )?;
    let wellness = parse_garmin_wellness_export_json(&wellness_val);
    assert_eq!(wellness.len(), 1);
    assert_eq!(wellness[0].resting_hr_bpm, Some(44));
    assert_eq!(wellness[0].weight_kg, Some(72.5));

    let archived = build_archive_activity_item(ArchiveActivityParams {
        ride_uuid: generate_uuid_v4(),
        external_provider: ArchiveExternalProvider::StravaArchive,
        external_id: "1001".to_string(),
        name: "Morning Spin".to_string(),
        started_at: "2026-05-12T07:30:00.000Z".to_string(),
        sport: ArchiveSport::Cycling,
        sub_sport: Some("virtual_activity".to_string()),
        duration_s: Some(1800),
        elapsed_s: Some(1800),
        distance_m: Some(25_000.0),
        elevation_gain_m: Some(120.0),
        avg_hr: Some(145),
        max_hr: Some(168),
        avg_power: Some(210),
        notes: None,
        ftp_watts: Some(260),
        threshold_pace_s_per_km: None,
        lthr_bpm: Some(172),
        hrmax_bpm: Some(190),
        weight_kg: Some(72.5),
        fit_bytes: None,
        gpx_xml: None,
    })?;
    assert_eq!(archived.summary.ride_day, "2026-05-12");

    // Protocol validation checks
    let cmd = BridgeCommand::SetErgBias { bias_pct: 160 };
    assert!(cmd.validate().is_err());

    let route = RoutePayload {
        name: "Test".to_string(),
        points: vec![
            RoutePoint {
                lat_deg: 45.0,
                lon_deg: -73.0,
                elevation_m: 100.0,
            },
            RoutePoint {
                lat_deg: 45.01,
                lon_deg: -73.0,
                elevation_m: 120.0,
            },
        ],
        loop_route: true,
        sim_mode: true,
        trainer_difficulty_pct: 100,
    };
    route.validate()?;

    let dummy_summary = RideUploadSummary {
        ride_uuid: generate_uuid_v4(),
        name: "Valid".to_string(),
        source: "indoor_bridge".to_string(),
        workout_id: None,
        planned_session_id: None,
        started_at: "2026-05-12T07:30:00Z".to_string(),
        ride_day: "2026-05-12".to_string(),
        duration_s: 600,
        elapsed_s: 600,
        work_kj: 100.0,
        distance_m: None,
        elevation_gain_m: None,
        elevation_loss_m: None,
        avg_power: Some(200),
        np_watts: Some(205),
        intensity_factor: Some(0.8),
        tss: 12.0,
        variability_index: Some(1.03),
        avg_hr: Some(150),
        max_hr: Some(165),
        efficiency_factor: Some(1.37),
        pw_hr_decoupling: Some(1.5),
        hrr_60s: Some(22),
        time_gt_90_hrmax_s: 0,
        avg_cadence: Some(88),
        compliance_pct: Some(100.0),
        rpe: Some(6),
        feel: Some(4),
        notes: String::new(),
        upload_strava: None,
        ftp_snapshot: 255,
        lthr_snapshot: Some(170),
        hrmax_snapshot: Some(190),
        weight_kg_snapshot: Some(72.5),
        power_zones: Default::default(),
        hr_zones: Default::default(),
        quality_flags: Default::default(),
        intervals: Vec::new(),
        peaks: Vec::new(),
    };
    dummy_summary.validate()?;
    let _ = TelemetrySample {
        t_s: 0,
        watts: Some(200),
        hr_bpm: Some(150),
        cadence_rpm: Some(88),
        speed_kph: Some(32.0),
        target_watts: Some(200),
        step_index: Some(0),
        erg_bias_pct: Some(100),
        synthetic_route: false,
        lat_deg: None,
        lon_deg: None,
        elevation_m: None,
        distance_m: None,
        grade_pct: None,
        bearing_deg: None,
    };
    let _ = WorkoutStepMode::Erg;
    let _ = UploadStatus::Queued;
    Ok(())
}
