import { env, exports } from "cloudflare:workers";
import { describe, expect, it } from "vitest";

import {
  filterNegativeGarminSentinels,
  sanitizeGarminActivityName,
} from "../src/services/garminClient";

async function login(): Promise<string> {
  const response = await exports.default.fetch(
    new Request("http://127.0.0.1:8787/api/auth/local-preview", {
      method: "POST",
    }),
  );
  expect(response.status).toBe(200);
  return response.headers.get("set-cookie")?.split(";")[0] ?? "";
}

describe("Garmin integration", () => {
  it("sanitizes names and filters negative sentinels", () => {
    expect(sanitizeGarminActivityName("   ")).toBe("Garmin Activity");
    expect(sanitizeGarminActivityName("  Morning Ride  ")).toBe("Morning Ride");
    expect(filterNegativeGarminSentinels({
      resting_hr_bpm: -1,
      steps: 120,
      nested: [-2, 3],
    })).toEqual({
      resting_hr_bpm: null,
      steps: 120,
      nested: [null, 3],
    });
  });

  it("reports a disconnected Garmin status", async () => {
    const cookie = await login();
    const response = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/garmin/status", {
        headers: { Cookie: cookie },
      }),
    );
    expect(response.status).toBe(200);
    await expect(response.json()).resolves.toMatchObject({
      connected: false,
    });
  }, 15_000);

  it("preserves Polar H10 HRV and RHR against Garmin overwrites", async () => {
    const stub = env.USER_VAULT.get(
      env.USER_VAULT.idFromName("garmin-polar-preserve"),
    );
    await stub.upsertDailyBiometrics({
      day: "2026-12-08",
      hrv_rmssd_ms: 64,
      resting_hr_bpm: 48,
      source: "polar_h10",
      raw: { sensor: "polar_h10" },
    });
    await stub.upsertDailyBiometrics({
      day: "2026-12-08",
      hrv_rmssd_ms: 71,
      resting_hr_bpm: 52,
      source: "garmin_personal",
    });
    const rows = await stub.listDailyBiometrics("2026-12-08", "2026-12-08");
    expect(rows[0]).toMatchObject({
      hrv_rmssd_ms: 64,
      resting_hr_bpm: 48,
      source: "polar_h10",
    });
  }, 15_000);
});
