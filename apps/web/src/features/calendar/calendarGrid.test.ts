import { describe, expect, it } from "vitest";

import { localTodayIso } from "../../lib/dates";
import {
  getWeekDates,
  isLocalToday,
  shiftWeek,
  startOfLocalWeek,
} from "./calendarGrid";

describe("calendarGrid", () => {
  it("builds a Monday-to-Sunday week in local dates", () => {
    expect(getWeekDates("2026-12-09")).toEqual([
      "2026-12-07",
      "2026-12-08",
      "2026-12-09",
      "2026-12-10",
      "2026-12-11",
      "2026-12-12",
      "2026-12-13",
    ]);
  });

  it("uses local-timezone today and shifts complete weeks", () => {
    const now = new Date(2026, 11, 9, 23, 30);
    expect(localTodayIso(now)).toBe("2026-12-09");
    expect(isLocalToday("2026-12-09", now)).toBe(true);
    expect(isLocalToday("2026-12-10", now)).toBe(false);
    expect(shiftWeek("2026-12-09", -1)).toBe("2026-12-02");
  });

  it("handles Sunday as the final day of the local week", () => {
    const monday = startOfLocalWeek("2026-12-13");
    expect(localTodayIso(monday)).toBe("2026-12-07");
  });
});
