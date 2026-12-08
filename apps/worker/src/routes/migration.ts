import type { Hono } from "hono";

import { sha256Hex, timingSafeEqualText } from "../lib/better-auth";
import { securityJson } from "../lib/security";
import type { WorkerEnv } from "../lib/types";
import type { VaultJsonObject } from "../do/userVault";

const MIGRATABLE_TABLES = new Set<string>([
  "athlete_profile",
  "athlete_thresholds",
  "training_blocks",
  "coaching_notes",
  "workouts",
  "planned_sessions",
  "rides",
  "ride_intervals",
  "ride_peaks",
  "activity_laps",
  "daily_pmc",
  "daily_biometrics",
  "routes",
  "provider_connections",
]);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function canonicalJson(value: unknown): string {
  if (value === null || typeof value === "boolean" || typeof value === "number") {
    return JSON.stringify(value);
  }
  if (typeof value === "string") return JSON.stringify(value);
  if (Array.isArray(value)) {
    return `[${value.map((item) => canonicalJson(item)).join(",")}]`;
  }
  if (isRecord(value)) {
    const entries = Object.keys(value)
      .filter((key) => key !== "user_id")
      .sort()
      .map((key) => `${JSON.stringify(key)}:${canonicalJson(value[key])}`);
    return `{${entries.join(",")}}`;
  }
  return "null";
}

async function rowsChecksum(rows: readonly Record<string, unknown>[]): Promise<string> {
  const normalized = rows.map((row) => canonicalJson(row)).sort();
  return sha256Hex(normalized.join("\n"));
}

async function requireMigrationAuth(
  env: WorkerEnv,
  request: Request,
): Promise<Response | null> {
  const expected = env.PAINCAVE_MIGRATION_SECRET?.trim();
  if (!expected || expected.length < 16) {
    return securityJson(503, { error: "Migration secret is not configured" });
  }
  const authHeader = request.headers.get("Authorization") ?? "";
  const match = /^Bearer\s+(.+)$/i.exec(authHeader.trim());
  const provided = match?.[1]?.trim() ?? "";
  if (!provided || !(await timingSafeEqualText(provided, expected))) {
    return securityJson(401, { error: "Unauthorized" });
  }
  return null;
}

function isSafeR2Key(key: string): boolean {
  return key.length > 0 && !key.includes("..") && !key.startsWith("/");
}

export function registerMigrationRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.post("/api/admin/migration/upsert", async (context) => {
    const authError = await requireMigrationAuth(env, context.req.raw);
    if (authError) return authError;

    const body: unknown = await context.req.json().catch(() => null);
    if (!isRecord(body)) {
      return securityJson(400, { error: "Invalid JSON payload" });
    }
    const userId = typeof body.user_id === "string" ? body.user_id.trim() : "";
    const table = typeof body.table === "string" ? body.table.trim() : "";
    const rawRows = body.rows;
    if (!userId || !MIGRATABLE_TABLES.has(table) || !Array.isArray(rawRows)) {
      return securityJson(400, { error: "Missing or invalid user_id, table, or rows" });
    }
    const rows: VaultJsonObject[] = [];
    for (const item of rawRows) {
      if (!isRecord(item)) {
        return securityJson(400, { error: "Every row must be a JSON object" });
      }
      rows.push(item as VaultJsonObject);
    }

    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const result = await stub.importMigrationRows(table, rows);
    return securityJson(200, { ok: true, upserted: result.upserted });
  });

  app.post("/api/admin/migration/verify", async (context) => {
    const authError = await requireMigrationAuth(env, context.req.raw);
    if (authError) return authError;

    const body: unknown = await context.req.json().catch(() => null);
    if (!isRecord(body) || !isRecord(body.source)) {
      return securityJson(400, { error: "Invalid verification payload" });
    }
    const rawUsers = body.source.users;
    const rawTables = body.source.tables;
    if (!Array.isArray(rawUsers) || !Array.isArray(rawTables)) {
      return securityJson(400, { error: "source.users and source.tables must be arrays" });
    }
    const users = rawUsers
      .filter((item): item is string => typeof item === "string" && item.trim().length > 0)
      .map((item) => item.trim());
    const requestedTables = rawTables
      .map((item) => (isRecord(item) && typeof item.table === "string" ? item.table : ""))
      .filter((table) => MIGRATABLE_TABLES.has(table));

    const aggregated = new Map<string, VaultJsonObject[]>();
    for (const table of requestedTables) {
      aggregated.set(table, []);
    }

    let r2KeysUnchanged = true;
    for (const userId of users) {
      const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
      const snapshot = await stub.getMigrationSnapshot(requestedTables);
      for (const table of requestedTables) {
        const rows = snapshot.tables[table] ?? [];
        const bucket = aggregated.get(table) ?? [];
        for (const row of rows) {
          bucket.push(row);
          if (table === "rides" && typeof row.r2_fit_key === "string" && row.r2_fit_key) {
            if (!isSafeR2Key(row.r2_fit_key)) r2KeysUnchanged = false;
          }
          if (table === "routes" && typeof row.r2_route_key === "string" && row.r2_route_key) {
            if (!isSafeR2Key(row.r2_route_key)) r2KeysUnchanged = false;
          }
        }
        aggregated.set(table, bucket);
      }
    }

    const tableCounts: Record<string, number> = {};
    const tableChecksums: Record<string, string> = {};
    for (const table of requestedTables) {
      const rows = aggregated.get(table) ?? [];
      tableCounts[table] = rows.length;
      tableChecksums[table] = await rowsChecksum(rows);
    }

    return securityJson(200, {
      ok: true,
      table_counts: tableCounts,
      table_checksums: tableChecksums,
      r2_keys_unchanged: r2KeysUnchanged,
    });
  });
}
