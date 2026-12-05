//! Multi-facet workout filtering and sorting shared by Workouts Library and Calendar Dock.

use std::cmp::Ordering;

use paincave_core::workout::{AnyWorkoutSpec, WorkoutStep, flatten_workout};

use crate::api::WorkoutRecord;
use crate::calendar_templates::CalendarTemplate;

/// Derive the quick cycling builder controls from an existing cycling workout.
pub fn derive_cycling_builder_params(workout: &WorkoutRecord, ftp_watts: u16) -> (u32, u32, u32) {
    let minutes = (workout.duration_s / 60).clamp(15, 240);
    let mut target_pct = 90_u32;

    if let Some(AnyWorkoutSpec::Cycling(spec)) = workout.parsed_spec()
        && ftp_watts > 0
        && let Ok(steps) = flatten_workout(&spec, ftp_watts)
    {
        let mut highest_work_pct = 0_u32;
        for step in steps {
            if !step.is_work_interval {
                continue;
            }
            let start = step.watts_start.unwrap_or(0);
            let end = step.watts_end.unwrap_or(start);
            let avg_watts = u32::from(start.max(end));
            let pct = ((avg_watts as f64 / f64::from(ftp_watts)) * 100.0).round() as u32;
            highest_work_pct = highest_work_pct.max(pct);
        }
        if highest_work_pct > 0 {
            target_pct = highest_work_pct.clamp(40, 150);
        }

        let repeat_count = spec
            .steps
            .iter()
            .filter_map(|step| match step {
                WorkoutStep::Repeat(rep) => Some(u32::from(rep.count)),
                WorkoutStep::Atomic(_) => None,
            })
            .sum::<u32>();
        if repeat_count > 0 {
            return (minutes, target_pct, repeat_count.clamp(1, 12));
        }
    }

    (minutes, target_pct, 1)
}

/// Add a locale-specific copy suffix to an existing workout name.
pub fn copy_workout_name(name: &str, suffix: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        suffix.trim().to_owned()
    } else {
        format!("{trimmed}{suffix}")
    }
}

/// Duration bucket filter options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DurationFilter {
    #[default]
    All,
    Short,
    Medium,
    Long,
    ExtraLong,
}

impl DurationFilter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Short => "short",
            Self::Medium => "medium",
            Self::Long => "long",
            Self::ExtraLong => "extralong",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "short" => Self::Short,
            "medium" => Self::Medium,
            "long" => Self::Long,
            "extralong" => Self::ExtraLong,
            _ => Self::All,
        }
    }

    pub fn matches(self, duration_s: u32) -> bool {
        match self {
            Self::All => true,
            Self::Short => duration_s <= 1800,
            Self::Medium => duration_s > 1800 && duration_s <= 3600,
            Self::Long => duration_s > 3600 && duration_s <= 5400,
            Self::ExtraLong => duration_s > 5400,
        }
    }
}

/// Intensity Factor (IF) bucket filter options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IntensityFilter {
    #[default]
    All,
    Easy,
    Moderate,
    Hard,
    VeryHard,
}

impl IntensityFilter {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Easy => "easy",
            Self::Moderate => "moderate",
            Self::Hard => "hard",
            Self::VeryHard => "very_hard",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "easy" => Self::Easy,
            "moderate" => Self::Moderate,
            "hard" => Self::Hard,
            "very_hard" => Self::VeryHard,
            _ => Self::All,
        }
    }

    pub fn matches(self, intensity_factor: f64) -> bool {
        match self {
            Self::All => true,
            Self::Easy => intensity_factor < 0.72,
            Self::Moderate => (0.72..0.85).contains(&intensity_factor),
            Self::Hard => (0.85..0.96).contains(&intensity_factor),
            Self::VeryHard => intensity_factor >= 0.96,
        }
    }
}

/// Sort order for filtered workout library results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WorkoutSort {
    #[default]
    Recent,
    DurationAsc,
    DurationDesc,
    TssDesc,
    IntensityDesc,
    NameAsc,
}

impl WorkoutSort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recent => "recent",
            Self::DurationAsc => "duration_asc",
            Self::DurationDesc => "duration_desc",
            Self::TssDesc => "tss_desc",
            Self::IntensityDesc => "intensity_desc",
            Self::NameAsc => "name_asc",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "duration_asc" => Self::DurationAsc,
            "duration_desc" => Self::DurationDesc,
            "tss_desc" => Self::TssDesc,
            "intensity_desc" => Self::IntensityDesc,
            "name_asc" => Self::NameAsc,
            _ => Self::Recent,
        }
    }
}

/// Normalize multi-sport categories into consistent filter buckets.
pub fn canonical_category_group(raw_category: &str, sport: &str) -> &'static str {
    let cat = raw_category.trim().to_ascii_lowercase().replace('-', "_");
    match cat.as_str() {
        "recovery" | "active_recovery" => "recovery",
        "endurance" | "easy" | "aerobic" | "long_run" => "endurance",
        "tempo" => "tempo",
        "sweet_spot" | "sweetspot" => "sweet_spot",
        "threshold" | "ftp" | "ftp_test" => "threshold",
        "vo2max" | "vo2" | "intervals" => "vo2max",
        "anaerobic" | "race_prep" | "hills" | "strides" => "anaerobic",
        "sprint" => "sprint",
        "strength" | "mobility" | "core_stability" | "heavy_lower" | "upper_body" | "full_body"
        | "injury_prevention" | "explosive" => "strength",
        _ if sport.eq_ignore_ascii_case("strength") || sport.eq_ignore_ascii_case("mobility") => {
            "strength"
        }
        _ => "custom",
    }
}

/// Category group and estimated IF for quick-start calendar templates.
pub fn template_category_and_if(template_id: &str) -> (&'static str, f64) {
    match template_id {
        "recovery_spin" => ("recovery", 0.55),
        "endurance_z2" => ("endurance", 0.68),
        "sweet_spot" => ("sweet_spot", 0.88),
        "threshold_2x12" => ("threshold", 0.95),
        "vo2max_4x3" => ("vo2max", 1.02),
        "easy_run_35" => ("endurance", 0.70),
        "strength_core" => ("strength", 0.65),
        _ => ("custom", 0.75),
    }
}

/// Resolve or estimate Intensity Factor (IF) for any workout record.
pub fn estimate_workout_if(workout: &WorkoutRecord) -> f64 {
    if let Some(val) = workout.predicted_if
        && val.is_finite()
        && val > 0.0
    {
        return val;
    }

    if let Some(AnyWorkoutSpec::Cycling(ref spec)) = workout.parsed_spec()
        && let Ok(steps) = flatten_workout(spec, 250)
    {
        let mut weighted_sum = 0.0_f64;
        let mut dur_sum = 0.0_f64;
        for step in steps {
            if let Some(w0) = step.watts_start {
                let w1 = step.watts_end.unwrap_or(w0);
                let avg_w = (f64::from(w0) + f64::from(w1)) * 0.5;
                let dur = f64::from(step.duration_s);
                weighted_sum += (avg_w / 250.0) * dur;
                dur_sum += dur;
            }
        }
        if dur_sum > 0.0 {
            return (weighted_sum / dur_sum).clamp(0.35, 1.50);
        }
    }

    match canonical_category_group(&workout.category, workout.effective_sport()) {
        "recovery" => 0.55,
        "endurance" => 0.68,
        "tempo" => 0.80,
        "sweet_spot" => 0.88,
        "threshold" => 0.95,
        "vo2max" => 1.04,
        "anaerobic" => 1.10,
        "sprint" => 1.15,
        "strength" => 0.65,
        _ => 0.75,
    }
}

/// Complete filter and sort state shared between Workout Library and Calendar Dock.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkoutFilterCriteria {
    pub query: String,
    pub sport: String,
    pub category: String,
    pub duration: DurationFilter,
    pub intensity: IntensityFilter,
    pub sort: WorkoutSort,
}

impl Default for WorkoutFilterCriteria {
    fn default() -> Self {
        Self {
            query: String::new(),
            sport: "all".to_owned(),
            category: "all".to_owned(),
            duration: DurationFilter::All,
            intensity: IntensityFilter::All,
            sort: WorkoutSort::Recent,
        }
    }
}

impl WorkoutFilterCriteria {
    pub fn is_active(&self) -> bool {
        !self.query.trim().is_empty()
            || self.sport != "all"
            || self.category != "all"
            || self.duration != DurationFilter::All
            || self.intensity != IntensityFilter::All
            || self.sort != WorkoutSort::Recent
    }

    pub fn matches_fields(
        &self,
        name: &str,
        description: &str,
        raw_category: &str,
        sport: &str,
        duration_s: u32,
        intensity_factor: f64,
    ) -> bool {
        if self.sport != "all" && !sport.eq_ignore_ascii_case(&self.sport) {
            return false;
        }
        let canon = canonical_category_group(raw_category, sport);
        if self.category != "all" && canon != self.category {
            return false;
        }
        if !self.duration.matches(duration_s) {
            return false;
        }
        if !self.intensity.matches(intensity_factor) {
            return false;
        }
        let q = self.query.trim().to_ascii_lowercase();
        if !q.is_empty() {
            let hay_match = name.to_ascii_lowercase().contains(&q)
                || description.to_ascii_lowercase().contains(&q)
                || raw_category.to_ascii_lowercase().contains(&q)
                || canon.contains(&q);
            if !hay_match {
                return false;
            }
        }
        true
    }

    pub fn matches_workout(&self, workout: &WorkoutRecord) -> bool {
        self.matches_fields(
            &workout.name,
            &workout.description,
            &workout.category,
            workout.effective_sport(),
            workout.duration_s,
            estimate_workout_if(workout),
        )
    }

    pub fn matches_template(&self, template: &CalendarTemplate) -> bool {
        let (cat, if_val) = template_category_and_if(template.id);
        let combined_name = format!("{} {}", template.name, template.name_fr);
        let combined_desc = format!("{} {}", template.subtitle, template.subtitle_fr);
        self.matches_fields(
            &combined_name,
            &combined_desc,
            cat,
            template.sport,
            template.duration_s,
            if_val,
        )
    }

    pub fn filter_and_sort_workouts(&self, list: &[WorkoutRecord]) -> Vec<WorkoutRecord> {
        let mut out: Vec<WorkoutRecord> = list
            .iter()
            .filter(|w| self.matches_workout(w))
            .cloned()
            .collect();
        match self.sort {
            WorkoutSort::Recent => {}
            WorkoutSort::DurationAsc => out.sort_by_key(|w| w.duration_s),
            WorkoutSort::DurationDesc => out.sort_by_key(|w| std::cmp::Reverse(w.duration_s)),
            WorkoutSort::TssDesc => out.sort_by(|a, b| {
                b.predicted_tss
                    .unwrap_or(0.0)
                    .partial_cmp(&a.predicted_tss.unwrap_or(0.0))
                    .unwrap_or(Ordering::Equal)
            }),
            WorkoutSort::IntensityDesc => out.sort_by(|a, b| {
                estimate_workout_if(b)
                    .partial_cmp(&estimate_workout_if(a))
                    .unwrap_or(Ordering::Equal)
            }),
            WorkoutSort::NameAsc => out.sort_by(|a, b| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            }),
        }
        out
    }
}

/// Option list for workout category/type dropdown filters.
pub const CATEGORY_FILTER_OPTIONS: [(&str, &str); 11] = [
    ("all", "filters.type_all"),
    ("recovery", "filters.cat_recovery"),
    ("endurance", "filters.cat_endurance"),
    ("tempo", "filters.cat_tempo"),
    ("sweet_spot", "filters.cat_sweet_spot"),
    ("threshold", "filters.cat_threshold"),
    ("vo2max", "filters.cat_vo2max"),
    ("anaerobic", "filters.cat_anaerobic"),
    ("sprint", "filters.cat_sprint"),
    ("strength", "filters.cat_strength"),
    ("custom", "filters.cat_custom"),
];

/// Option list for workout duration bucket filters.
pub const DURATION_FILTER_OPTIONS: [(&str, &str); 5] = [
    ("all", "filters.len_all"),
    ("short", "filters.len_short"),
    ("medium", "filters.len_medium"),
    ("long", "filters.len_long"),
    ("extralong", "filters.len_extralong"),
];

/// Option list for workout intensity bucket filters.
pub const INTENSITY_FILTER_OPTIONS: [(&str, &str); 5] = [
    ("all", "filters.int_all"),
    ("easy", "filters.int_easy"),
    ("moderate", "filters.int_moderate"),
    ("hard", "filters.int_hard"),
    ("very_hard", "filters.int_very_hard"),
];

/// Option list for workout sort selector.
pub const SORT_FILTER_OPTIONS: [(&str, &str); 6] = [
    ("recent", "filters.sort_recent"),
    ("duration_asc", "filters.sort_duration_asc"),
    ("duration_desc", "filters.sort_duration_desc"),
    ("tss_desc", "filters.sort_tss_desc"),
    ("intensity_desc", "filters.sort_intensity_desc"),
    ("name_asc", "filters.sort_name_asc"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar_templates::quick_templates;
    use paincave_core::workout::{AtomicStep, SteadyStep, WorkoutCategory, WorkoutSpec};

    fn sample_workout(
        id: &str,
        name: &str,
        sport: &str,
        category: &str,
        duration_s: u32,
        predicted_if: Option<f64>,
        predicted_tss: Option<f64>,
    ) -> WorkoutRecord {
        WorkoutRecord {
            id: id.to_owned(),
            sport: Some(sport.to_owned()),
            name: name.to_owned(),
            description: format!("{name} session"),
            category: category.to_owned(),
            spec: None,
            spec_json: None,
            duration_s,
            predicted_np: None,
            predicted_if,
            predicted_tss,
            created_by: "user".to_owned(),
            updated_at: "2026-12-01".to_owned(),
        }
    }

    #[test]
    fn filters_by_sport_category_duration_intensity_and_sorts() {
        let items = vec![
            sample_workout(
                "w1",
                "Recovery Spin",
                "cycling",
                "recovery",
                1800,
                Some(0.55),
                Some(15.0),
            ),
            sample_workout(
                "w2",
                "Threshold 4x5",
                "cycling",
                "threshold",
                2700,
                Some(0.92),
                Some(64.0),
            ),
            sample_workout(
                "w3",
                "VO2max 5x3",
                "cycling",
                "vo2max",
                3600,
                Some(1.01),
                Some(95.0),
            ),
            sample_workout(
                "w4",
                "Long Base",
                "cycling",
                "endurance",
                7200,
                Some(0.69),
                Some(98.0),
            ),
            sample_workout(
                "w5",
                "Core Routine",
                "strength",
                "core_stability",
                1800,
                None,
                Some(28.0),
            ),
        ];

        let mut criteria = WorkoutFilterCriteria::default();
        assert!(!criteria.is_active());
        assert_eq!(criteria.filter_and_sort_workouts(&items).len(), 5);

        criteria.duration = DurationFilter::Short;
        let short = criteria.filter_and_sort_workouts(&items);
        assert_eq!(short.len(), 2);
        assert_eq!(short[0].id, "w1");
        assert_eq!(short[1].id, "w5");

        criteria.duration = DurationFilter::All;
        criteria.intensity = IntensityFilter::VeryHard;
        let very_hard = criteria.filter_and_sort_workouts(&items);
        assert_eq!(very_hard.len(), 1);
        assert_eq!(very_hard[0].id, "w3");

        criteria.intensity = IntensityFilter::All;
        criteria.category = "strength".to_owned();
        let strength = criteria.filter_and_sort_workouts(&items);
        assert_eq!(strength.len(), 1);
        assert_eq!(strength[0].id, "w5");

        criteria.category = "all".to_owned();
        criteria.sort = WorkoutSort::TssDesc;
        let sorted = criteria.filter_and_sort_workouts(&items);
        assert_eq!(sorted[0].id, "w4");
        assert_eq!(sorted[1].id, "w3");
    }

    #[test]
    fn filters_quick_templates_cleanly() {
        let mut criteria = WorkoutFilterCriteria {
            category: "vo2max".to_owned(),
            ..Default::default()
        };
        let matched: Vec<_> = quick_templates()
            .iter()
            .filter(|t| criteria.matches_template(t))
            .collect();
        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0].id, "vo2max_4x3");

        criteria = WorkoutFilterCriteria {
            duration: DurationFilter::Long,
            ..Default::default()
        };
        let long: Vec<_> = quick_templates()
            .iter()
            .filter(|t| criteria.matches_template(t))
            .collect();
        assert!(long.is_empty());
    }

    #[test]
    fn cycling_builder_params_are_derived_from_existing_workout() {
        let spec = WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Seuil 3x8".to_owned(),
            description: String::new(),
            category: WorkoutCategory::Threshold,
            steps: vec![WorkoutStep::repeat(
                None,
                3,
                vec![AtomicStep::Steady(SteadyStep {
                    duration_s: 480,
                    target_ftp: Some(0.90),
                    target_watts: None,
                    label: Some("Effort".to_owned()),
                    cadence_rpm: Some(92),
                    text_cue: None,
                })],
            )],
        };
        let workout = WorkoutRecord {
            id: "workout-1".to_owned(),
            sport: Some("cycling".to_owned()),
            name: spec.name.clone(),
            duration_s: 2700,
            spec: match serde_json::to_value(AnyWorkoutSpec::Cycling(spec)) {
                Ok(spec) => Some(spec),
                Err(error) => panic!("failed to serialize workout spec: {error}"),
            },
            ..WorkoutRecord::default()
        };

        assert_eq!(derive_cycling_builder_params(&workout, 250), (45, 90, 3));
    }

    #[test]
    fn copy_name_appends_suffix_without_mutating_original() {
        let original = "Seuil 2x15";
        assert_eq!(
            copy_workout_name(original, " — copie"),
            "Seuil 2x15 — copie"
        );
        assert_eq!(original, "Seuil 2x15");
    }
}
