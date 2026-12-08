import { exports } from "cloudflare:workers";
import { describe, expect, it } from "vitest";

const MIGRATION_SECRET = "workerd-test-migration-secret-0123456789";

interface VerifyResponse {
  ok: boolean;
  table_counts: Record<string, number>;
  table_checksums: Record<string, string>;
  r2_keys_unchanged: boolean;
}

describe("D1 to UserVaultDO migration admin endpoints", () => {
  it("rejects unauthorized requests with 401", async () => {
    const response = await exports.default.fetch(
      new Request("https://paincave.test/api/admin/migration/upsert", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ user_id: "u1", table: "daily_pmc", rows: [] }),
      }),
    );
    expect(response.status).toBe(401);
    expect(await response.json()).toMatchObject({ error: "Unauthorized" });
  });

  it("upserts rows idempotently across isolated users and verifies counts/checksums", async () => {
    const rowA = {
      day: "2026-12-01",
      total_tss: 80,
      ctl: 45,
      atl: 50,
      tsb: -5,
      ramp_rate_7d: 2.5,
      updated_at: "2026-12-01T12:00:00Z",
    };
    const rowB = {
      day: "2026-12-02",
      total_tss: 65,
      ctl: 46,
      atl: 52,
      tsb: -6,
      ramp_rate_7d: 1.5,
      updated_at: "2026-12-02T12:00:00Z",
    };

    for (const [userId, row] of [
      ["mig-user-a", rowA],
      ["mig-user-b", rowB],
      ["mig-user-a", rowA], // idempotent re-run
    ] as const) {
      const upsert = await exports.default.fetch(
        new Request("https://paincave.test/api/admin/migration/upsert", {
          method: "POST",
          headers: {
            Authorization: `Bearer ${MIGRATION_SECRET}`,
            "Content-Type": "application/json",
          },
          body: JSON.stringify({
            schema_version: 1,
            user_id: userId,
            table: "daily_pmc",
            rows: [row],
            idempotent: true,
          }),
        }),
      );
      expect(upsert.status).toBe(200);
      expect(await upsert.json()).toMatchObject({ ok: true, upserted: 1 });
    }

    const verify = await exports.default.fetch(
      new Request("https://paincave.test/api/admin/migration/verify", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${MIGRATION_SECRET}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          schema_version: 1,
          source: {
            users: ["mig-user-a", "mig-user-b"],
            tables: [{ table: "daily_pmc", count: 2, checksum: "" }],
          },
        }),
      }),
    );
    expect(verify.status).toBe(200);
    const body = await verify.json<VerifyResponse>();
    expect(body.ok).toBe(true);
    expect(body.table_counts.daily_pmc).toBe(2);
    expect(body.table_checksums.daily_pmc).toMatch(/^[a-f0-9]{64}$/);
    expect(body.r2_keys_unchanged).toBe(true);
  });

  it("handles nullable legacy provider credentials and omits synthetic athlete_profile id in verify", async () => {
    const profileUpsert = await exports.default.fetch(
      new Request("https://paincave.test/api/admin/migration/upsert", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${MIGRATION_SECRET}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          user_id: "mig-legacy-user",
          table: "athlete_profile",
          rows: [
            {
              display_name: "Legacy Athlete",
              timezone: "America/Toronto",
              units: "metric",
              primary_sports_json: '["cycling"]',
              features_json: '{"indoor_trainer":true}',
              default_route_id: null,
              created_at: "2026-12-01T00:00:00Z",
              updated_at: "2026-12-01T00:00:00Z",
            },
          ],
        }),
      }),
    );
    expect(profileUpsert.status).toBe(200);

    const providerUpsert = await exports.default.fetch(
      new Request("https://paincave.test/api/admin/migration/upsert", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${MIGRATION_SECRET}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          user_id: "mig-legacy-user",
          table: "provider_connections",
          rows: [
            {
              provider: "strava",
              credentials_encrypted: null,
              access_token: "legacy-token",
              refresh_token: "legacy-refresh",
              expires_at: 1790000000,
              scope: "activity:write read",
              external_athlete_id: "12345",
              last_sync_at: null,
              sync_cursor: null,
              last_error: null,
              updated_at: "2026-12-01T00:00:00Z",
            },
          ],
        }),
      }),
    );
    expect(providerUpsert.status).toBe(200);
    expect(await providerUpsert.json()).toMatchObject({ ok: true, upserted: 1 });

    const verify = await exports.default.fetch(
      new Request("https://paincave.test/api/admin/migration/verify", {
        method: "POST",
        headers: {
          Authorization: `Bearer ${MIGRATION_SECRET}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          source: {
            users: ["mig-legacy-user"],
            tables: [
              { table: "athlete_profile", count: 1, checksum: "" },
              { table: "provider_connections", count: 1, checksum: "" },
            ],
          },
        }),
      }),
    );
    expect(verify.status).toBe(200);
    const body = await verify.json<VerifyResponse>();
    expect(body.ok).toBe(true);
    expect(body.table_counts.athlete_profile).toBe(1);
    expect(body.table_counts.provider_connections).toBe(1);
    expect(body.table_checksums.athlete_profile).toMatch(/^[a-f0-9]{64}$/);
    expect(body.table_checksums.provider_connections).toMatch(/^[a-f0-9]{64}$/);
  });
});
