import { env, exports } from "cloudflare:workers";
import { describe, expect, it, vi } from "vitest";

import {
  formatStravaRideDescription,
  uploadFitToStrava,
  STRAVA_TOKEN_URL,
  STRAVA_UPLOAD_URL,
  type StravaEnv,
} from "../src/services/stravaClient";

async function login(): Promise<string> {
  const response = await exports.default.fetch(
    new Request("http://127.0.0.1:8787/api/auth/local-preview", {
      method: "POST",
    }),
  );
  expect(response.status).toBe(200);
  return response.headers.get("set-cookie")?.split(";")[0] ?? "";
}

describe("Strava integration", () => {
  it("reports status and validates callback scope/state", async () => {
    const cookie = await login();
    const status = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/strava/status", {
        headers: { Cookie: cookie },
      }),
    );
    expect(status.status).toBe(200);
    await expect(status.json()).resolves.toMatchObject({
      configured: false,
      connected: false,
    });

    const missing = await exports.default.fetch(
      new Request("http://127.0.0.1:8787/api/strava/callback"),
    );
    expect(missing.status).toBe(400);

    const wrongScope = await exports.default.fetch(
      new Request(
        "http://127.0.0.1:8787/api/strava/callback?" +
          "code=test&state=test&scope=read",
      ),
    );
    expect(wrongScope.status).toBe(400);
  });

  it("formats a bounded description", () => {
    const text = formatStravaRideDescription({
      notes: "A".repeat(1800),
      duration_s: 3600,
      work_kj: 900,
      avg_power: 250,
      np_watts: 260,
      intensity_factor: 1.04,
      tss: 100,
      avg_hr: 145,
      compliance_pct: 98,
      rpe: 8,
      feel: 4,
    });
    expect(text.length).toBeLessThanOrEqual(1500);
  });

  it("short-circuits an already uploaded ride", async () => {
    vi.restoreAllMocks();
    const fetchSpy = vi.fn(async () =>
      new Response("unexpected", { status: 500 })
    );
    vi.stubGlobal("fetch", fetchSpy);
    const stub = env.USER_VAULT.get(
      env.USER_VAULT.idFromName("strava-uploaded-user"),
    );
    await stub.upsertRide({
      ride_uuid: "strava-already-uploaded",
      name: "Already Uploaded",
      source: "indoor_bridge",
      started_at: "2026-12-08T12:00:00Z",
      ride_day: "2026-12-08",
      r2_fit_key: "users/test/already.fit",
      fit_bytes: 100,
      strava_upload_status: "uploaded",
      strava_upload_id: "existing-upload",
      strava_activity_id: "existing-activity",
    });
    const outcome = await uploadFitToStrava(
      env as StravaEnv,
      stub,
      "strava-already-uploaded",
    );
    expect(outcome).toMatchObject({
      status: "uploaded",
      upload_id: "existing-upload",
      activity_id: "existing-activity",
    });
    expect(fetchSpy).not.toHaveBeenCalled();
    vi.restoreAllMocks();
  });

  it("refreshes once and retries an HTTP 401 upload", async () => {
    vi.restoreAllMocks();
    let uploadCalls = 0;
    vi.stubGlobal("fetch", vi.fn(async (input: string | URL | Request) => {
      const url = typeof input === "string"
        ? input
        : input instanceof URL
          ? input.toString()
          : input.url;
      if (url === STRAVA_TOKEN_URL) {
        return new Response(JSON.stringify({
          access_token: "strava-fresh-access",
          refresh_token: "strava-fresh-refresh",
          expires_at: Math.floor(Date.now() / 1000) + 21600,
        }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      if (url === STRAVA_UPLOAD_URL) {
        uploadCalls += 1;
        if (uploadCalls === 1) {
          return new Response("expired", { status: 401 });
        }
        return new Response(JSON.stringify({
          id_str: "upload-424242",
          activity_id: 777888,
        }), {
          status: 201,
          headers: { "Content-Type": "application/json" },
        });
      }
      return new Response("not found", { status: 404 });
    }));

    const stub = env.USER_VAULT.get(
      env.USER_VAULT.idFromName("strava-401-user"),
    );
    await stub.setProviderCredentials(
      "strava",
      {
        access_token: "strava-expired-access",
        refresh_token: "strava-refresh",
      },
      {
        expires_at: Math.floor(Date.now() / 1000) + 3600,
        scope: "activity:write,read",
      },
    );
    await env.RIDES_BUCKET.put(
      "users/strava-401-user/fits/strava-401-ride.fit",
      new Blob([new Uint8Array([1, 2, 3, 4])]),
    );
    await stub.upsertRide({
      ride_uuid: "strava-401-ride",
      name: "401 Retry",
      source: "indoor_bridge",
      started_at: "2026-12-08T12:00:00Z",
      ride_day: "2026-12-08",
      r2_fit_key: "users/strava-401-user/fits/strava-401-ride.fit",
      fit_bytes: 4,
      duration_s: 3600,
      tss: 100,
      sport: "cycling",
      strava_upload_status: "not_connected",
    });
    const outcome = await uploadFitToStrava(
      {
        ...env,
        STRAVA_CLIENT_ID: "strava-test-client",
        STRAVA_CLIENT_SECRET: "strava-test-secret",
      } as StravaEnv,
      stub,
      "strava-401-ride",
    );
    expect(outcome).toMatchObject({
      status: "uploaded",
      upload_id: "upload-424242",
      activity_id: "777888",
    });
    expect(uploadCalls).toBe(2);
    vi.restoreAllMocks();
  });
});
