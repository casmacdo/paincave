import { describe, expect, it } from "vitest";

import { comingUpSessions } from "./overviewHelpers";

describe("comingUpSessions", () => {
  it("excludes completed and skipped sessions", () => {
    expect(
      comingUpSessions([
        {
          id: "planned",
          scheduled_date: "2026-12-10",
          status: "planned",
          workout_name: "Planned",
        },
        {
          id: "done",
          scheduled_date: "2026-12-09",
          status: "completed",
          workout_name: "Done",
        },
        {
          id: "skipped",
          scheduled_date: "2026-12-11",
          status: "skipped",
          workout_name: "Skipped",
        },
      ]).map((session) => session.id),
    ).toEqual(["planned"]);
  });
});
