export type CyclingCategory =
  | "recovery"
  | "endurance"
  | "tempo"
  | "sweet_spot"
  | "threshold"
  | "vo2max"
  | "anaerobic"
  | "sprint"
  | "test"
  | "custom";

export interface SteadyStep {
  type: "steady";
  duration_s: number;
  target_ftp?: number | null;
  target_watts?: number | null;
  label?: string | null;
  cadence_rpm?: number | null;
  text_cue?: string | null;
}

export interface RampStep {
  type: "ramp";
  duration_s: number;
  start_ftp?: number | null;
  end_ftp?: number | null;
  start_watts?: number | null;
  end_watts?: number | null;
  label?: string | null;
  cadence_rpm?: number | null;
  text_cue?: string | null;
}

export interface SlopeStep {
  type: "slope";
  duration_s: number;
  grade_pct: number;
  label?: string | null;
  cadence_rpm?: number | null;
  text_cue?: string | null;
}

export interface FreeRideStep {
  type: "free_ride";
  duration_s: number;
  resistance_pct?: number | null;
  label?: string | null;
  cadence_rpm?: number | null;
  text_cue?: string | null;
}

export type CyclingAtomicStep =
  | SteadyStep
  | RampStep
  | SlopeStep
  | FreeRideStep;

export interface RepeatStep {
  type: "repeat";
  label?: string | null;
  count: number;
  steps: CyclingAtomicStep[];
}

export type CyclingWorkoutStep = CyclingAtomicStep | RepeatStep;

export interface CyclingWorkoutSpec {
  schema_version: number;
  sport?: string | null;
  name: string;
  description: string;
  category: CyclingCategory;
  steps: CyclingWorkoutStep[];
}

export interface IntervalEditorPath {
  topIndex?: number;
  top_index?: number;
  repeatInnerIndex?: number | null;
  repeat_inner_index?: number | null;
  repeatRepIndex?: number | null;
  repeat_rep_index?: number | null;
}

export interface IntervalEditorItem {
  path: IntervalEditorPath;
  flatIndex: number;
  step: CyclingAtomicStep;
}

export type ValidationKey =
  | "workouts.validation.name_required"
  | "workouts.validation.name_too_long"
  | "workouts.validation.description_too_long"
  | "workouts.validation.no_steps"
  | "workouts.validation.step_limit"
  | "workouts.validation.invalid_duration"
  | "workouts.validation.invalid_target"
  | "workouts.validation.invalid_cadence"
  | "workouts.validation.ftp_range"
  | "workouts.validation.ramp_range"
  | "workouts.validation.watts_range"
  | "workouts.validation.ramp_watts_range"
  | "workouts.validation.grade_range"
  | "workouts.validation.resistance_range"
  | "workouts.validation.import_format";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isAtomicStep(value: unknown): value is CyclingAtomicStep {
  if (!isRecord(value) || typeof value.type !== "string") return false;
  if (
    typeof value.duration_s !== "number" ||
    !Number.isFinite(value.duration_s)
  ) return false;
  return (
    value.type === "steady" ||
    value.type === "ramp" ||
    value.type === "slope" ||
    value.type === "free_ride"
  );
}

export function isCyclingWorkoutSpec(
  value: unknown,
): value is CyclingWorkoutSpec {
  if (!isRecord(value)) return false;
  if (typeof value.name !== "string" || !Array.isArray(value.steps)) {
    return false;
  }
  return value.steps.every((step) => {
    if (!isRecord(step) || typeof step.type !== "string") return false;
    if (step.type === "repeat") {
      return (
        typeof step.count === "number" &&
        Array.isArray(step.steps) &&
        step.steps.every(isAtomicStep)
      );
    }
    return isAtomicStep(step);
  });
}

export function normalizeIntervalPath(path: IntervalEditorPath): {
  topIndex: number;
  repeatInnerIndex: number | null;
  repeatRepIndex: number | null;
} {
  return {
    topIndex: path.topIndex ?? path.top_index ?? 0,
    repeatInnerIndex:
      path.repeatInnerIndex ?? path.repeat_inner_index ?? null,
    repeatRepIndex:
      path.repeatRepIndex ?? path.repeat_rep_index ?? null,
  };
}

export function intervalPathKey(path: IntervalEditorPath): string {
  const normalized = normalizeIntervalPath(path);
  return [
    normalized.topIndex,
    normalized.repeatInnerIndex ?? "none",
    normalized.repeatRepIndex ?? "none",
  ].join(":");
}

export function cloneCyclingWorkoutSpec(
  spec: CyclingWorkoutSpec,
): CyclingWorkoutSpec {
  return {
    ...spec,
    steps: spec.steps.map((step) =>
      step.type === "repeat"
        ? { ...step, steps: step.steps.map((inner) => ({ ...inner })) }
        : { ...step },
    ),
  };
}

export function getIntervalAtomicStep(
  spec: CyclingWorkoutSpec,
  path: IntervalEditorPath,
): CyclingAtomicStep | null {
  const normalized = normalizeIntervalPath(path);
  const step = spec.steps[normalized.topIndex];
  if (!step) return null;
  if (step.type !== "repeat") {
    return normalized.repeatInnerIndex === null ? step : null;
  }
  if (normalized.repeatInnerIndex === null) return null;
  return step.steps[normalized.repeatInnerIndex] ?? null;
}

export function getIntervalEditorItems(
  spec: CyclingWorkoutSpec,
): IntervalEditorItem[] {
  const items: IntervalEditorItem[] = [];
  let flatIndex = 0;
  spec.steps.forEach((step, topIndex) => {
    if (step.type !== "repeat") {
      items.push({
        path: { topIndex, repeatInnerIndex: null, repeatRepIndex: null },
        flatIndex,
        step,
      });
      flatIndex += 1;
      return;
    }
    for (let repIndex = 0; repIndex < step.count; repIndex += 1) {
      step.steps.forEach((inner, innerIndex) => {
        items.push({
          path: {
            topIndex,
            repeatInnerIndex: innerIndex,
            repeatRepIndex: repIndex,
          },
          flatIndex,
          step: inner,
        });
        flatIndex += 1;
      });
    }
  });
  return items;
}

export function intervalEditorItems(
  spec: CyclingWorkoutSpec,
  ftpWatts?: number,
): IntervalEditorItem[] {
  void ftpWatts;
  return getIntervalEditorItems(spec);
}

export function updateStepAtPath(
  spec: CyclingWorkoutSpec,
  path: IntervalEditorPath,
  nextStep: CyclingAtomicStep,
): CyclingWorkoutSpec {
  const normalized = normalizeIntervalPath(path);
  const next = cloneCyclingWorkoutSpec(spec);
  const step = next.steps[normalized.topIndex];
  if (!step) return next;
  if (step.type === "repeat") {
    if (normalized.repeatInnerIndex === null) return next;
    step.steps[normalized.repeatInnerIndex] = { ...nextStep };
  } else {
    next.steps[normalized.topIndex] = { ...nextStep };
  }
  return next;
}

export function removeStepAtPath(
  spec: CyclingWorkoutSpec,
  path: IntervalEditorPath,
): CyclingWorkoutSpec {
  const normalized = normalizeIntervalPath(path);
  const next = cloneCyclingWorkoutSpec(spec);
  const step = next.steps[normalized.topIndex];
  if (!step) return next;
  if (step.type === "repeat" && normalized.repeatInnerIndex !== null) {
    step.steps.splice(normalized.repeatInnerIndex, 1);
    if (step.steps.length === 0) next.steps.splice(normalized.topIndex, 1);
  } else {
    next.steps.splice(normalized.topIndex, 1);
  }
  return next;
}

export function addSteadyStep(
  spec: CyclingWorkoutSpec,
  step: SteadyStep,
  index?: number,
): CyclingWorkoutSpec {
  const next = cloneCyclingWorkoutSpec(spec);
  const insertion =
    index === undefined
      ? next.steps.length
      : Math.max(0, Math.min(index, next.steps.length));
  next.steps.splice(insertion, 0, { ...step });
  return next;
}

export function validateCyclingSpec(
  spec: CyclingWorkoutSpec,
): ValidationKey[] {
  const errors: ValidationKey[] = [];
  if (spec.name.trim().length === 0) {
    errors.push("workouts.validation.name_required");
  }
  if (spec.name.length > 120) {
    errors.push("workouts.validation.name_too_long");
  }
  if (spec.description.length > 1000) {
    errors.push("workouts.validation.description_too_long");
  }
  if (spec.steps.length === 0) {
    errors.push("workouts.validation.no_steps");
  }
  if (spec.steps.length > 100) {
    errors.push("workouts.validation.step_limit");
  }
  return errors;
}

export * from "./intervalEditorDraft";
