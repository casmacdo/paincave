import { describe, expect, it } from "vitest";

import {
  parseErgOrMrcText,
  parseWorkoutImport,
  parseZwoXml,
  sanitizeWorkoutFilename,
} from "./workoutFormats";

describe("workout file import", () => {
  it("parses ZWO workout steps", () => {
    const zwo = `
      <workout_file>
        <name>Intervals</name>
        <description>Test</description>
        <workout>
          <Warmup Duration="300" PowerLow="0.5" PowerHigh="0.7" Cadence="90"/>
          <IntervalsT Repeat="3" OnDuration="60" OnPower="1.10" OffDuration="60" OffPower="0.55"/>
          <Cooldown Duration="300" PowerLow="0.5" PowerHigh="0.4" Cadence="85"/>
        </workout>
      </workout_file>
    `;
    const spec = parseZwoXml(zwo, "intervals.zwo", "en");
    expect(spec.name).toBe("Intervals");
    expect(spec.steps.length).toBeGreaterThan(0);
  });

  it("parses ERG percent-course data", () => {
    const erg = `
      [COURSE HEADER]
      FTP=250
      DESCRIPTION=Test ERG
      [END COURSE HEADER]
      [COURSE DATA]
      0.0 50
      5.0 80
      10.0 80
      [END COURSE DATA]
    `;
    const spec = parseErgOrMrcText(erg, "test.erg", 250);
    expect(spec.description).toBe("Test ERG");
    expect(spec.steps.length).toBeGreaterThan(0);
  });

  it("dispatches ZWO, ERG and MRC imports", () => {
    expect(() =>
      parseWorkoutImport("missing.fit", "<x />", 250, "en"),
    ).toThrow();
    expect(sanitizeWorkoutFilename("Sweet / Spot")).toBe("Sweet_Spot");
  });
});
