import { describe, expect, it } from "vitest";

import {
  applyIntervalEditDraft,
  cloneCyclingWorkoutSpec,
  getIntervalAtomicStep,
  removeStepAtPath,
  updateStepAtPath,
  validateCyclingSpec,
  type CyclingWorkoutSpec,
} from "./workoutTree";

const spec: CyclingWorkoutSpec = {
  schema_version: 1,
  sport: "cycling",
  name: "Test",
  description: "",
  category: "custom",
  steps: [
    {
      type: "repeat",
      count: 2,
      steps: [
        {
          type: "steady",
          duration_s: 300,
          target_ftp: 0.85,
          target_watts: null,
          label: "Work",
          cadence_rpm: 90,
          text_cue: null,
        },
      ],
    },
  ],
};

describe("workout tree edits", () => {
  it("updates a repeated inner step immutably", () => {
    const original = cloneCyclingWorkoutSpec(spec);
    const step = getIntervalAtomicStep(original, {
      topIndex: 0,
      repeatInnerIndex: 0,
      repeatRepIndex: 1,
    });
    expect(step?.type).toBe("steady");
    if (!step || step.type !== "steady") return;

    const updated = updateStepAtPath(
      original,
      { topIndex: 0, repeatInnerIndex: 0, repeatRepIndex: 1 },
      { ...step, duration_s: 600 },
    );

    expect(updated).not.toBe(original);
    const originalRepeat = original.steps[0];
    const updatedRepeat = updated.steps[0];
    expect(originalRepeat?.type).toBe("repeat");
    if (originalRepeat?.type === "repeat" && updatedRepeat?.type === "repeat") {
      expect(updatedRepeat.steps[0]?.duration_s).toBe(600);
      expect(originalRepeat.steps[0]?.duration_s).toBe(300);
    }
  });

  it("removes a repeated inner step or the whole repeat", () => {
    const removedInner = removeStepAtPath(spec, {
      topIndex: 0,
      repeatInnerIndex: 0,
      repeatRepIndex: 0,
    });
    expect(removedInner.steps).toHaveLength(0);
  });

  it("applies and validates interval drafts", () => {
    const result = applyIntervalEditDraft(
      spec,
      { topIndex: 0, repeatInnerIndex: 0, repeatRepIndex: 0 },
      {
        duration_s: 600,
        target_mode: "steady_ftp",
        start_pct: 90,
        end_pct: 0,
        start_watts: 225,
        end_watts: 0,
        grade_pct: 0,
        resistance_pct: 20,
        cadence_rpm: 92,
        label: "Effort",
      },
    );
    expect(result.ok).toBe(true);
    expect(validateCyclingSpec(result.spec)).toEqual([]);
  });
});
