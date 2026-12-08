import { fireEvent, render, screen } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { describe, expect, it, vi } from "vitest";

import i18next from "../../lib/i18n";
import { IntervalEditor } from "./IntervalEditor";
import type { CyclingWorkoutSpec } from "./workoutTree";

const spec: CyclingWorkoutSpec = {
  schema_version: 1,
  sport: "cycling",
  name: "Focus Test",
  description: "",
  category: "custom",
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
};

describe("IntervalEditor focus", () => {
  it("keeps the same controlled input focused across keystrokes", () => {
    const onChange = vi.fn();
    render(
      <I18nextProvider i18n={i18next}>
        <IntervalEditor
          spec={spec}
          path={{ topIndex: 0 }}
          ftpWatts={250}
          onChange={onChange}
        />
      </I18nextProvider>,
    );

    const duration =
      screen.getByLabelText("Durée (secondes)");
    duration.focus();
    fireEvent.change(duration, { target: { value: "600" } });
    expect(duration).toHaveFocus();
    fireEvent.change(duration, { target: { value: "60" } });
    expect(duration).toHaveFocus();
    fireEvent.change(duration, { target: { value: "600" } });
    expect(duration).toHaveFocus();
  });
});
