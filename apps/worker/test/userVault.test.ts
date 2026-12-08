import { env } from "cloudflare:workers";
import { describe, expect, it } from "vitest";

import {
  decryptProviderCredentialsV2,
  encryptProviderCredentialsV2,
  providerCredentialAadV2,
} from "../src/do/crypto";

describe("UserVaultDO in workerd", () => {
  it("runs idempotent migrations on named vault wake", async () => {
    const stub = env.USER_VAULT.get(
      env.USER_VAULT.idFromName("migration-user"),
    );
    const first = await stub.exportAll();
    const second = await stub.exportAll();
    expect(first.schema_version).toBe(1);
    expect(second).toEqual(first);
  }, 15_000);

  it("keeps two users physically isolated across personal domains", async () => {
    const stubA = env.USER_VAULT.get(
      env.USER_VAULT.idFromName("user-a"),
    );
    const stubB = env.USER_VAULT.get(
      env.USER_VAULT.idFromName("user-b"),
    );

    await stubA.putProfile({
      display_name: "Athlete A",
      timezone: "America/Toronto",
      units: "metric",
      primary_sports: ["cycling", "running"],
      features: { indoor_trainer: true },
    });
    await stubA.upsertThreshold({
      id: "threshold-a",
      effective_from: "2026-12-01",
      ftp_watts: 250,
      w_prime_j: 18000,
    });
    await stubA.upsertTrainingBlock({
      id: "block-a",
      name: "Build A",
      phase: "build",
      start_date: "2026-12-01",
      weekly_hours_target: 8,
      constraints: { tue_max_min: 90 },
    });
    await stubA.upsertCoachingNote({
      id: "note-a",
      category: "preference",
      sport: "cycling",
      content: "Keep easy days truly easy",
    });
    await stubA.upsertWorkout({
      id: "workout-a",
      name: "Threshold A",
      sport: "cycling",
      category: "threshold",
      duration_s: 3600,
      spec: {
        schema_version: 1,
        name: "Threshold A",
        category: "threshold",
        sport: "cycling",
        steps: [],
      },
    });
    await stubA.scheduleSession({
      id: "session-a",
      scheduled_date: "2026-12-10",
      workout_id: "workout-a",
      status: "planned",
    });
    await stubA.upsertRide({
      ride_uuid: "ride-a",
      name: "Ride A",
      source: "indoor_bridge",
      workout_id: "workout-a",
      started_at: "2026-12-08T12:00:00Z",
      ride_day: "2026-12-08",
      r2_fit_key: "users/user-a/fits/ride-a.fit",
      duration_s: 3600,
      ftp_snapshot: 250,
      tss: 90,
      sport: "cycling",
    });
    await stubA.upsertPmc({
      day: "2026-12-08",
      total_tss: 90,
      ctl: 42,
      atl: 55,
      tsb: -13,
      ramp_rate_7d: 2.5,
    });
    await stubA.upsertDailyBiometrics({
      day: "2026-12-08",
      hrv_rmssd_ms: 64,
      resting_hr_bpm: 48,
      source: "garmin_personal",
    });
    await stubA.upsertRoute({
      id: "route-a",
      name: "Route A",
      source: "gpx",
      distance_m: 42000,
      point_count: 500,
      r2_route_key: "users/user-a/routes/route-a.json",
    });
    await stubA.setProviderCredentials(
      "strava",
      { access_token: "a-access", refresh_token: "a-refresh" },
      { scope: "activity:read_all", external_athlete_id: "athlete-a" },
    );

    const exportedA = await stubA.exportAll();
    expect(exportedA.athlete_profile).toMatchObject({
      display_name: "Athlete A",
      timezone: "America/Toronto",
    });
    expect(exportedA.athlete_thresholds).toHaveLength(1);
    expect(exportedA.training_blocks).toHaveLength(1);
    expect(exportedA.coaching_notes).toHaveLength(1);
    expect(exportedA.workouts).toHaveLength(1);
    expect(exportedA.planned_sessions).toHaveLength(1);
    expect(exportedA.rides).toHaveLength(1);
    expect(exportedA.daily_pmc).toHaveLength(1);
    expect(exportedA.daily_biometrics).toHaveLength(1);
    expect(exportedA.routes).toHaveLength(1);
    expect(exportedA.provider_connections).toHaveLength(1);

    const exportedB = await stubB.exportAll();
    expect(exportedB.athlete_profile).toMatchObject({
      display_name: "Athlete",
      timezone: "UTC",
    });
    expect(exportedB.athlete_thresholds).toEqual([]);
    expect(exportedB.training_blocks).toEqual([]);
    expect(exportedB.coaching_notes).toEqual([]);
    expect(exportedB.workouts).toEqual([]);
    expect(exportedB.planned_sessions).toEqual([]);
    expect(exportedB.rides).toEqual([]);
    expect(exportedB.daily_pmc).toEqual([]);
    expect(exportedB.daily_biometrics).toEqual([]);
    expect(exportedB.routes).toEqual([]);
    expect(exportedB.provider_connections).toEqual([]);

    expect(await stubB.getRide("ride-a")).toBeNull();
    expect(await stubB.getWorkout("workout-a")).toBeNull();
    expect(await stubB.getProviderCredentials("strava")).toBeNull();
  });

  it("encrypts provider credentials as AES-GCM v2 with user/provider AAD", async () => {
    const keyEnv = {
      VAULT_ENCRYPTION_KEY: "workerd-vault-test-key",
    };
    const aad = providerCredentialAadV2("user-a", "strava");
    expect(new TextDecoder().decode(aad)).toBe(
      "paincave:user-vault:v2:user-a:strava",
    );
    const envelope = await encryptProviderCredentialsV2(
      keyEnv,
      "user-a",
      "strava",
      { access_token: "secret-a", refresh_token: "refresh-a" },
    );
    expect(envelope.startsWith("v2.")).toBe(true);

    const decrypted = await decryptProviderCredentialsV2(
      keyEnv,
      "user-a",
      "strava",
      envelope,
    );
    expect(decrypted).toEqual({
      access_token: "secret-a",
      refresh_token: "refresh-a",
    });
    await expect(
      decryptProviderCredentialsV2(
        keyEnv,
        "user-b",
        "strava",
        envelope,
      ),
    ).rejects.toThrow();
  });

  it("decrypts provider credentials and deleteAll clears every domain", async () => {
    const stub = env.USER_VAULT.get(
      env.USER_VAULT.idFromName("delete-user"),
    );
    await stub.putProfile({ display_name: "Delete Me" });
    await stub.upsertThreshold({
      effective_from: "2026-12-01",
      ftp_watts: 260,
    });
    await stub.upsertWorkout({
      id: "delete-workout",
      name: "Delete Workout",
      sport: "cycling",
      duration_s: 60,
      spec: {
        name: "Delete Workout",
        sport: "cycling",
        category: "custom",
        steps: [],
      },
    });
    const provider = await stub.setProviderCredentials(
      "garmin_personal",
      { api_key: "garmin-secret" },
      { external_athlete_id: "garmin-a" },
    );
    expect(provider.credentials).toEqual({ api_key: "garmin-secret" });

    await stub.deleteAll();
    const exported = await stub.exportAll();
    expect(exported.athlete_profile).toMatchObject({
      display_name: "Athlete",
    });
    expect(exported.athlete_thresholds).toEqual([]);
    expect(exported.workouts).toEqual([]);
    expect(exported.provider_connections).toEqual([]);
  });
});
