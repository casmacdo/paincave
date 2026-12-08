import { createHash } from "node:crypto";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import process from "node:process";

export const MIGRATABLE_TABLES = [
  "athlete_profile",
  "athlete_thresholds",
  "training_blocks",
  "coaching_notes",
  "workouts",
  "rides",
  "planned_sessions",
  "ride_intervals",
  "ride_peaks",
  "activity_laps",
  "daily_pmc",
  "daily_biometrics",
  "routes",
  "provider_connections",
] as const;

export type MigratableTable = (typeof MIGRATABLE_TABLES)[number];
export type JsonRow = Record<string, unknown>;

export interface TableChecksum {
  table: MigratableTable;
  count: number;
  checksum: string;
}

export interface MigrationReport {
  status: "OK";
  mode: "dry-run" | "migrate";
  database: string;
  users: string[];
  tables: TableChecksum[];
  latestRideChecksum: string | null;
  latestPmcChecksum: string | null;
  r2ObjectKeys: {
    rideKeys: number;
    routeKeys: number;
    unchanged: true;
  };
}

interface CliOptions {
  dryRun: boolean;
  local: boolean;
  database: string;
  config: string;
  persistTo: string | null;
  appUrl: string | null;
  migrationSecret: string | null;
  batchSize: number;
  upsertUrl: string | null;
  verifyUrl: string | null;
}

function isRecord(value: unknown): value is JsonRow {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readString(value: JsonRow, key: string): string | null {
  const result = value[key];
  return typeof result === "string" ? result : null;
}

export function canonicalJson(value: unknown): string {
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

export function sha256(value: string): string {
  return createHash("sha256").update(value).digest("hex");
}

export function rowsChecksum(rows: JsonRow[]): string {
  const normalized = rows
    .map((row) => canonicalJson(row))
    .sort();
  return sha256(normalized.join("\n"));
}

export function r2KeyMatchesUser(key: string, userId: string): boolean {
  if (!key || key.includes("..") || key.startsWith("/")) return false;
  if (key.startsWith("fits/") || key.startsWith("routes/")) return true;
  const exact = `users/${userId}/`;
  return key.startsWith(exact) || key === `users/${userId}`;
}

function argValue(args: string[], name: string): string | null {
  const index = args.indexOf(name);
  if (index < 0 || index + 1 >= args.length) return null;
  return args[index + 1];
}

function hasFlag(args: string[], name: string): boolean {
  return args.includes(name);
}

function parseOptions(args: string[]): CliOptions {
  if (hasFlag(args, "--help") || hasFlag(args, "-h")) {
    printHelp();
    process.exit(0);
  }

  const database = argValue(args, "--database")
    ?? argValue(args, "--database-name")
    ?? argValue(args, "--database-id")
    ?? process.env.PAINCAVE_D1_DATABASE_ID
    ?? process.env.PAINCAVE_D1_DATABASE_NAME
    ?? "paincave-db";
  const batchRaw = argValue(args, "--batch-size") ?? "100";
  const batchSize = Number.parseInt(batchRaw, 10);
  if (!Number.isFinite(batchSize) || batchSize < 1 || batchSize > 500) {
    throw new Error("--batch-size must be an integer from 1 to 500");
  }

  const appUrl = argValue(args, "--app-url")
    ?? process.env.PAINCAVE_APP_URL
    ?? null;
  const migrationSecret = argValue(args, "--migration-secret")
    ?? process.env.PAINCAVE_MIGRATION_SECRET
    ?? null;
  const upsertUrl = argValue(args, "--upsert-url")
    ?? process.env.PAINCAVE_MIGRATION_UPSERT_URL
    ?? null;
  const verifyUrl = argValue(args, "--verify-url")
    ?? process.env.PAINCAVE_MIGRATION_VERIFY_URL
    ?? null;

  return {
    dryRun: hasFlag(args, "--dry-run"),
    local: hasFlag(args, "--local"),
    database,
    config: argValue(args, "--config") ?? "apps/worker/wrangler.jsonc",
    persistTo: argValue(args, "--persist-to"),
    appUrl: appUrl?.trim() || null,
    migrationSecret: migrationSecret?.trim() || null,
    batchSize,
    upsertUrl: upsertUrl?.trim() || null,
    verifyUrl: verifyUrl?.trim() || null,
  };
}

function printHelp(): void {
  process.stdout.write(
    [
      "Usage: node --experimental-strip-types scripts/migrate-d1-to-do.ts [options]",
      "",
      "Options:",
      "  --dry-run                 Read D1 and print checksums without writing",
      "  --local                   Query local Wrangler D1 storage",
      "  --database <name|id>      D1 database name or ID",
      "  --database-name <name>",
      "  --database-id <id>",
      "  --config <path>",
      "  --persist-to <dir>        Local Wrangler persistence directory",
      "  --app-url <url>",
      "  --migration-secret <key>",
      "  --upsert-url <url>",
      "  --verify-url <url>",
      "  --batch-size <1-500>",
      "",
    ].join("\n"),
  );
}

function parseWranglerJson(output: string): JsonRow[] {
  const text = output.trim();
  if (!text) return [];

  for (let index = 0; index < text.length; index += 1) {
    if (text[index] !== "{" && text[index] !== "[") continue;
    try {
      const parsed: unknown = JSON.parse(text.slice(index));
      if (Array.isArray(parsed)) {
        const flattened: JsonRow[] = [];
        let sawResultSet = false;
        for (const item of parsed) {
          if (!isRecord(item)) continue;
          const results = item.results;
          if (Array.isArray(results)) {
            sawResultSet = true;
            for (const row of results) {
              if (isRecord(row)) flattened.push(row);
            }
          }
        }
        if (sawResultSet || parsed.length === 0) return flattened;
        continue;
      }
      if (isRecord(parsed)) {
        const results = parsed.results;
        if (Array.isArray(results)) {
          return results.filter(isRecord);
        }
        if (parsed.success === true) return [];
      }
    } catch {
      continue;
    }
  }
  throw new Error("Unable to parse Wrangler D1 JSON output");
}

function executeD1(options: CliOptions, sql: string): JsonRow[] {
  const args = [
    "d1",
    "execute",
    options.database,
    "--json",
    "--yes",
    "--config",
    options.config,
  ];
  if (options.local) {
    args.push("--local");
  } else {
    args.push("--remote");
  }
  if (options.persistTo) args.push("--persist-to", options.persistTo);
  args.push("--command", sql);

  const result = spawnSync("wrangler", args, {
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    const stderr = String(result.stderr ?? "").trim();
    if (/no such table/i.test(stderr) || /no such table/i.test(String(result.stdout ?? ""))) {
      return [];
    }
    throw new Error(`wrangler d1 execute failed: ${stderr || "unknown error"}`);
  }
  return parseWranglerJson(String(result.stdout ?? ""));
}

function escapeSqlString(value: string): string {
  return value.replaceAll("'", "''");
}

function tableColumns(options: CliOptions, table: string): Set<string> {
  const rows = executeD1(options, `PRAGMA table_info("${table}")`);
  return new Set(rows.map((row) => readString(row, "name")).filter((name): name is string => name !== null));
}

function getTableNames(options: CliOptions): Set<string> {
  const rows = executeD1(
    options,
    "SELECT name FROM sqlite_master WHERE type='table'",
  );
  return new Set(rows.map((row) => readString(row, "name")).filter((name): name is string => name !== null));
}

function getUsers(options: CliOptions, tableNames: Set<string>): string[] {
  if (tableNames.has("user")) {
    const rows = executeD1(options, 'SELECT id FROM "user" ORDER BY id ASC');
    const users = rows
      .map((row) => readString(row, "id"))
      .filter((id): id is string => id !== null);
    if (users.length > 0) return users;
  }
  if (tableNames.has("athlete_profile")) {
    const rows = executeD1(options, 'SELECT * FROM "athlete_profile"');
    const profileUsers = rows
      .map((row) => readString(row, "user_id"))
      .filter((id): id is string => id !== null);
    if (profileUsers.length > 0) return [...new Set(profileUsers)].sort();
  }
  return ["default_owner"];
}

const LEGACY_DROPPED_COLUMNS: Partial<Record<MigratableTable, ReadonlySet<string>>> = {
  athlete_profile: new Set(["id"]),
  rides: new Set(["tss_source"]),
  routes: new Set(["loop_route"]),
  provider_connections: new Set(["access_token", "refresh_token"]),
};

function copyRowForTable(table: MigratableTable, row: JsonRow): JsonRow {
  const dropped = LEGACY_DROPPED_COLUMNS[table];
  const copy: JsonRow = {};
  for (const [key, value] of Object.entries(row)) {
    if (key === "user_id" || dropped?.has(key)) continue;
    copy[key] = value;
  }
  if (
    table === "provider_connections" &&
    typeof copy.credentials_encrypted !== "string"
  ) {
    copy.credentials_encrypted = "";
  }
  return copy;
}

function latestRow(rows: JsonRow[], keys: readonly string[]): JsonRow | null {
  if (rows.length === 0) return null;
  let latest = rows[0];
  let latestValue = "";
  for (const row of rows) {
    for (const key of keys) {
      const value = row[key];
      if (typeof value === "string" && value > latestValue) {
        latest = row;
        latestValue = value;
      }
    }
  }
  return latestValue ? latest : null;
}

async function postJson(url: string, secret: string, payload: JsonRow): Promise<JsonRow> {
  const response = await fetch(url, {
    method: "POST",
    headers: {
      "Authorization": `Bearer ${secret}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(payload),
    signal: AbortSignal.timeout(30_000),
  });
  const body: unknown = await response.json().catch(() => null);
  if (!response.ok) {
    const detail = isRecord(body) && typeof body.error === "string"
      ? body.error
      : `HTTP ${response.status}`;
    throw new Error(`Migration endpoint rejected request: ${detail}`);
  }
  if (!isRecord(body)) throw new Error("Migration endpoint returned invalid JSON");
  return body;
}

function readEndpointMap(
  response: JsonRow,
  snakeKey: string,
  camelKey: string,
): Record<string, number | string> | null {
  const value = response[snakeKey] ?? response[camelKey];
  if (!isRecord(value)) return null;
  const result: Record<string, number | string> = {};
  for (const [key, entry] of Object.entries(value)) {
    if (typeof entry === "number" || typeof entry === "string") result[key] = entry;
  }
  return result;
}

async function verifyDestination(
  options: CliOptions,
  report: MigrationReport,
): Promise<void> {
  if (!options.appUrl || !options.migrationSecret) {
    throw new Error("Non-dry-run migration requires --app-url and --migration-secret");
  }
  const verifyUrl = options.verifyUrl
    ?? `${options.appUrl.replace(/\/+$/, "")}/api/admin/migration/verify`;
  for (const table of report.tables) {
    const response = await postJson(verifyUrl, options.migrationSecret, {
      schema_version: 1,
      source: {
        users: report.users,
        tables: [table],
      },
    });
    if (response.ok !== true) throw new Error(`Destination verification returned ok=false for ${table.table}`);
    const counts = readEndpointMap(response, "table_counts", "tableCounts");
    const checksums = readEndpointMap(response, "table_checksums", "tableChecksums");
    if (!counts || !checksums) {
      throw new Error(`Destination verification omitted table counts or checksums for ${table.table}`);
    }
    if (counts[table.table] !== table.count) {
      throw new Error(
        `Row-count mismatch for ${table.table}: source=${table.count}, destination=${String(counts[table.table])}`,
      );
    }
    if (checksums[table.table] !== table.checksum) {
      throw new Error(
        `Checksum mismatch for ${table.table}: source=${table.checksum}, destination=${String(checksums[table.table])}`,
      );
    }
    const r2 = response.r2_keys_unchanged ?? response.r2ObjectKeysUnchanged;
    if (r2 !== true) throw new Error(`Destination verification did not confirm unchanged R2 object keys for ${table.table}`);
  }
}

async function migrate(options: CliOptions, report: MigrationReport): Promise<void> {
  if (!options.appUrl || !options.migrationSecret) {
    throw new Error("Non-dry-run migration requires --app-url and --migration-secret");
  }
  const upsertUrl = options.upsertUrl
    ?? `${options.appUrl.replace(/\/+$/, "")}/api/admin/migration/upsert`;

  for (const [userId, tables] of migrationRowsByUser) {
    for (const table of report.tables) {
      const rows = tables.get(table.table) ?? [];
      for (let offset = 0; offset < rows.length; offset += options.batchSize) {
        const batch = rows.slice(offset, offset + options.batchSize);
        await postJson(upsertUrl, options.migrationSecret, {
          schema_version: 1,
          table: table.table,
          user_id: userId,
          rows: batch,
          idempotent: true,
        });
      }
    }
  }
  await verifyDestination(options, report);
}

const migrationRows = new Map<MigratableTable, JsonRow[]>();
const migrationRowsByUser = new Map<string, Map<MigratableTable, JsonRow[]>>();

function buildReport(options: CliOptions): MigrationReport {
  const tableNames = getTableNames(options);
  const users = getUsers(options, tableNames);
  const tableReports: TableChecksum[] = [];
  const ridesByUser = new Map<string, JsonRow[]>();
  const allRideRows: JsonRow[] = [];
  const routesByUser = new Map<string, JsonRow[]>();

  for (const table of MIGRATABLE_TABLES) {
    if (!tableNames.has(table)) continue;
    const columns = tableColumns(options, table);
    const rows = executeD1(options, `SELECT * FROM "${table}"`);
    const hasUserId = columns.has("user_id");

    for (const userId of users) {
      let selected: JsonRow[] = [];
      if (hasUserId) {
        selected = rows.filter((row) => readString(row, "user_id") === userId);
      } else if (table === "ride_intervals" || table === "ride_peaks" || table === "activity_laps") {
        const rideUuids = new Set(
          (ridesByUser.get(userId) ?? [])
            .map((row) => readString(row, "ride_uuid"))
            .filter((rideUuid): rideUuid is string => rideUuid !== null),
        );
        selected = rows.filter((row) => {
          const rideUuid = readString(row, "ride_uuid");
          return rideUuid !== null && rideUuids.has(rideUuid);
        });
      } else {
        selected = userId === users[0] ? rows : [];
      }
      if (table === "rides") {
        ridesByUser.set(userId, selected);
        allRideRows.push(...selected);
      }
      if (table === "routes") routesByUser.set(userId, selected);
      const normalized = selected.map((row) => copyRowForTable(table, row));
      migrationRows.set(table, [
        ...(migrationRows.get(table) ?? []),
        ...normalized,
      ]);
      const userTables = migrationRowsByUser.get(userId) ?? new Map<MigratableTable, JsonRow[]>();
      userTables.set(table, normalized);
      migrationRowsByUser.set(userId, userTables);
    }
  }

  let rideKeys = 0;
  let routeKeys = 0;
  for (const [userId, rides] of ridesByUser) {
    for (const ride of rides) {
      const key = readString(ride, "r2_fit_key") ?? "";
      if (key) {
        rideKeys += 1;
        if (!r2KeyMatchesUser(key, userId)) {
          throw new Error(`Unexpected R2 FIT key for user ${userId}: ${key}`);
        }
      }
    }
  }
  for (const [userId, routes] of routesByUser) {
    for (const route of routes) {
      const key = readString(route, "r2_route_key") ?? "";
      if (key) {
        routeKeys += 1;
        if (!r2KeyMatchesUser(key, userId)) {
          throw new Error(`Unexpected R2 route key for user ${userId}: ${key}`);
        }
      }
    }
  }

  for (const table of MIGRATABLE_TABLES) {
    if (!tableNames.has(table)) continue;
    const rows = migrationRows.get(table) ?? [];
    tableReports.push({
      table,
      count: rows.length,
      checksum: rowsChecksum(rows),
    });
  }

  const latestRide = latestRow(allRideRows, ["started_at", "updated_at", "ride_day"]);
  const pmcRows = migrationRows.get("daily_pmc") ?? [];
  const latestPmc = latestRow(pmcRows, ["day", "updated_at"]);

  return {
    status: "OK",
    mode: options.dryRun ? "dry-run" : "migrate",
    database: options.database,
    users,
    tables: tableReports,
    latestRideChecksum: latestRide ? rowsChecksum([copyRowForTable("rides", latestRide)]) : null,
    latestPmcChecksum: latestPmc ? rowsChecksum([copyRowForTable("daily_pmc", latestPmc)]) : null,
    r2ObjectKeys: {
      rideKeys,
      routeKeys,
      unchanged: true,
    },
  };
}

async function main(): Promise<void> {
  const options = parseOptions(process.argv.slice(2));
  migrationRows.clear();
  migrationRowsByUser.clear();
  const report = buildReport(options);

  if (options.dryRun) {
    process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
    return;
  }

  await migrate(options, report);
  process.stdout.write(`${JSON.stringify(report, null, 2)}\n`);
  process.stdout.write("MIGRATION OK\n");
}

const entryHref = process.argv[1] ? pathToFileURL(process.argv[1]).href : "";
if (import.meta.url === entryHref) {
  main().catch((error: unknown) => {
    const message = error instanceof Error ? error.message : String(error);
    process.stderr.write(`MIGRATION FAILED: ${message}\n`);
    process.exitCode = 1;
  });
}
