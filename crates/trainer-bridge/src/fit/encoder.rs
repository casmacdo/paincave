pub use paincave_core::fit::activity_encoder::encode_cycling_fit;

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::physiology::compute_ride_metrics;
    use crate::protocol::TelemetrySample;

    #[test]
    fn round_trip_fit_file_decodes_cleanly_with_fitparser() -> anyhow::Result<()> {
        let samples: Vec<TelemetrySample> = (0..60)
            .map(|t| TelemetrySample {
                t_s: t,
                watts: Some(220 + ((t % 5) as u16) * 3),
                hr_bpm: Some(145 + (t % 4) as u8),
                cadence_rpm: Some(90),
                speed_kph: Some(32.4),
                target_watts: Some(225),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: None,
                grade_pct: None,
                bearing_deg: None,
            })
            .collect();

        let metrics = compute_ride_metrics(&samples, 260, Some(172), Some(190), Some(72.0), None);
        let started = Utc::now();
        let fit_bytes = encode_cycling_fit(started, &samples, &metrics);

        let parsed = fitparser::from_bytes(&fit_bytes)?;
        let record_count = parsed
            .iter()
            .filter(|m| m.kind() == fitparser::profile::MesgNum::Record)
            .count();
        let has_session = parsed
            .iter()
            .any(|m| m.kind() == fitparser::profile::MesgNum::Session);
        let has_activity = parsed
            .iter()
            .any(|m| m.kind() == fitparser::profile::MesgNum::Activity);

        assert_eq!(record_count, 60);
        assert!(has_session);
        assert!(has_activity);

        let first_record = parsed
            .iter()
            .find(|m| m.kind() == fitparser::profile::MesgNum::Record)
            .ok_or_else(|| anyhow::anyhow!("missing record"))?;
        let field_names: Vec<&str> = first_record.fields().iter().map(|f| f.name()).collect();
        assert!(!field_names.contains(&"position_lat"));
        assert!(!field_names.contains(&"position_long"));
        Ok(())
    }

    #[test]
    fn encodes_synthetic_route_position_elevation_distance_and_speed() -> anyhow::Result<()> {
        let samples = vec![
            TelemetrySample {
                t_s: 0,
                watts: Some(200),
                hr_bpm: Some(145),
                cadence_rpm: Some(90),
                speed_kph: Some(26.0),
                target_watts: Some(200),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: true,
                lat_deg: Some(0.01),
                lon_deg: Some(0.01),
                elevation_m: Some(100.0),
                distance_m: Some(0.0),
                grade_pct: Some(3.6),
                bearing_deg: Some(0.0),
            },
            TelemetrySample {
                t_s: 1,
                watts: Some(200),
                hr_bpm: Some(145),
                cadence_rpm: Some(90),
                speed_kph: Some(26.0),
                target_watts: Some(200),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: true,
                lat_deg: Some(0.011),
                lon_deg: Some(0.01),
                elevation_m: Some(104.0),
                distance_m: Some(125.0),
                grade_pct: Some(3.6),
                bearing_deg: Some(90.0),
            },
            TelemetrySample {
                t_s: 2,
                watts: Some(200),
                hr_bpm: Some(145),
                cadence_rpm: Some(90),
                speed_kph: Some(26.0),
                target_watts: Some(200),
                step_index: Some(0),
                erg_bias_pct: Some(100),
                synthetic_route: true,
                lat_deg: Some(0.012),
                lon_deg: Some(0.01),
                elevation_m: Some(102.0),
                distance_m: Some(250.0),
                grade_pct: Some(-2.0),
                bearing_deg: Some(180.0),
            },
        ];

        let metrics = compute_ride_metrics(&samples, 260, Some(172), Some(190), Some(72.0), None);
        let fit_bytes = encode_cycling_fit(Utc::now(), &samples, &metrics);
        let parsed = fitparser::from_bytes(&fit_bytes)?;

        let file_id = parsed
            .iter()
            .find(|message| message.kind() == fitparser::profile::MesgNum::FileId)
            .ok_or_else(|| anyhow::anyhow!("FIT file_id is present"))?;
        let product = file_id
            .fields()
            .iter()
            .find(|field| field.name() == "product")
            .ok_or_else(|| anyhow::anyhow!("FIT file_id product is present"))?;
        assert_eq!(product.value().to_string(), "65001");

        let record = parsed
            .iter()
            .find(|message| message.kind() == fitparser::profile::MesgNum::Record)
            .ok_or_else(|| anyhow::anyhow!("synthetic route record is present"))?;
        let field_names: Vec<&str> = record.fields().iter().map(|field| field.name()).collect();
        assert!(field_names.contains(&"position_lat"));
        assert!(field_names.contains(&"position_long"));
        assert!(field_names.contains(&"enhanced_altitude"));
        assert!(field_names.contains(&"distance"));
        assert!(field_names.contains(&"enhanced_speed"));

        let session = parsed
            .iter()
            .find(|message| message.kind() == fitparser::profile::MesgNum::Session)
            .ok_or_else(|| anyhow::anyhow!("session message is present"))?;
        let sub_sport = session
            .fields()
            .iter()
            .find(|field| field.name() == "sub_sport")
            .ok_or_else(|| anyhow::anyhow!("session sub_sport is present"))?;
        assert_eq!(sub_sport.value().to_string(), "virtual_activity");
        let ascent = session
            .fields()
            .iter()
            .find(|field| field.name() == "total_ascent")
            .ok_or_else(|| anyhow::anyhow!("session total_ascent is present"))?;
        assert_eq!(ascent.value().to_string(), "4");
        let descent = session
            .fields()
            .iter()
            .find(|field| field.name() == "total_descent")
            .ok_or_else(|| anyhow::anyhow!("session total_descent is present"))?;
        assert_eq!(descent.value().to_string(), "2");
        Ok(())
    }

    #[test]
    fn encodes_one_lap_per_interval_and_integrates_distance_over_real_dt() -> anyhow::Result<()> {
        use crate::protocol::{FlattenedStep, WorkoutStepMode};

        let samples: Vec<TelemetrySample> = (0..120)
            .map(|t| TelemetrySample {
                t_s: t,
                watts: Some(200),
                hr_bpm: Some(140),
                cadence_rpm: Some(90),
                speed_kph: Some(36.0),
                target_watts: Some(200),
                step_index: Some(usize::from(t >= 60)),
                erg_bias_pct: Some(100),
                synthetic_route: false,
                lat_deg: None,
                lon_deg: None,
                elevation_m: None,
                distance_m: None,
                grade_pct: None,
                bearing_deg: None,
            })
            .collect();
        let steps: Vec<FlattenedStep> = (0..2)
            .map(|i| FlattenedStep {
                step_index: i,
                label: format!("Step {i}"),
                start_offset_s: (i as u32) * 60,
                duration_s: 60,
                mode: WorkoutStepMode::Erg,
                watts_start: Some(200),
                watts_end: Some(200),
                grade_pct: None,
                resistance_pct: None,
                cadence_rpm: None,
                text_cue: None,
                is_work_interval: true,
            })
            .collect();
        let metrics = compute_ride_metrics(
            &samples,
            260,
            Some(172),
            Some(190),
            Some(72.0),
            Some(&steps),
        );
        assert_eq!(metrics.intervals.len(), 2);

        let parsed = fitparser::from_bytes(&encode_cycling_fit(Utc::now(), &samples, &metrics))?;
        let laps = parsed
            .iter()
            .filter(|m| m.kind() == fitparser::profile::MesgNum::Lap)
            .count();
        assert_eq!(laps, 2);

        let session = parsed
            .iter()
            .find(|m| m.kind() == fitparser::profile::MesgNum::Session)
            .ok_or_else(|| anyhow::anyhow!("session message is present"))?;
        let num_laps = session
            .fields()
            .iter()
            .find(|f| f.name() == "num_laps")
            .ok_or_else(|| anyhow::anyhow!("num_laps is present"))?;
        assert_eq!(num_laps.value().to_string(), "2");

        let last_distance = parsed
            .iter()
            .rfind(|m| m.kind() == fitparser::profile::MesgNum::Record)
            .and_then(|m| m.fields().iter().find(|f| f.name() == "distance"))
            .ok_or_else(|| anyhow::anyhow!("record distance is present"))?
            .value()
            .to_string()
            .parse::<f64>()?;
        assert!((last_distance - 1190.0).abs() < 0.5);
        Ok(())
    }
}
