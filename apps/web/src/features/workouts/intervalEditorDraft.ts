import type {
  CyclingAtomicStep,
  CyclingWorkoutSpec,
  IntervalEditorPath,
  ValidationKey,
} from "./workoutTree";

export type IntervalTargetMode =
  | "steady_ftp"
  | "steady_watts"
  | "ramp_ftp"
  | "ramp_watts"
  | "slope"
  | "free_ride";

export interface IntervalEditDraft {
  duration_s: number;
  target_mode: IntervalTargetMode;
  start_pct: number;
  end_pct: number;
  start_watts: number;
  end_watts: number;
  grade_pct: number;
  resistance_pct: number;
  cadence_rpm: number | null;
  label: string;
}

export interface IntervalApplyResult {
  ok: boolean;
  spec: CyclingWorkoutSpec;
  path: IntervalEditorPath;
  errorKey?: ValidationKey;
}

function normalizedPath(path: IntervalEditorPath): {
  topIndex: number;
  repeatInnerIndex: number | null;
} {
  return {
    topIndex: path.topIndex ?? path.top_index ?? 0,
    repeatInnerIndex:
      path.repeatInnerIndex ?? path.repeat_inner_index ?? null,
  };
}

function cloneSpec(spec: CyclingWorkoutSpec): CyclingWorkoutSpec {
  return {
    ...spec,
    steps: spec.steps.map((step) =>
      step.type === "repeat"
        ? { ...step, steps: step.steps.map((inner) => ({ ...inner })) }
        : { ...step },
    ),
  };
}

function getAtomic(
  spec: CyclingWorkoutSpec,
  path: IntervalEditorPath,
): CyclingAtomicStep | null {
  const normalized = normalizedPath(path);
  const step = spec.steps[normalized.topIndex];
  if (!step) return null;
  if (step.type !== "repeat") {
    return normalized.repeatInnerIndex === null ? step : null;
  }
  if (normalized.repeatInnerIndex === null) return null;
  return step.steps[normalized.repeatInnerIndex] ?? null;
}

function updateAtomic(
  spec: CyclingWorkoutSpec,
  path: IntervalEditorPath,
  next: CyclingAtomicStep,
): CyclingWorkoutSpec {
  const clone = cloneSpec(spec);
  const normalized = normalizedPath(path);
  const step = clone.steps[normalized.topIndex];
  if (!step) return clone;
  if (step.type === "repeat") {
    if (normalized.repeatInnerIndex !== null) {
      step.steps[normalized.repeatInnerIndex] = { ...next };
    }
  } else {
    clone.steps[normalized.topIndex] = { ...next };
  }
  return clone;
}

export function draftFromAtomicStep(
  atomic: CyclingAtomicStep,
  ftpWatts = 250,
): IntervalEditDraft {
  const ftp = ftpWatts > 0 ? ftpWatts : 250;
  if (atomic.type === "steady") {
    const wattsMode =
      atomic.target_watts !== null &&
      atomic.target_watts !== undefined;
    const ftpRatio = atomic.target_ftp ?? 1;
    return {
      duration_s: atomic.duration_s,
      target_mode: wattsMode ? "steady_watts" : "steady_ftp",
      start_pct: Math.round(ftpRatio * 100),
      end_pct: 0,
      start_watts:
        atomic.target_watts ?? Math.round(ftpRatio * ftp),
      end_watts: 0,
      grade_pct: 0,
      resistance_pct: 20,
      cadence_rpm: atomic.cadence_rpm ?? null,
      label: atomic.label ?? "",
    };
  }
  if (atomic.type === "ramp") {
    const wattsMode =
      atomic.start_watts !== null &&
      atomic.start_watts !== undefined &&
      atomic.end_watts !== null &&
      atomic.end_watts !== undefined;
    return {
      duration_s: atomic.duration_s,
      target_mode: wattsMode ? "ramp_watts" : "ramp_ftp",
      start_pct: Math.round((atomic.start_ftp ?? 1) * 100),
      end_pct: Math.round((atomic.end_ftp ?? 1) * 100),
      start_watts:
        atomic.start_watts ?? Math.round((atomic.start_ftp ?? 1) * ftp),
      end_watts:
        atomic.end_watts ?? Math.round((atomic.end_ftp ?? 1) * ftp),
      grade_pct: 0,
      resistance_pct: 20,
      cadence_rpm: atomic.cadence_rpm ?? null,
      label: atomic.label ?? "",
    };
  }
  if (atomic.type === "slope") {
    return {
      duration_s: atomic.duration_s,
      target_mode: "slope",
      start_pct: 0,
      end_pct: 0,
      start_watts: 0,
      end_watts: 0,
      grade_pct: atomic.grade_pct,
      resistance_pct: 20,
      cadence_rpm: atomic.cadence_rpm ?? null,
      label: atomic.label ?? "",
    };
  }
  return {
    duration_s: atomic.duration_s,
    target_mode: "free_ride",
    start_pct: 0,
    end_pct: 0,
    start_watts: 0,
    end_watts: 0,
    grade_pct: 0,
    resistance_pct: atomic.resistance_pct ?? 20,
    cadence_rpm: atomic.cadence_rpm ?? null,
    label: atomic.label ?? "",
  };
}

export function applyIntervalEditDraft(
  spec: CyclingWorkoutSpec,
  path: IntervalEditorPath,
  draft: IntervalEditDraft,
): IntervalApplyResult {
  const atomic = getAtomic(spec, path);
  if (!atomic) {
    return {
      ok: false,
      spec,
      path,
      errorKey: "workouts.validation.import_format",
    };
  }
  if (
    !Number.isFinite(draft.duration_s) ||
    draft.duration_s < 5 ||
    draft.duration_s > 14400
  ) {
    return {
      ok: false,
      spec,
      path,
      errorKey: "workouts.validation.invalid_duration",
    };
  }
  if (
    draft.cadence_rpm !== null &&
    (!Number.isInteger(draft.cadence_rpm) ||
      draft.cadence_rpm < 40 ||
      draft.cadence_rpm > 140)
  ) {
    return {
      ok: false,
      spec,
      path,
      errorKey: "workouts.validation.invalid_cadence",
    };
  }
  const label = draft.label.trim() ? draft.label.trim() : null;
  let updated: CyclingAtomicStep;

  if (atomic.type === "steady") {
    if (
      draft.target_mode !== "steady_ftp" &&
      draft.target_mode !== "steady_watts"
    ) {
      return {
        ok: false,
        spec,
        path,
        errorKey: "workouts.validation.invalid_target",
      };
    }
    if (
      draft.target_mode === "steady_ftp" &&
      (draft.start_pct < 1 || draft.start_pct > 300)
    ) {
      return {
        ok: false,
        spec,
        path,
        errorKey: "workouts.validation.ftp_range",
      };
    }
    if (
      draft.target_mode === "steady_watts" &&
      (draft.start_watts < 1 || draft.start_watts > 2500)
    ) {
      return {
        ok: false,
        spec,
        path,
        errorKey: "workouts.validation.watts_range",
      };
    }
    updated = {
      ...atomic,
      duration_s: draft.duration_s,
      target_ftp:
        draft.target_mode === "steady_ftp"
          ? draft.start_pct / 100
          : null,
      target_watts:
        draft.target_mode === "steady_watts"
          ? draft.start_watts
          : null,
      cadence_rpm: draft.cadence_rpm,
      label,
    };
  } else if (atomic.type === "ramp") {
    if (
      draft.target_mode !== "ramp_ftp" &&
      draft.target_mode !== "ramp_watts"
    ) {
      return {
        ok: false,
        spec,
        path,
        errorKey: "workouts.validation.invalid_target",
      };
    }
    if (
      draft.target_mode === "ramp_ftp" &&
      (draft.start_pct < 1 ||
        draft.start_pct > 300 ||
        draft.end_pct < 1 ||
        draft.end_pct > 300)
    ) {
      return {
        ok: false,
        spec,
        path,
        errorKey: "workouts.validation.ramp_range",
      };
    }
    if (
      draft.target_mode === "ramp_watts" &&
      (draft.start_watts < 1 ||
        draft.start_watts > 2500 ||
        draft.end_watts < 1 ||
        draft.end_watts > 2500)
    ) {
      return {
        ok: false,
        spec,
        path,
        errorKey: "workouts.validation.ramp_watts_range",
      };
    }
    updated =
      draft.target_mode === "ramp_ftp"
        ? {
            ...atomic,
            duration_s: draft.duration_s,
            start_ftp: draft.start_pct / 100,
            end_ftp: draft.end_pct / 100,
            start_watts: null,
            end_watts: null,
            cadence_rpm: draft.cadence_rpm,
            label,
          }
        : {
            ...atomic,
            duration_s: draft.duration_s,
            start_ftp: null,
            end_ftp: null,
            start_watts: draft.start_watts,
            end_watts: draft.end_watts,
            cadence_rpm: draft.cadence_rpm,
            label,
          };
  } else if (atomic.type === "slope") {
    if (
      draft.grade_pct < -10 ||
      draft.grade_pct > 20 ||
      !Number.isFinite(draft.grade_pct)
    ) {
      return {
        ok: false,
        spec,
        path,
        errorKey: "workouts.validation.grade_range",
      };
    }
    updated = {
      ...atomic,
      duration_s: draft.duration_s,
      grade_pct: draft.grade_pct,
      cadence_rpm: draft.cadence_rpm,
      label,
    };
  } else {
    if (
      draft.resistance_pct < 0 ||
      draft.resistance_pct > 100 ||
      !Number.isFinite(draft.resistance_pct)
    ) {
      return {
        ok: false,
        spec,
        path,
        errorKey: "workouts.validation.resistance_range",
      };
    }
    updated = {
      ...atomic,
      duration_s: draft.duration_s,
      resistance_pct: draft.resistance_pct,
      cadence_rpm: draft.cadence_rpm,
      label,
    };
  }
  return {
    ok: true,
    spec: updateAtomic(spec, path, updated),
    path,
  };
}

export const applyIntervalEdit = applyIntervalEditDraft;
