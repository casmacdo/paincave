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
});
