import type {
  RunWorkoutSpec,
  StrengthWorkoutSpec,
} from "@paincave/contracts";

import type { AppLanguage } from "../../lib/i18n";
import type {
  CyclingCategory,
  CyclingWorkoutSpec,
} from "./workoutTree";
import {
  getQuickTemplate,
  QUICK_TEMPLATES,
  translateTemplateText,
  type QuickTemplate,
} from "./quickTemplateData";

export interface QuickTemplateOptions {
  name?: string;
  minutes?: number;
  targetPct?: number;
  intervals?: number;
}

export type QuickWorkoutSpec =
  | CyclingWorkoutSpec
  | RunWorkoutSpec
  | StrengthWorkoutSpec;

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.max(minimum, Math.min(maximum, value));
}

function buildCycling(
  template: QuickTemplate,
  name: string,
  minutes: number,
  targetPct: number,
  intervals: number,
  language?: AppLanguage,
): CyclingWorkoutSpec {
  const warmup = translateTemplateText("workouts.templates.steps.warmup", language);
  const work = translateTemplateText("workouts.templates.steps.work", language);
  const recovery = translateTemplateText("workouts.templates.steps.recovery", language);
  const cooldown = translateTemplateText("workouts.templates.steps.cooldown", language);
  const mainSet = translateTemplateText("workouts.templates.steps.main_set", language);
  const normalizedMinutes = clamp(minutes, 15, 240);
  const normalizedTarget = targetPct / 100;
  const mainSeconds = Math.max(300, (normalizedMinutes - 15) * 60);
  const category = template.category as CyclingCategory;

  const steps: CyclingWorkoutSpec["steps"] =
    intervals > 1
      ? [
          {
            type: "steady",
            duration_s: 600,
            target_ftp: 0.55,
            target_watts: null,
            cadence_rpm: 88,
            label: warmup,
            text_cue: null,
          },
          {
            type: "repeat",
            count: clamp(intervals, 2, 50),
            steps: [
              {
                type: "steady",
                duration_s: clamp(
                  template.id === "vo2max"
                    ? Math.round(mainSeconds / intervals / 2)
                    : Math.round(mainSeconds / intervals),
                  120,
                  1200,
                ),
                target_ftp: clamp(normalizedTarget, 0.4, 1.5),
                target_watts: null,
                cadence_rpm: template.id === "vo2max" ? 95 : 92,
                label: work,
                text_cue: null,
              },
              {
                type: "steady",
                duration_s: clamp(template.id === "vo2max" ? 180 : 150, 90, 300),
                target_ftp: template.id === "vo2max" ? 0.5 : 0.55,
                target_watts: null,
                cadence_rpm: 85,
                label: recovery,
                text_cue: null,
              },
            ],
          },
          {
            type: "steady",
            duration_s: 300,
            target_ftp: 0.5,
            target_watts: null,
            cadence_rpm: 84,
            label: cooldown,
            text_cue: null,
          },
        ]
      : [
          {
            type: "steady",
            duration_s: 600,
            target_ftp: 0.55,
            target_watts: null,
            cadence_rpm: 88,
            label: warmup,
            text_cue: null,
          },
          {
            type: "steady",
            duration_s: mainSeconds,
            target_ftp: clamp(normalizedTarget, 0.4, 1.5),
            target_watts: null,
            cadence_rpm: 92,
            label: mainSet,
            text_cue: null,
          },
          {
            type: "steady",
            duration_s: 300,
            target_ftp: 0.5,
            target_watts: null,
            cadence_rpm: 84,
            label: cooldown,
            text_cue: null,
          },
        ];

  return {
    schema_version: 1,
    sport: "cycling",
    name,
    description: translateTemplateText(template.descriptionKey, language),
    category,
    steps,
  };
}

function buildRunning(
  template: QuickTemplate,
  name: string,
  minutes: number,
  intervals: number,
  language?: AppLanguage,
): RunWorkoutSpec {
  const warmup = translateTemplateText("workouts.templates.steps.warmup", language);
  const work = translateTemplateText("workouts.templates.steps.work", language);
  const recovery = translateTemplateText("workouts.templates.steps.recovery", language);
  const cooldown = translateTemplateText("workouts.templates.steps.cooldown", language);
  if (template.id === "running_intervals") {
    return {
      schema_version: 1,
      sport: "running",
      name,
      description: translateTemplateText(template.descriptionKey, language),
      category: "intervals",
      steps: [
        { type: "warmup", duration_s: 600, pace_zone: "easy", rpe: 3, label: warmup, open_target: false },
        {
          type: "repeat",
          count: clamp(intervals, 2, 20),
          steps: [
            { type: "interval", duration_s: 240, pace_zone: "interval", rpe: 8, label: work, open_target: false },
            { type: "recovery", duration_s: 120, pace_zone: "easy", rpe: 3, label: recovery, open_target: false },
          ],
        },
        { type: "cooldown", duration_s: 600, pace_zone: "easy", rpe: 3, label: cooldown, open_target: false },
      ],
    };
  }
  return {
    schema_version: 1,
    sport: "running",
    name,
    description: translateTemplateText(template.descriptionKey, language),
    category: "easy",
    steps: [
      { type: "warmup", duration_s: 600, pace_zone: "easy", rpe: 3, label: warmup, open_target: false },
      { type: "steady", duration_s: Math.max(300, (clamp(minutes, 15, 240) - 20) * 60), pace_zone: "easy", rpe: 4, label: work, open_target: false },
      { type: "cooldown", duration_s: 600, pace_zone: "recovery", rpe: 2, label: cooldown, open_target: false },
    ],
  };
}

function buildStrength(
  template: QuickTemplate,
  name: string,
  language?: AppLanguage,
): StrengthWorkoutSpec {
  const warmup = translateTemplateText("workouts.templates.steps.warmup", language);
  const mainSet = translateTemplateText("workouts.templates.steps.main_set", language);
  const squat = translateTemplateText("workouts.templates.exercises.squat", language);
  const hinge = translateTemplateText("workouts.templates.exercises.hinge", language);
  const push = translateTemplateText("workouts.templates.exercises.push", language);
  const pull = translateTemplateText("workouts.templates.exercises.pull", language);
  const core = translateTemplateText("workouts.templates.exercises.core", language);
  return {
    schema_version: 1,
    sport: "strength",
    name,
    description: translateTemplateText(template.descriptionKey, language),
    category: "full_body",
    estimated_duration_min: 45,
    blocks: [
      {
        label: warmup,
        block_type: "warmup",
        exercises: [{ name: core, movement_pattern: "mobility", sets: 2, reps: 8, rest_s: 30 }],
      },
      {
        label: mainSet,
        block_type: "main",
        exercises: [
          { name: squat, movement_pattern: "squat", sets: 3, reps: 8, rest_s: 120, target_rpe_or_rir: "RPE 7" },
          { name: hinge, movement_pattern: "hinge", sets: 3, reps: 8, rest_s: 120, target_rpe_or_rir: "RPE 7" },
          { name: push, movement_pattern: "push", sets: 3, reps: 10, rest_s: 90 },
          { name: pull, movement_pattern: "pull", sets: 3, reps: 10, rest_s: 90 },
          { name: core, movement_pattern: "core", sets: 3, reps: 12, rest_s: 60 },
        ],
      },
    ],
  };
}

export function buildQuickTemplate(
  templateId: string,
  options: QuickTemplateOptions = {},
  language?: AppLanguage,
): QuickWorkoutSpec {
  const template =
    getQuickTemplate(templateId) ??
    getQuickTemplate("sweet_spot") ??
    QUICK_TEMPLATES[0];
  if (!template) throw new Error("workouts.validation.import_format");
  const name =
    options.name?.trim() ||
    translateTemplateText(template.defaultNameKey, language);
  const minutes = options.minutes ?? template.defaultMinutes;
  const targetPct = options.targetPct ?? template.defaultTargetPct;
  const intervals = options.intervals ?? template.defaultIntervals;
  if (template.sport === "running") {
    return buildRunning(template, name, minutes, intervals, language);
  }
  if (template.sport === "strength") {
    return buildStrength(template, name, language);
  }
  return buildCycling(template, name, minutes, targetPct, intervals, language);
}

export const buildQuickSpec = buildQuickTemplate;
