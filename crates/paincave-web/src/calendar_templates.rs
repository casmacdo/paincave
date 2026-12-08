//! Quick-start workout templates, Monday-aligned calendar helpers, and RPE labels.

use chrono::{Datelike, Duration, NaiveDate};
use paincave_core::workout::{
    AnyWorkoutSpec, AtomicStep, RampStep, RunAtomicStep, RunAtomicStepType, RunPaceZone,
    RunWorkoutCategory, RunWorkoutSpec, RunWorkoutStep, SteadyStep, StrengthBlock,
    StrengthBlockType, StrengthExercise, StrengthMovementPattern, StrengthReps,
    StrengthWorkoutCategory, StrengthWorkoutSpec, WorkoutCategory, WorkoutSpec, WorkoutStep,
};

use crate::i18n::Locale;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalendarTemplate {
    pub id: &'static str,
    pub name: &'static str,
    pub name_fr: &'static str,
    pub sport: &'static str,
    pub subtitle: &'static str,
    pub subtitle_fr: &'static str,
    pub duration_s: u32,
    pub estimated_tss: u16,
}

impl CalendarTemplate {
    pub fn display_name(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::FrCa => self.name_fr,
            Locale::En => self.name,
        }
    }

    pub fn display_subtitle(&self, locale: Locale) -> &'static str {
        match locale {
            Locale::FrCa => self.subtitle_fr,
            Locale::En => self.subtitle,
        }
    }
}

const TEMPLATES: [CalendarTemplate; 7] = [
    CalendarTemplate {
        id: "recovery_spin",
        name: "Recovery Spin 30m",
        name_fr: "Récupération active 30m",
        sport: "cycling",
        subtitle: "30m easy @ 55% FTP",
        subtitle_fr: "30m facile @ 55% FTP",
        duration_s: 1800,
        estimated_tss: 15,
    },
    CalendarTemplate {
        id: "endurance_z2",
        name: "Endurance Base 60m",
        name_fr: "Base d'endurance 60m",
        sport: "cycling",
        subtitle: "Z2 aerobic 68% FTP",
        subtitle_fr: "Aérobie Z2 68% FTP",
        duration_s: 3600,
        estimated_tss: 45,
    },
    CalendarTemplate {
        id: "sweet_spot",
        name: "Sweet Spot 3x8m",
        name_fr: "Sweet Spot 3x8m",
        sport: "cycling",
        subtitle: "3 × 8m @ 90% FTP",
        subtitle_fr: "3 × 8m @ 90% FTP",
        duration_s: 3000,
        estimated_tss: 62,
    },
    CalendarTemplate {
        id: "threshold_2x12",
        name: "Threshold 2x12m",
        name_fr: "Seuil 2x12m",
        sport: "cycling",
        subtitle: "2 × 12m @ 100% FTP",
        subtitle_fr: "2 × 12m @ 100% FTP",
        duration_s: 3000,
        estimated_tss: 72,
    },
    CalendarTemplate {
        id: "vo2max_4x3",
        name: "VO2max 4x3m",
        name_fr: "VO2max 4x3m",
        sport: "cycling",
        subtitle: "4 × 3m @ 115% FTP",
        subtitle_fr: "4 × 3m @ 115% FTP",
        duration_s: 2400,
        estimated_tss: 64,
    },
    CalendarTemplate {
        id: "easy_run_35",
        name: "Easy Aerobic Run 35m",
        name_fr: "Course aérobie facile 35m",
        sport: "running",
        subtitle: "5m WU + 25m Z2 + 5m CD",
        subtitle_fr: "5m échauff. + 25m Z2 + 5m retour",
        duration_s: 2100,
        estimated_tss: 36,
    },
    CalendarTemplate {
        id: "strength_core",
        name: "Cyclist Strength & Core 30m",
        name_fr: "Force & gainage cycliste 30m",
        sport: "strength",
        subtitle: "Squat · RDL · Plank (3×)",
        subtitle_fr: "Squat · Soulevé · Planche (3×)",
        duration_s: 1800,
        estimated_tss: 28,
    },
];

pub fn quick_templates() -> &'static [CalendarTemplate] {
    &TEMPLATES
}

fn l(locale: Locale, fr: &str, en: &str) -> String {
    match locale {
        Locale::FrCa => fr.to_owned(),
        Locale::En => en.to_owned(),
    }
}

fn cycling_warmup(duration_s: u32, end_ftp: f64, locale: Locale) -> WorkoutStep {
    WorkoutStep::Atomic(AtomicStep::Ramp(RampStep {
        duration_s,
        start_ftp: Some(0.50),
        end_ftp: Some(end_ftp),
        start_watts: None,
        end_watts: None,
        cadence_rpm: Some(88),
        label: Some(l(locale, "Échauffement", "Warmup")),
        text_cue: None,
    }))
}

fn cycling_cooldown(duration_s: u32, start_ftp: f64, locale: Locale) -> WorkoutStep {
    WorkoutStep::Atomic(AtomicStep::Ramp(RampStep {
        duration_s,
        start_ftp: Some(start_ftp),
        end_ftp: Some(0.48),
        start_watts: None,
        end_watts: None,
        cadence_rpm: Some(85),
        label: Some(l(locale, "Retour au calme", "Cooldown")),
        text_cue: None,
    }))
}

fn steady(duration_s: u32, ftp_frac: f64, cadence: u16, label: String) -> AtomicStep {
    AtomicStep::Steady(SteadyStep {
        duration_s,
        target_ftp: Some(ftp_frac),
        target_watts: None,
        cadence_rpm: Some(cadence),
        label: Some(label),
        text_cue: None,
    })
}

pub fn build_template_spec(id: &str, locale: Locale) -> Option<AnyWorkoutSpec> {
    match id {
        "recovery_spin" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: l(locale, "Récupération active 30m", "Recovery Spin 30m"),
            description: l(
                locale,
                "Récupération active légère",
                "Light active recovery spin",
            ),
            category: WorkoutCategory::Recovery,
            steps: vec![WorkoutStep::Atomic(steady(
                1800,
                0.55,
                86,
                l(locale, "Vélocité facile", "Easy Spin"),
            ))],
        })),
        "endurance_z2" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: l(locale, "Base d'endurance 60m", "Endurance Base 60m"),
            description: l(
                locale,
                "Sortie aérobie régulière en zone 2",
                "Steady Zone 2 aerobic ride",
            ),
            category: WorkoutCategory::Endurance,
            steps: vec![
                cycling_warmup(480, 0.65, locale),
                WorkoutStep::Atomic(steady(
                    2760,
                    0.68,
                    90,
                    l(locale, "Endurance Z2", "Z2 Endurance"),
                )),
                cycling_cooldown(360, 0.65, locale),
            ],
        })),
        "sweet_spot" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "Sweet Spot 3x8m".to_owned(),
            description: l(
                locale,
                "3x8m Sweet Spot à 90 % FTP",
                "3x8m Sweet Spot @ 90% FTP",
            ),
            category: WorkoutCategory::SweetSpot,
            steps: vec![
                cycling_warmup(480, 0.70, locale),
                WorkoutStep::repeat(
                    Some(l(locale, "Bloc Sweet Spot", "Sweet Spot Set")),
                    3,
                    vec![
                        steady(480, 0.90, 92, "Sweet Spot".to_owned()),
                        steady(240, 0.55, 85, l(locale, "Récupération", "Recovery")),
                    ],
                ),
                cycling_cooldown(360, 0.60, locale),
            ],
        })),
        "threshold_2x12" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: l(locale, "Seuil 2x12m", "Threshold 2x12m"),
            description: l(
                locale,
                "Blocs au seuil FTP 2x12m",
                "2x12m FTP Threshold blocks",
            ),
            category: WorkoutCategory::Threshold,
            steps: vec![
                cycling_warmup(600, 0.75, locale),
                WorkoutStep::repeat(
                    Some(l(locale, "Série au seuil", "Threshold Set")),
                    2,
                    vec![
                        steady(720, 1.00, 94, l(locale, "Seuil", "Threshold")),
                        steady(300, 0.55, 85, l(locale, "Récupération", "Recovery")),
                    ],
                ),
                cycling_cooldown(360, 0.60, locale),
            ],
        })),
        "vo2max_4x3" => Some(AnyWorkoutSpec::Cycling(WorkoutSpec {
            schema_version: 1,
            sport: Some("cycling".to_owned()),
            name: "VO2max 4x3m".to_owned(),
            description: l(locale, "4x3m VO2max à 115 % FTP", "4x3m VO2max @ 115% FTP"),
            category: WorkoutCategory::Vo2max,
            steps: vec![
                cycling_warmup(600, 0.75, locale),
                WorkoutStep::repeat(
                    Some(l(locale, "Série VO2max", "VO2max Set")),
                    4,
                    vec![
                        steady(180, 1.15, 98, "VO2max".to_owned()),
                        steady(180, 0.50, 84, l(locale, "Récupération", "Recovery")),
                    ],
                ),
                cycling_cooldown(360, 0.60, locale),
            ],
        })),
        "easy_run_35" => Some(AnyWorkoutSpec::Running(RunWorkoutSpec {
            schema_version: 1,
            sport: "running".to_owned(),
            name: l(locale, "Course aérobie facile 35m", "Easy Aerobic Run 35m"),
            description: l(
                locale,
                "Course aérobie facile avec échauffement et retour au calme",
                "Easy aerobic run with warmup and cooldown",
            ),
            category: RunWorkoutCategory::Easy,
            steps: vec![
                RunWorkoutStep::Atomic(RunAtomicStep {
                    step_type: RunAtomicStepType::Warmup,
                    duration_s: Some(300),
                    distance_m: None,
                    pace_zone: Some(RunPaceZone::Recovery),
                    pace_range_s_per_km: None,
                    hr_zone: None,
                    hr_range_bpm: None,
                    rpe: None,
                    open_target: None,
                    label: Some(l(locale, "Échauffement facile", "Easy Warmup")),
                    text_cue: None,
                }),
                RunWorkoutStep::Atomic(RunAtomicStep {
                    step_type: RunAtomicStepType::Steady,
                    duration_s: Some(1500),
                    distance_m: None,
                    pace_zone: Some(RunPaceZone::Easy),
                    pace_range_s_per_km: None,
                    hr_zone: None,
                    hr_range_bpm: None,
                    rpe: None,
                    open_target: None,
                    label: Some(l(locale, "Base aérobie", "Aerobic Base")),
                    text_cue: None,
                }),
                RunWorkoutStep::Atomic(RunAtomicStep {
                    step_type: RunAtomicStepType::Cooldown,
                    duration_s: Some(300),
                    distance_m: None,
                    pace_zone: Some(RunPaceZone::Recovery),
                    pace_range_s_per_km: None,
                    hr_zone: None,
                    hr_range_bpm: None,
                    rpe: None,
                    open_target: None,
                    label: Some(l(locale, "Retour au calme", "Easy Cooldown")),
                    text_cue: None,
                }),
            ],
        })),
        "strength_core" => Some(AnyWorkoutSpec::Strength(StrengthWorkoutSpec {
            schema_version: 1,
            sport: "strength".to_owned(),
            name: l(
                locale,
                "Force & gainage cycliste 30m",
                "Cyclist Strength & Core 30m",
            ),
            description: l(
                locale,
                "Force fonctionnelle cycliste et stabilité du tronc",
                "Functional cycling strength & trunk stability",
            ),
            category: StrengthWorkoutCategory::CoreStability,
            estimated_duration_min: Some(30),
            blocks: vec![
                StrengthBlock {
                    label: l(locale, "Échauffement et mobilité", "Warmup & Mobility"),
                    block_type: StrengthBlockType::Warmup,
                    exercises: vec![StrengthExercise {
                        name: l(
                            locale,
                            "Étirement complet (World's Greatest)",
                            "World's Greatest Stretch",
                        ),
                        movement_pattern: StrengthMovementPattern::Mobility,
                        sets: 2,
                        reps: StrengthReps::Int(6),
                        target_rpe_or_rir: Some("RPE 5".to_owned()),
                        load_notes: Some(l(locale, "Poids du corps", "Bodyweight")),
                        rest_s: 30,
                        tempo: None,
                        notes: None,
                    }],
                },
                StrengthBlock {
                    label: l(locale, "Force et gainage", "Strength & Core"),
                    block_type: StrengthBlockType::Main,
                    exercises: vec![
                        StrengthExercise {
                            name: l(locale, "Squat gobelet", "Goblet Squat"),
                            movement_pattern: StrengthMovementPattern::Squat,
                            sets: 3,
                            reps: StrengthReps::Int(10),
                            target_rpe_or_rir: Some("RPE 7".to_owned()),
                            load_notes: None,
                            rest_s: 90,
                            tempo: None,
                            notes: None,
                        },
                        StrengthExercise {
                            name: l(locale, "Soulevé de terre roumain", "Romanian Deadlift"),
                            movement_pattern: StrengthMovementPattern::Hinge,
                            sets: 3,
                            reps: StrengthReps::Int(10),
                            target_rpe_or_rir: Some("RPE 7".to_owned()),
                            load_notes: None,
                            rest_s: 90,
                            tempo: None,
                            notes: None,
                        },
                        StrengthExercise {
                            name: l(locale, "Planche frontale", "Front Plank"),
                            movement_pattern: StrengthMovementPattern::Core,
                            sets: 3,
                            reps: StrengthReps::Text("45s".to_owned()),
                            target_rpe_or_rir: Some("RPE 7".to_owned()),
                            load_notes: Some(l(locale, "Poids du corps", "Bodyweight")),
                            rest_s: 45,
                            tempo: None,
                            notes: None,
                        },
                    ],
                },
            ],
        })),
        _ => None,
    }
}

/// Return Monday of the week containing `date`.
pub fn monday_of_week(date: NaiveDate) -> NaiveDate {
    date - Duration::days(i64::from(date.weekday().num_days_from_monday()))
}

/// Localized 7-column weekday header labels starting on Monday.
pub fn weekday_headers(locale: Locale) -> [&'static str; 7] {
    match locale {
        Locale::FrCa => ["Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim"],
        Locale::En => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"],
    }
}

/// Compact day badge for calendar cells so labels never clip in 7-column layout.
pub fn format_calendar_day_badge(day: NaiveDate, show_month: bool, locale: Locale) -> String {
    let month_idx = day.month0() as usize;
    let fr_months = [
        "jan.", "févr.", "mars", "avr.", "mai", "juin", "juill.", "août", "sept.", "oct.", "nov.",
        "déc.",
    ];
    let en_months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    if show_month || day.day() == 1 {
        match locale {
            Locale::FrCa => {
                let m = fr_months.get(month_idx).copied().unwrap_or("");
                format!("{} {m}", day.day())
            }
            Locale::En => {
                let m = en_months.get(month_idx).copied().unwrap_or("");
                format!("{m} {}", day.day())
            }
        }
    } else {
        day.day().to_string()
    }
}

/// Localized qualitative effort label for RPE 1..=10.
pub fn rpe_descriptor(rpe: u8, locale: Locale) -> &'static str {
    let pair = match rpe {
        0 => return "",
        1..=2 => ("Très facile", "Very Easy"),
        3..=4 => ("Facile / Endurance", "Easy / Aerobic"),
        5..=6 => ("Modéré / Tempo", "Moderate / Tempo"),
        7..=8 => ("Soutenu / Seuil", "Hard / Threshold"),
        9..=10 => ("Maximal", "Max Effort"),
        _ => ("", ""),
    };
    match locale {
        Locale::FrCa => pair.0,
        Locale::En => pair.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paincave_core::workout::{
        MultiSportGuardrailContext, flatten_workout, validate_any_workout_guardrails,
    };

    #[test]
    fn all_quick_templates_pass_guardrails_and_flatten() {
        let ctx = MultiSportGuardrailContext {
            ftp_watts: 250,
            ..Default::default()
        };
        for locale in [Locale::FrCa, Locale::En] {
            for tpl in quick_templates() {
                let Some(spec) = build_template_spec(tpl.id, locale) else {
                    panic!("missing template {}", tpl.id);
                };
                let guard = validate_any_workout_guardrails(&spec, &ctx);
                assert!(
                    guard.valid && guard.errors.is_empty(),
                    "template {} failed guardrails: {:?}",
                    tpl.id,
                    guard.errors
                );
                if let AnyWorkoutSpec::Cycling(ref c) = spec {
                    let Ok(flat) = flatten_workout(c, 250) else {
                        panic!("cycling template {} failed flatten", tpl.id);
                    };
                    assert!(!flat.is_empty());
                }
            }
            assert!(build_template_spec("nonexistent", locale).is_none());
        }
    }

    #[test]
    fn calendar_helpers_and_rpe_descriptors_work() {
        let Some(wed) = NaiveDate::from_ymd_opt(2026, 12, 2) else {
            panic!("valid date");
        };
        let mon = monday_of_week(wed);
        let Some(expected_mon) = NaiveDate::from_ymd_opt(2026, 11, 30) else {
            panic!("valid monday");
        };
        assert_eq!(mon, expected_mon);
        assert_eq!(format_calendar_day_badge(wed, true, Locale::En), "Dec 2");
        assert_eq!(format_calendar_day_badge(wed, false, Locale::En), "2");
        let Some(dec1) = NaiveDate::from_ymd_opt(2026, 12, 1) else {
            panic!("valid dec 1");
        };
        assert_eq!(
            format_calendar_day_badge(dec1, false, Locale::FrCa),
            "1 déc."
        );
        assert_eq!(rpe_descriptor(7, Locale::En), "Hard / Threshold");
        assert_eq!(rpe_descriptor(3, Locale::FrCa), "Facile / Endurance");
    }
}
