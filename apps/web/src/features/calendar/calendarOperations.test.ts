import { describe, expect, it, vi } from "vitest";

import type { CalendarSession } from "./calendarApi";
import { executeCalendarDrop } from "./calendarOperations";

const source: CalendarSession = {
  id: "source",
  scheduled_date: "2026-12-08",
  workout_id: "workout",
  workout_name: "Source",
  workout_sport: "cycling",
};

const target: CalendarSession = {
  id: "target",
  scheduled_date: "2026-12-09",
  workout_id: "target-workout",
  workout_name: "Target",
  workout_sport: "cycling",
};

describe("executeCalendarDrop", () => {
  it("refreshes and invalidates after a partial two-step swap failure", async () => {
    const invalidate = vi.fn();
    const refresh = vi.fn();
    const swapSessions = vi.fn(async () => {
      throw new Error("second patch failed");
    });

    await expect(
      executeCalendarDrop({
        source,
        targetDate: target.scheduled_date,
        copy: false,
        targetSession: target,
        moveSession: vi.fn(),
        copySession: vi.fn(),
        swapSessions,
        invalidate,
        refresh,
      }),
    ).rejects.toThrow("second patch failed");

    expect(swapSessions).toHaveBeenCalledWith(source, target);
    expect(invalidate).toHaveBeenCalledTimes(1);
    expect(refresh).toHaveBeenCalledTimes(1);
  });

  it("moves cleanly and refreshes the calendar", async () => {
    const refresh = vi.fn();
    const moveSession = vi.fn(async () => ({
      session: { ...source, scheduled_date: "2026-12-10" },
    }));

    await expect(
      executeCalendarDrop({
        source,
        targetDate: "2026-12-10",
        copy: false,
        moveSession,
        copySession: vi.fn(),
        swapSessions: vi.fn(),
        refresh,
      }),
    ).resolves.toBe("move");

    expect(moveSession).toHaveBeenCalledWith("source", "2026-12-10");
    expect(refresh).toHaveBeenCalledTimes(1);
  });

  it("copies a session and refreshes the calendar", async () => {
    const refresh = vi.fn();
    const copySession = vi.fn(async (payload) => ({
      session: {
        ...source,
        id: "copy",
        scheduled_date: payload.scheduled_date,
      },
    }));

    await expect(
      executeCalendarDrop({
        source,
        targetDate: "2026-12-11",
        copy: true,
        targetSession: target,
        moveSession: vi.fn(),
        copySession,
        swapSessions: vi.fn(),
        refresh,
      }),
    ).resolves.toBe("copy");

    expect(copySession).toHaveBeenCalledWith(
      expect.objectContaining({
        workout_id: "workout",
        scheduled_date: "2026-12-11",
        replace_existing: true,
      }),
    );
    expect(refresh).toHaveBeenCalledTimes(1);
  });
});
