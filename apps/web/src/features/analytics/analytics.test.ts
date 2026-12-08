import { describe, expect, it } from "vitest";

import {
  buildUnionMmpData,
  isHrOnlyRide,
  isTimeseriesResponseCurrent,
  unionMmpDurations,
} from "./chartHelpers";

describe("analytics chart guards", () => {
  it("unions 42d and 90d MMP durations without duplicates", () => {
    expect(
      unionMmpDurations(
        [
          { duration_s: 60, watts: 300 },
          { duration_s: 300, watts: 280 },
        ],
        [
          { duration_s: 300, watts: 275 },
          { duration_s: 1200, watts: 220 },
        ],
      ),
    ).toEqual([60, 300, 1200]);

    expect(
      buildUnionMmpData(
        [{ duration_s: 60, watts: 300 }],
        [{ duration_s: 300, watts: 275 }],
      ),
    ).toEqual({
      durations: [60, 300],
      watts42d: [300, null],
      watts90d: [null, 275],
    });
  });

  it("treats running and power-less rides as HR-only", () => {
    expect(
      isHrOnlyRide("running", [
        { t_s: 0, watts: 200, hr_bpm: 145 },
      ]),
    ).toBe(true);
    expect(
      isHrOnlyRide("cycling", [{ t_s: 0, hr_bpm: 145 }]),
    ).toBe(true);
    expect(
      isHrOnlyRide("cycling", [
        { t_s: 0, watts: 200, hr_bpm: 145 },
      ]),
    ).toBe(false);
  });

  it("rejects stale ride and bucket responses", () => {
    expect(
      isTimeseriesResponseCurrent(
        {
          ride_uuid: "ride-a",
          bucket_seconds: 15,
          points: [],
        },
        "ride-a",
        15,
      ),
    ).toBe(true);
    expect(
      isTimeseriesResponseCurrent(
        {
          ride_uuid: "ride-a",
          bucket_seconds: 30,
          points: [],
        },
        "ride-a",
        15,
      ),
    ).toBe(false);
    expect(
      isTimeseriesResponseCurrent(
        {
          ride_uuid: "ride-b",
          bucket_seconds: 15,
          points: [],
        },
        "ride-a",
        15,
      ),
    ).toBe(false);
  });
});
