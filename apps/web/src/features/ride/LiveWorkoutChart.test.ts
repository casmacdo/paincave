import { describe, expect, it } from "vitest";

import {
  computeUnifiedAxisMax,
  getLiveMax,
  getPlanMax,
} from "./LiveWorkoutChart";

describe("LiveWorkoutChart unified axis", () => {
  it("uses the larger of planned and live power values", () => {
    expect(computeUnifiedAxisMax(300, 450)).toBe(450);
    expect(computeUnifiedAxisMax(520, 410)).toBe(550);
  });

  it("computes plan and live maxima independently", () => {
    expect(
      getPlanMax([
        {
          step_index: 0,
          label: "Seuil",
          start_offset_s: 0,
          duration_s: 300,
          mode: "erg",
          watts_start: 250,
          watts_end: 280,
          grade_pct: null,
          resistance_pct: null,
          cadence_rpm: null,
          text_cue: null,
          is_work_interval: true,
        },
      ]),
    ).toBe(280);
    expect(
      getLiveMax(
        [
          { t_s: 0, watts: 220, target_watts: 250, hr_bpm: null },
          { t_s: 1, watts: 490, target_watts: 280, hr_bpm: null },
        ],
        510,
      ),
    ).toBe(510);
  });
});
