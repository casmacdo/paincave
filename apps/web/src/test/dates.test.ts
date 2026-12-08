import { describe, expect, it } from "vitest";

import { localTodayIso, sanitizeReturnTo } from "../lib/dates";

describe("localTodayIso", () => {
  it("uses the Date instance's local calendar fields", () => {
    const date = new Date(2026, 11, 8, 23, 59, 59);
    expect(localTodayIso(date)).toBe("2026-12-08");
  });
});

describe("sanitizeReturnTo", () => {
  it("accepts a local path", () => {
    expect(sanitizeReturnTo("/trainer/ride")).toBe("/trainer/ride");
  });

  it("rejects protocol-relative paths", () => {
    expect(sanitizeReturnTo("//evil.test")).toBe("/");
  });

  it("rejects slash-backslash paths", () => {
    expect(sanitizeReturnTo("/\\evil.test")).toBe("/");
  });

  it("rejects control characters", () => {
    expect(sanitizeReturnTo("/ok\nheader")).toBe("/");
  });
});
