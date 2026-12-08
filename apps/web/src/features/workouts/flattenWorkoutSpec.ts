import type { FlattenedStep } from "@paincave/contracts";

import {
  isCyclingWorkoutSpec,
  type CyclingAtomicStep,
  type CyclingWorkoutSpec,
  type IntervalEditorPath,
} from "./workoutTree";

export interface FlattenedStepWithPath {
  flatIndex: number;
  path: IntervalEditorPath;
  step: FlattenedStep;
}

function toFlattenedStep(
  atomic: CyclingAtomicStep,
  stepIndex: number,
  startOffsetS: number,
  ftpWatts: number,
): FlattenedStep {
  const duration_s = Math.max(1, Math.round(atomic.duration_s));
  const label = atomic.label?.trim() || "";
  const base = {
    step_index: stepIndex,
    label,
    start_offset_s: startOffsetS,
    duration_s,
    watts_start: null as number | null,
    watts_end: null as number | null,
    grade_pct: null as number | null,
    resistance_pct: null as number | null,
    cadence_rpm: atomic.cadence_rpm ?? null,
    text_cue: atomic.text_cue ?? null,
    is_work_interval: false,
  };

  if (atomic.type === "steady") {
    const watts =
      typeof atomic.target_watts === "number" && Number.isFinite(atomic.target_watts)
        ? Math.round(atomic.target_watts)
        : Math.round((atomic.target_ftp ?? 0.65) * ftpWatts);
    return {
      ...base,
      mode: "erg",
      watts_start: watts,
      watts_end: watts,
      is_work_interval: watts >= ftpWatts * 0.85,
    };
  }

  if (atomic.type === "ramp") {
    const startW =
      typeof atomic.start_watts === "number" && Number.isFinite(atomic.start_watts)
        ? Math.round(atomic.start_watts)
        : Math.round((atomic.start_ftp ?? 0.5) * ftpWatts);
    const endW =
      typeof atomic.end_watts === "number" && Number.isFinite(atomic.end_watts)
        ? Math.round(atomic.end_watts)
        : Math.round((atomic.end_ftp ?? 0.75) * ftpWatts);
    return {
      ...base,
      mode: "erg",
      watts_start: startW,
      watts_end: endW,
      is_work_interval: Math.max(startW, endW) >= ftpWatts * 0.85,
    };
  }

  if (atomic.type === "slope") {
    return {
      ...base,
      mode: "slope",
      grade_pct: atomic.grade_pct,
    };
  }

  return {
    ...base,
    mode: "resistance",
    resistance_pct: atomic.resistance_pct ?? 20,
  };
}

export function flattenCyclingSpecWithPaths(
  spec: CyclingWorkoutSpec,
  ftpWatts = 250,
): FlattenedStepWithPath[] {
  const safeFtp = Number.isFinite(ftpWatts) && ftpWatts > 0 ? ftpWatts : 250;
  const result: FlattenedStepWithPath[] = [];
  let offset = 0;

  spec.steps.forEach((step, topIndex) => {
    if (step.type === "repeat") {
      const count = Math.max(1, Math.min(50, Math.round(step.count)));
      for (let repIndex = 0; repIndex < count; repIndex += 1) {
        step.steps.forEach((inner, innerIndex) => {
          const flattened = toFlattenedStep(inner, result.length, offset, safeFtp);
          offset += flattened.duration_s;
          result.push({
            flatIndex: result.length,
            path: {
              topIndex,
              repeatInnerIndex: innerIndex,
              repeatRepIndex: repIndex,
            },
            step: flattened,
          });
        });
      }
      return;
    }

    const flattened = toFlattenedStep(step, result.length, offset, safeFtp);
    offset += flattened.duration_s;
    result.push({
      flatIndex: result.length,
      path: { topIndex },
      step: flattened,
    });
  });

  return result;
}

export function flattenCyclingSpec(
  spec: unknown,
  ftpWatts = 250,
): FlattenedStep[] {
  if (!isCyclingWorkoutSpec(spec)) return [];
  return flattenCyclingSpecWithPaths(spec, ftpWatts).map((item) => item.step);
}
