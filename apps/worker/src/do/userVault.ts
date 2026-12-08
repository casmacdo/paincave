import { DurableObject } from "cloudflare:workers";

import {
  decryptProviderCredentialsV2,
  encryptProviderCredentialsV2,
} from "./crypto";
import { runUserVaultMigrations } from "./migrations";

export type VaultScalar = string | number | boolean | null;
export interface VaultJsonObjectFlat {
  [key: string]: VaultScalar;
}
export type VaultJsonValue =
  | VaultScalar
  | VaultJsonObjectFlat
  | VaultScalar[]
  | VaultJsonObjectFlat[];
export interface VaultJsonObject {
  [key: string]: VaultJsonValue;
}
export interface VaultExport {
  schema_version: number;
  user_id: string;
  athlete_profile: VaultJsonObject | null;
  athlete_thresholds: VaultJsonObject[];
  training_blocks: VaultJsonObject[];
  coaching_notes: VaultJsonObject[];
  workouts: VaultJsonObject[];
  planned_sessions: VaultJsonObject[];
  rides: VaultJsonObject[];
  ride_intervals: VaultJsonObject[];
  ride_peaks: VaultJsonObject[];
  activity_laps: VaultJsonObject[];
  daily_pmc: VaultJsonObject[];
  daily_biometrics: VaultJsonObject[];
  routes: VaultJsonObject[];
  provider_connections: VaultJsonObject[];
}
export interface VaultRideDetail {
  ride: VaultJsonObject;
  intervals: VaultJsonObject[];
  peaks: VaultJsonObject[];
  laps: VaultJsonObject[];
}

type SqlRow = Record<string, SqlStorageValue>;

function isRecord(value: unknown): value is VaultJsonObject {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isVaultJsonValue(value: unknown): value is VaultJsonValue {
  if (
    value === null
    || typeof value === "string"
    || typeof value === "number"
    || typeof value === "boolean"
  ) {
    return true;
  }
  if (Array.isArray(value)) {
    return value.every((item) => isVaultJsonValue(item));
  }
  if (typeof value === "object") {
    for (const nested of Object.values(value)) {
      if (!isVaultJsonValue(nested)) return false;
    }
    return true;
  }
  return false;
}

function readString(
  input: object,
  keys: readonly string[],
  fallback = "",
): string {
  if (!isRecord(input)) return fallback;
  for (const key of keys) {
    const value = input[key];
    if (typeof value === "string") return value;
  }
  return fallback;
}

function readNullableString(
  input: object,
  keys: readonly string[],
): string | null {
  if (!isRecord(input)) return null;
  for (const key of keys) {
    const value = input[key];
    if (value === null) return null;
    if (typeof value === "string") return value;
  }
  return null;
}

function readNumber(
  input: object,
  keys: readonly string[],
  fallback = 0,
): number {
  if (!isRecord(input)) return fallback;
  for (const key of keys) {
    const value = input[key];
    if (typeof value === "number" && Number.isFinite(value)) return value;
  }
  return fallback;
}

function readNullableNumber(
  input: object,
  keys: readonly string[],
): number | null {
  if (!isRecord(input)) return null;
  for (const key of keys) {
    const value = input[key];
    if (value === null) return null;
    if (typeof value === "number" && Number.isFinite(value)) return value;
  }
  return null;
}

function readBoolean(
  input: object,
  keys: readonly string[],
  fallback = false,
): boolean {
  if (!isRecord(input)) return fallback;
  for (const key of keys) {
    const value = input[key];
    if (typeof value === "boolean") return value;
  }
  return fallback;
}

function rowString(row: SqlRow, key: string, fallback = ""): string {
  const value = row[key];
  return typeof value === "string" ? value : fallback;
}

function parseJson(value: SqlStorageValue | undefined): VaultJsonValue {
  if (typeof value !== "string") return null;
  try {
    const parsed: VaultJsonValue = JSON.parse(value);
    return parsed;
  } catch {
    return null;
  }
}

function formatRow(row: SqlRow): VaultJsonObject {
  const result: VaultJsonObject = {};
  for (const [key, value] of Object.entries(row)) {
    if (key.endsWith("_json")) {
      result[key] = typeof value === "string" ? value : null;
      result[key.slice(0, -5)] = parseJson(value);
    } else if (
      key === "active"
      || key === "archived"
      || key === "is_work_interval"
    ) {
      result[key] = typeof value === "number"
        ? value === 1
        : typeof value === "boolean"
          ? value
          : null;
    } else if (value === null || typeof value === "string" || typeof value === "number") {
      result[key] = value;
    } else {
      result[key] = null;
    }
  }
  return result;
}

function isValidDay(value: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const date = new Date(`${value}T00:00:00Z`);
  return !Number.isNaN(date.valueOf()) && date.toISOString().slice(0, 10) === value;
}

function nowIso(): string {
  return new Date().toISOString();
}

export class UserVaultDO extends DurableObject<Env> {
  private readonly migrationsReady: Promise<void>;
  private readonly sql: SqlStorage;
  private readonly userId: string;
  private readonly vaultState: DurableObjectState;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    this.sql = ctx.storage.sql;
    this.vaultState = ctx;
    this.userId = ctx.id.name ?? "unknown";
    this.migrationsReady = ctx.blockConcurrencyWhile(async () => {
      await runUserVaultMigrations(this.sql);
    });
  }

  private async ready(): Promise<void> {
    await this.migrationsReady;
  }

  private rows(
    query: string,
    bindings: SqlStorageValue[] = [],
  ): SqlRow[] {
    return this.sql.exec<SqlRow>(query, ...bindings).toArray();
  }

  private upsert(
    table: "athlete_thresholds"
      | "training_blocks"
      | "coaching_notes"
      | "workouts"
      | "planned_sessions"
      | "rides"
      | "ride_intervals"
      | "ride_peaks"
      | "activity_laps"
      | "daily_pmc"
      | "daily_biometrics"
      | "routes"
      | "provider_connections",
    primaryKey: string,
    values: Record<string, SqlStorageValue>,
    conflictKey = primaryKey,
  ): void {
    const entries = Object.entries(values);
    const columns = entries.map(([column]) => column);
    const placeholders = entries.map(() => "?").join(", ");
    const updates = entries
      .filter(([column]) => column !== primaryKey)
      .map(([column]) => `${column} = excluded.${column}`)
      .join(", ");
    this.sql.exec(
      `INSERT INTO ${table} (${columns.join(", ")})
       VALUES (${placeholders})
       ON CONFLICT(${conflictKey}) DO UPDATE SET ${updates}`,
      ...entries.map(([, value]) => value),
    );
  }

  override async fetch(request: Request): Promise<Response> {
    await this.ready();
    const url = new URL(request.url);
    if (url.pathname === "/health") {
      return new Response(
        JSON.stringify({
          ok: true,
          class: "UserVaultDO",
          userId: this.userId,
          schemaVersion: 1,
        }),
        {
          status: 200,
          headers: { "Content-Type": "application/json; charset=utf-8" },
        },
      );
    }
    return new Response("Not implemented", { status: 501 });
  }

  async setGarminSyncCursor(
    cursor: string | null,
  ): Promise<{ ok: true }> {
    await this.ready();
    this.sql.exec(
      `UPDATE provider_connections
       SET sync_cursor = ?, updated_at = ?
       WHERE provider = 'garmin_personal'`,
      cursor,
      nowIso(),
    );
    return { ok: true };
  }

  async updateGarminConnection(
    metadata: object,
  ): Promise<VaultJsonObject | null> {
    await this.ready();
    const record = isRecord(metadata) ? metadata : {};
    const updates: string[] = [];
    const bindings: SqlStorageValue[] = [];
    for (const [column, keys] of [
      ["last_sync_at", ["last_sync_at", "lastSyncAt"]],
      ["last_error", ["last_error", "lastError"]],
      ["sync_cursor", ["sync_cursor", "syncCursor"]],
    ] as const) {
      if (Object.prototype.hasOwnProperty.call(record, keys[0])
        || Object.prototype.hasOwnProperty.call(record, keys[1])) {
        updates.push(`${column} = ?`);
        bindings.push(readNullableString(record, keys));
      }
    }
    if (updates.length > 0) {
      updates.push("updated_at = ?");
      bindings.push(nowIso(), "garmin_personal");
      this.sql.exec(
        `UPDATE provider_connections SET ${updates.join(", ")}
         WHERE provider = ?`,
        ...bindings,
      );
    }
    return this.getProviderCredentials("garmin_personal");
  }

  async registerStravaOAuthState(
    stateHash: string,
    expiresAt: number,
  ): Promise<{ ok: true }> {
    await this.ready();
    await this.vaultState.storage.put(
      `strava_state:${stateHash}`,
      expiresAt,
    );
    return { ok: true };
  }

  async consumeStravaOAuthState(
    stateHash: string,
  ): Promise<{ ok: true; consumed: boolean }> {
    await this.ready();
    const key = `strava_state:${stateHash}`;
    const expiresAt = await this.vaultState.storage.get<number>(key);
    if (expiresAt === undefined) {
      return { ok: true, consumed: false };
    }
    await this.vaultState.storage.delete(key);
    if (expiresAt < Math.floor(Date.now() / 1000)) {
      return { ok: true, consumed: false };
    }
    return { ok: true, consumed: true };
  }

  async scheduleGarminAlarm(
    delayMs = 100,
  ): Promise<{ ok: true }> {
    await this.ready();
    const delay = Math.max(100, Math.min(300000, Math.floor(delayMs)));
    await this.vaultState.storage.setAlarm(Date.now() + delay);
    return { ok: true };
  }

  async scheduleStravaAlarm(
    delayMs = 30000,
  ): Promise<{ ok: true }> {
    await this.ready();
    const delay = Math.max(100, Math.min(300000, Math.floor(delayMs)));
    await this.vaultState.storage.setAlarm(Date.now() + delay);
    return { ok: true };
  }

  override async alarm(): Promise<void> {
    await this.ready();
    const row = this.rows(
      `SELECT sync_cursor FROM provider_connections
       WHERE provider = 'garmin_personal'`,
    )[0];
    if (row !== undefined && typeof row.sync_cursor === "string") {
      const { syncGarminAlarmTick } = await import(
        "../services/garminSync"
      );
      const result = await syncGarminAlarmTick({
        env: this.env,
        vault: this,
        userId: this.userId,
      });
      if (result?.has_more) {
        await this.scheduleGarminAlarm(100);
      }
      return;
    }
    const pending = this.rows(
      `SELECT ride_uuid FROM rides
       WHERE strava_upload_status = 'pending'
       ORDER BY updated_at ASC LIMIT 1`,
    )[0];
    if (pending === undefined) return;
    const rideUuid = rowString(pending, "ride_uuid");
    if (!rideUuid) return;
    const { uploadFitToStrava } = await import(
      "../services/stravaClient"
    );
    const outcome = await uploadFitToStrava(
      this.env,
      this,
      rideUuid,
    );
    if (outcome?.status === "pending") {
      await this.scheduleStravaAlarm(30000);
    }
  }

  async runAlarmTick(): Promise<{ ok: true }> {
    await this.alarm();
    return { ok: true };
  }

  async getProfile(): Promise<VaultJsonObject> {
    await this.ready();
    const row = this.rows("SELECT * FROM athlete_profile WHERE id = 1")[0];
    if (row === undefined) throw new Error("Athlete profile missing");
    const profile = formatRow(row);
    profile.user_id = this.userId;
    return profile;
  }

  async putProfile(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const current = await this.getProfile();
    const record = isRecord(input) ? input : {};
    const displayName = readString(
      record,
      ["display_name", "displayName"],
      typeof current.display_name === "string" ? current.display_name : "Athlete",
    ).trim();
    const timezone = readString(
      record,
      ["timezone"],
      typeof current.timezone === "string" ? current.timezone : "UTC",
    ).trim();
    const units = readString(
      record,
      ["units"],
      typeof current.units === "string" ? current.units : "metric",
    );
    if (displayName.length === 0 || timezone.length === 0) {
      throw new Error("Profile display name and timezone are required");
    }
    if (units !== "metric" && units !== "imperial") {
      throw new Error("units must be metric or imperial");
    }
    const primarySports = Array.isArray(record.primary_sports)
      ? record.primary_sports.filter(
        (value): value is string => typeof value === "string",
      )
      : Array.isArray(current.primary_sports)
        ? current.primary_sports.filter(
          (value): value is string => typeof value === "string",
        )
        : ["cycling"];
    const features = isRecord(record.features)
      ? record.features
      : isRecord(current.features)
        ? current.features
        : { indoor_trainer: true };
    const defaultRoute = readNullableString(
      input,
      ["default_route_id", "defaultRouteId"],
    );
    this.sql.exec(
      `UPDATE athlete_profile
       SET display_name = ?, timezone = ?, units = ?, primary_sports_json = ?,
           features_json = ?, default_route_id = ?, updated_at = ?
       WHERE id = 1`,
      displayName,
      timezone,
      units,
      JSON.stringify(primarySports),
      JSON.stringify(features),
      defaultRoute,
      nowIso(),
    );
    return this.getProfile();
  }

  async upsertProfile(
    input: object,
  ): Promise<VaultJsonObject> {
    return this.putProfile(input);
  }

  async listThresholds(): Promise<VaultJsonObject[]> {
    await this.ready();
    return this.rows(
      `SELECT * FROM athlete_thresholds
       ORDER BY effective_from DESC, created_at DESC`,
    ).map(formatRow);
  }

  async upsertThreshold(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const effectiveFrom = readString(
      input,
      ["effective_from", "effectiveFrom"],
      "",
    );
    if (!isValidDay(effectiveFrom)) {
      throw new Error("effective_from must be YYYY-MM-DD");
    }
    const ftp = readNullableNumber(input, ["ftp_watts", "ftpWatts"]);
    const pace = readNullableNumber(
      input,
      ["threshold_pace_s_per_km", "thresholdPaceSPerKm"],
    );
    const wPrime = readNullableNumber(input, ["w_prime_j", "wPrimeJ"]);
    if (ftp !== null && (ftp < 50 || ftp > 600)) {
      throw new Error("ftp_watts must be between 50 and 600");
    }
    if (pace !== null && (pace < 120 || pace > 900)) {
      throw new Error("threshold_pace_s_per_km must be between 120 and 900");
    }
    if (wPrime !== null && (wPrime < 2000 || wPrime > 60000)) {
      throw new Error("w_prime_j must be between 2000 and 60000");
    }
    const id = readString(input, ["id"], crypto.randomUUID());
    this.upsert("athlete_thresholds", "id", {
      id,
      effective_from: effectiveFrom,
      ftp_watts: ftp,
      threshold_pace_s_per_km: pace,
      lthr_bpm: readNullableNumber(input, ["lthr_bpm", "lthrBpm"]),
      hrmax_bpm: readNullableNumber(input, ["hrmax_bpm", "hrmaxBpm"]),
      hrrest_bpm: readNullableNumber(input, ["hrrest_bpm", "hrrestBpm"]),
      cp_watts: readNullableNumber(input, ["cp_watts", "cpWatts"]),
      w_prime_j: wPrime,
      weight_kg: readNullableNumber(input, ["weight_kg", "weightKg"]),
      notes: readNullableString(input, ["notes"]),
    });
    const row = this.rows(
      "SELECT * FROM athlete_thresholds WHERE id = ?",
      [id],
    )[0];
    if (row === undefined) throw new Error("Threshold missing after upsert");
    return formatRow(row);
  }

  async createThreshold(
    input: object,
  ): Promise<VaultJsonObject> {
    return this.upsertThreshold(input);
  }

  async deleteThreshold(id: string): Promise<{ ok: true }> {
    await this.ready();
    this.sql.exec("DELETE FROM athlete_thresholds WHERE id = ?", id);
    return { ok: true };
  }

  async listTrainingBlocks(): Promise<VaultJsonObject[]> {
    await this.ready();
    return this.rows(
      `SELECT * FROM training_blocks
       ORDER BY active DESC, start_date DESC`,
    ).map(formatRow);
  }

  async upsertTrainingBlock(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const record = isRecord(input) ? input : {};
    const id = readString(input, ["id"], crypto.randomUUID());
    const name = readString(input, ["name"], "").trim();
    const phase = readString(input, ["phase"], "");
    const startDate = readString(input, ["start_date", "startDate"], "");
    if (name.length === 0) throw new Error("Training block name is required");
    if (!["base", "build", "peak", "taper", "recovery"].includes(phase)) {
      throw new Error("Invalid training block phase");
    }
    if (!isValidDay(startDate)) throw new Error("start_date must be YYYY-MM-DD");
    const weeklyHours = readNumber(
      input,
      ["weekly_hours_target", "weeklyHoursTarget"],
      0,
    );
    if (weeklyHours <= 0 || weeklyHours > 35) {
      throw new Error("weekly_hours_target must be greater than 0 and at most 35");
    }
    const constraints = isRecord(record.constraints) ? record.constraints : {};
    const now = nowIso();
    this.upsert("training_blocks", "id", {
      id,
      name,
      sport: readNullableString(input, ["sport"]),
      goal_event: readNullableString(input, ["goal_event", "goalEvent"]),
      target_date: readNullableString(input, ["target_date", "targetDate"]),
      phase,
      start_date: startDate,
      end_date: readNullableString(input, ["end_date", "endDate"]),
      weekly_hours_target: weeklyHours,
      constraints_json: JSON.stringify(constraints),
      active: readBoolean(input, ["active"], true) ? 1 : 0,
      created_at: now,
      updated_at: now,
    });
    const row = this.rows(
      "SELECT * FROM training_blocks WHERE id = ?",
      [id],
    )[0];
    if (row === undefined) throw new Error("Training block missing after upsert");
    return formatRow(row);
  }

  async deleteTrainingBlock(id: string): Promise<{ ok: true }> {
    await this.ready();
    this.sql.exec("DELETE FROM training_blocks WHERE id = ?", id);
    return { ok: true };
  }

  async listCoachingNotes(
    activeOnly = false,
  ): Promise<VaultJsonObject[]> {
    await this.ready();
    const query = activeOnly
      ? `SELECT * FROM coaching_notes WHERE active = 1
         ORDER BY created_at DESC`
      : `SELECT * FROM coaching_notes
         ORDER BY active DESC, created_at DESC`;
    return this.rows(query).map(formatRow);
  }

  async upsertCoachingNote(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const id = readString(input, ["id"], crypto.randomUUID());
    const category = readString(input, ["category"], "");
    if (
      !["injury", "preference", "response", "equipment", "schedule", "health", "general"]
        .includes(category)
    ) {
      throw new Error("Invalid coaching note category");
    }
    const content = readString(input, ["content"], "").trim();
    if (content.length === 0 || content.length > 1000) {
      throw new Error("content must be between 1 and 1000 characters");
    }
    const now = nowIso();
    this.upsert("coaching_notes", "id", {
      id,
      category,
      sport: readNullableString(input, ["sport"]),
      content,
      active: readBoolean(input, ["active"], true) ? 1 : 0,
      created_at: now,
      updated_at: now,
    });
    const row = this.rows(
      "SELECT * FROM coaching_notes WHERE id = ?",
      [id],
    )[0];
    if (row === undefined) throw new Error("Coaching note missing after upsert");
    return formatRow(row);
  }

  async createCoachingNote(
    input: object,
  ): Promise<VaultJsonObject> {
    return this.upsertCoachingNote(input);
  }

  async archiveCoachingNote(id: string): Promise<{ ok: true }> {
    await this.ready();
    this.sql.exec(
      "UPDATE coaching_notes SET active = 0, updated_at = ? WHERE id = ?",
      nowIso(),
      id,
    );
    return { ok: true };
  }

  async listWorkouts(
    options: object = {},
  ): Promise<VaultJsonObject[]> {
    await this.ready();
    const sport = readNullableString(options, ["sport"]);
    const category = readNullableString(options, ["category"]);
    const bindings: SqlStorageValue[] = [];
    let query = "SELECT * FROM workouts WHERE archived = 0";
    if (sport !== null) {
      query += " AND sport = ?";
      bindings.push(sport);
    }
    if (category !== null) {
      query += " AND category = ?";
      bindings.push(category);
    }
    query += " ORDER BY updated_at DESC";
    return this.rows(query, bindings).map(formatRow);
  }

  async upsertWorkout(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const record = isRecord(input) ? input : {};
    const id = readString(record, ["id"], crypto.randomUUID());
    const spec = record.spec === undefined ? record : record.spec;
    const specRecord = isRecord(spec) ? spec : {};
    const name = readString(
      input,
      ["name"],
      readString(specRecord, ["name"], ""),
    ).trim();
    if (name.length === 0) throw new Error("Workout name is required");
    const duration = readNumber(
      input,
      ["duration_s", "durationS"],
      readNumber(specRecord, ["duration_s", "durationS"], 1),
    );
    const specJson = JSON.stringify(spec);
    if (specJson === undefined) throw new Error("Workout spec is required");
    const now = nowIso();
    this.upsert("workouts", "id", {
      id,
      name,
      description: readString(input, ["description"], ""),
      category: readString(
        input,
        ["category"],
        readString(specRecord, ["category"], "custom"),
      ),
      sport: readString(
        input,
        ["sport"],
        readString(specRecord, ["sport"], "cycling"),
      ),
      spec_json: specJson,
      duration_s: duration,
      predicted_np: readNullableNumber(input, ["predicted_np", "predictedNp"]),
      predicted_if: readNullableNumber(input, ["predicted_if", "predictedIf"]),
      predicted_tss: readNullableNumber(input, ["predicted_tss", "predictedTss"]),
      zone_distribution_json: JSON.stringify(
        isRecord(record.zone_distribution) ? record.zone_distribution : {},
      ),
      version: readNumber(input, ["version"], 1),
      archived: 0,
      created_by: readString(input, ["created_by", "createdBy"], "user"),
      created_at: now,
      updated_at: now,
    });
    const row = this.rows(
      "SELECT * FROM workouts WHERE id = ?",
      [id],
    )[0];
    if (row === undefined) throw new Error("Workout missing after upsert");
    return formatRow(row);
  }

  async getWorkout(id: string): Promise<VaultJsonObject | null> {
    await this.ready();
    const row = this.rows(
      "SELECT * FROM workouts WHERE id = ? AND archived = 0",
      [id],
    )[0];
    return row === undefined ? null : formatRow(row);
  }

  async createWorkout(
    input: object,
  ): Promise<VaultJsonObject> {
    return this.upsertWorkout(input);
  }

  async archiveWorkout(id: string): Promise<{ ok: true }> {
    await this.ready();
    this.sql.exec(
      "UPDATE workouts SET archived = 1, updated_at = ? WHERE id = ?",
      nowIso(),
      id,
    );
    return { ok: true };
  }

  async listPlannedSessions(
    startDate?: string,
    endDate?: string,
  ): Promise<VaultJsonObject[]> {
    await this.ready();
    let query = "SELECT * FROM planned_sessions";
    const bindings: SqlStorageValue[] = [];
    if (startDate !== undefined && endDate !== undefined) {
      query += " WHERE scheduled_date >= ? AND scheduled_date <= ?";
      bindings.push(startDate, endDate);
    }
    query += " ORDER BY scheduled_date ASC";
    return this.rows(query, bindings).map(formatRow);
  }

  async scheduleSession(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const id = readString(input, ["id"], crypto.randomUUID());
    const scheduledDate = readString(
      input,
      ["scheduled_date", "scheduledDate"],
      "",
    );
    const workoutId = readString(input, ["workout_id", "workoutId"], "");
    if (!isValidDay(scheduledDate)) {
      throw new Error("scheduled_date must be YYYY-MM-DD");
    }
    if (workoutId.length === 0) throw new Error("workout_id is required");
    const status = readString(input, ["status"], "planned");
    if (!["planned", "completed", "skipped"].includes(status)) {
      throw new Error("Invalid planned session status");
    }
    const now = nowIso();
    this.upsert("planned_sessions", "id", {
      id,
      scheduled_date: scheduledDate,
      workout_id: workoutId,
      status,
      coach_rationale: readString(
        input,
        ["coach_rationale", "coachRationale"],
        "",
      ),
      completed_ride_uuid: readNullableString(
        input,
        ["completed_ride_uuid", "completedRideUuid"],
      ),
      created_at: now,
      updated_at: now,
    });
    const row = this.rows(
      "SELECT * FROM planned_sessions WHERE id = ?",
      [id],
    )[0];
    if (row === undefined) throw new Error("Planned session missing after upsert");
    return formatRow(row);
  }

  async scheduleBatch(
    input: object,
  ): Promise<Record<string, unknown>> {
    await this.ready();
    const record = isRecord(input) ? input : {};
    const sessions = Array.isArray(record.sessions) ? record.sessions : [];
    const dryRun = readBoolean(record, ["dry_run", "dryRun"], false);
    if (sessions.length < 1 || sessions.length > 50) {
      throw new Error("sessions must contain 1..=50 entries");
    }

    const errors: Array<{ index: number; error: string }> = [];
    const occupiedDates = new Set<string>();
    const prepared: Array<{
      index: number;
      scheduledDate: string;
      workoutId: string;
      coachRationale: string;
      replaceExisting: boolean;
      predictedTss: number;
    }> = [];

    for (let index = 0; index < sessions.length; index += 1) {
      const session = sessions[index];
      if (!isRecord(session)) {
        errors.push({ index, error: "session must be an object" });
        continue;
      }
      const scheduledDate = readString(
        session,
        ["scheduled_date", "scheduledDate"],
        "",
      );
      const workoutId = readString(session, ["workout_id", "workoutId"], "");
      if (!isValidDay(scheduledDate) || workoutId.length === 0) {
        errors.push({
          index,
          error: "scheduled_date and workout_id are required",
        });
        continue;
      }
      const workout = this.rows(
        "SELECT * FROM workouts WHERE id = ? AND archived = 0",
        [workoutId],
      )[0];
      if (workout === undefined) {
        errors.push({
          index,
          error: `Workout not found: ${workoutId}`,
        });
        continue;
      }
      const replaceExisting = readBoolean(
        session,
        ["replace_existing", "replaceExisting"],
        false,
      );
      const existing = this.rows(
        `SELECT id FROM planned_sessions
         WHERE scheduled_date = ? AND status = 'planned'
         LIMIT 1`,
        [scheduledDate],
      )[0];
      if (!replaceExisting
        && (existing !== undefined || occupiedDates.has(scheduledDate))) {
        errors.push({
          index,
          error: "A planned session already exists on that date; set replace_existing=true to overwrite",
        });
        continue;
      }
      occupiedDates.add(scheduledDate);
      prepared.push({
        index,
        scheduledDate,
        workoutId,
        coachRationale: readString(
          session,
          ["coach_rationale", "coachRationale"],
          "",
        ),
        replaceExisting,
        predictedTss: readNumber(
          workout,
          ["predicted_tss", "predictedTss"],
          0,
        ),
      });
    }

    if (errors.length > 0) {
      return {
        dry_run: dryRun,
        scheduled: false,
        sessions: [],
        errors,
      };
    }

    if (dryRun) {
      const results = prepared.map((item) => {
        const pmc = this.rows(
          "SELECT * FROM daily_pmc WHERE day = ?",
          [item.scheduledDate],
        )[0];
        return {
          index: item.index,
          dry_run: true,
          scheduled: false,
          would_schedule: true,
          scheduled_date: item.scheduledDate,
          workout_id: item.workoutId,
          replace_existing: item.replaceExisting,
          warnings: [],
          projected_pmc_on_date: pmc ? formatRow(pmc) : null,
        };
      });
      return {
        dry_run: true,
        scheduled: false,
        sessions: results,
        errors: [],
      };
    }

    const createdIds: string[] = [];
    this.vaultState.storage.transactionSync(() => {
      for (const item of prepared) {
        if (item.replaceExisting) {
          this.sql.exec(
            `DELETE FROM planned_sessions
             WHERE scheduled_date = ? AND status = 'planned'`,
            item.scheduledDate,
          );
        }
        const id = crypto.randomUUID();
        const now = nowIso();
        this.upsert("planned_sessions", "id", {
          id,
          scheduled_date: item.scheduledDate,
          workout_id: item.workoutId,
          status: "planned",
          coach_rationale: item.coachRationale,
          completed_ride_uuid: null,
          created_at: now,
          updated_at: now,
        });
        createdIds.push(id);
      }
    });

    const results = prepared.map((item) => {
      const pmc = this.rows(
        "SELECT * FROM daily_pmc WHERE day = ?",
        [item.scheduledDate],
      )[0];
      return {
        index: item.index,
        scheduled: true,
        session_id: createdIds[item.index] ?? null,
        scheduled_date: item.scheduledDate,
        workout_id: item.workoutId,
        warnings: [],
        projected_pmc_on_date: pmc ? formatRow(pmc) : null,
      };
    });
    return {
      dry_run: false,
      scheduled: true,
      sessions: results,
      errors: [],
    };
  }

  async patchSession(
    id: string,
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const status = readNullableString(input, ["status"]);
    if (
      status !== null
      && !["planned", "completed", "skipped"].includes(status)
    ) {
      throw new Error("Invalid planned session status");
    }
    const updates: string[] = [];
    const bindings: SqlStorageValue[] = [];
    if (Object.prototype.hasOwnProperty.call(input, "scheduled_date")) {
      updates.push("scheduled_date = ?");
      bindings.push(readString(input, ["scheduled_date"], ""));
    }
    if (status !== null) {
      updates.push("status = ?");
      bindings.push(status);
      if (status !== "completed") updates.push("completed_ride_uuid = NULL");
    }
    if (Object.prototype.hasOwnProperty.call(input, "coach_rationale")) {
      updates.push("coach_rationale = ?");
      bindings.push(readString(input, ["coach_rationale"], ""));
    }
    if (updates.length === 0) throw new Error("No planned session fields to update");
    updates.push("updated_at = ?");
    bindings.push(nowIso(), id);
    this.sql.exec(
      `UPDATE planned_sessions SET ${updates.join(", ")} WHERE id = ?`,
      ...bindings,
    );
    const row = this.rows(
      "SELECT * FROM planned_sessions WHERE id = ?",
      [id],
    )[0];
    if (row === undefined) throw new Error("Planned session not found");
    return formatRow(row);
  }

  async deleteSession(id: string): Promise<{ ok: true }> {
    await this.ready();
    this.sql.exec("DELETE FROM planned_sessions WHERE id = ?", id);
    return { ok: true };
  }

  async listRides(
    options: object = {},
  ): Promise<VaultJsonObject[]> {
    await this.ready();
    const sport = readNullableString(options, ["sport"]);
    const bindings: SqlStorageValue[] = [];
    let query = "SELECT * FROM rides";
    if (sport !== null && sport !== "all") {
      query += " WHERE sport = ?";
      bindings.push(sport);
    }
    query += " ORDER BY ride_day DESC, started_at DESC";
    return this.rows(query, bindings).map(formatRow);
  }

  async upsertRide(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const rideUuid = readString(input, ["ride_uuid", "rideUuid"], "");
    if (rideUuid.length === 0) throw new Error("ride_uuid is required");
    const rideDay = readString(
      input,
      ["ride_day", "rideDay"],
      nowIso().slice(0, 10),
    );
    if (!isValidDay(rideDay)) throw new Error("ride_day must be YYYY-MM-DD");
    const record = isRecord(input) ? input : {};
    const jsonValue = (
      keys: readonly string[],
      fallback: string,
    ): string => {
      for (const key of keys) {
        if (Object.prototype.hasOwnProperty.call(record, key)) {
          const serialized = JSON.stringify(record[key]);
          return serialized === undefined ? fallback : serialized;
        }
      }
      return fallback;
    };
    this.upsert("rides", "ride_uuid", {
      ride_uuid: rideUuid,
      name: readString(input, ["name"], "Ride"),
      source: readString(input, ["source"], "indoor_bridge"),
      workout_id: readNullableString(input, ["workout_id", "workoutId"]),
      started_at: readString(input, ["started_at", "startedAt"], nowIso()),
      ride_day: rideDay,
      r2_fit_key: readString(
        input,
        ["r2_fit_key", "r2FitKey"],
        `users/${this.userId}/fits/${rideUuid}.fit`,
      ),
      fit_bytes: readNumber(input, ["fit_bytes", "fitBytes"], 0),
      duration_s: readNumber(input, ["duration_s", "durationS"], 0),
      elapsed_s: readNumber(input, ["elapsed_s", "elapsedS"], 0),
      work_kj: readNumber(input, ["work_kj", "workKj"], 0),
      avg_power: readNullableNumber(input, ["avg_power", "avgPower"]),
      np_watts: readNullableNumber(input, ["np_watts", "npWatts"]),
      intensity_factor: readNullableNumber(input, ["intensity_factor", "intensityFactor"]),
      tss: readNumber(input, ["tss"], 0),
      variability_index: readNullableNumber(input, ["variability_index", "variabilityIndex"]),
      avg_hr: readNullableNumber(input, ["avg_hr", "avgHr"]),
      max_hr: readNullableNumber(input, ["max_hr", "maxHr"]),
      efficiency_factor: readNullableNumber(input, ["efficiency_factor", "efficiencyFactor"]),
      pw_hr_decoupling: readNullableNumber(input, ["pw_hr_decoupling", "pwHrDecoupling"]),
      hrr_60s: readNullableNumber(input, ["hrr_60s", "hrr60s"]),
      time_gt_90_hrmax_s: readNumber(
        input,
        ["time_gt_90_hrmax_s", "timeGt90HrmaxS"],
        0,
      ),
      avg_cadence: readNullableNumber(input, ["avg_cadence", "avgCadence"]),
      compliance_pct: readNullableNumber(input, ["compliance_pct", "compliancePct"]),
      power_zones_json: jsonValue(["power_zones_json", "powerZones"], "{}"),
      hr_zones_json: jsonValue(["hr_zones_json", "hrZones"], "{}"),
      quality_flags_json: jsonValue(["quality_flags_json", "qualityFlags"], "{}"),
      ftp_snapshot: readNumber(input, ["ftp_snapshot", "ftpSnapshot"], 200),
      lthr_snapshot: readNullableNumber(input, ["lthr_snapshot", "lthrSnapshot"]),
      hrmax_snapshot: readNullableNumber(input, ["hrmax_snapshot", "hrmaxSnapshot"]),
      weight_kg_snapshot: readNullableNumber(input, ["weight_kg_snapshot", "weightKgSnapshot"]),
      rpe: readNullableNumber(input, ["rpe"]),
      feel: readNullableNumber(input, ["feel"]),
      notes: readString(input, ["notes"], ""),
      strava_upload_status: readString(
        input,
        ["strava_upload_status", "stravaUploadStatus"],
        "not_connected",
      ),
      strava_upload_id: readNullableString(
        input,
        ["strava_upload_id", "stravaUploadId"],
      ),
      strava_activity_id: readNullableString(
        input,
        ["strava_activity_id", "stravaActivityId"],
      ),
      strava_error: readNullableString(input, ["strava_error", "stravaError"]),
      sport: readString(input, ["sport"], "cycling"),
      sub_sport: readNullableString(input, ["sub_sport", "subSport"]),
      external_provider: readNullableString(input, ["external_provider", "externalProvider"]),
      external_id: readNullableString(input, ["external_id", "externalId"]),
      distance_m: readNullableNumber(input, ["distance_m", "distanceM"]),
      elevation_gain_m: readNullableNumber(input, ["elevation_gain_m", "elevationGainM"]),
      elevation_loss_m: readNullableNumber(input, ["elevation_loss_m", "elevationLossM"]),
      avg_pace_s_per_km: readNullableNumber(
        input,
        ["avg_pace_s_per_km", "avgPaceSPerKm"],
      ),
      gap_s_per_km: readNullableNumber(input, ["gap_s_per_km", "gapSPerKm"]),
      pa_hr_decoupling: readNullableNumber(
        input,
        ["pa_hr_decoupling", "paHrDecoupling"],
      ),
      running_dynamics_json: jsonValue(
        ["running_dynamics_json", "runningDynamics"],
        "{}",
      ),
      threshold_pace_snapshot: readNullableNumber(
        input,
        ["threshold_pace_snapshot", "thresholdPaceSnapshot"],
      ),
      updated_at: nowIso(),
    });
    const row = this.rows(
      "SELECT * FROM rides WHERE ride_uuid = ?",
      [rideUuid],
    )[0];
    if (row === undefined) throw new Error("Ride missing after upsert");
    return formatRow(row);
  }

  async getRide(
    rideUuid: string,
  ): Promise<VaultJsonObject | null> {
    await this.ready();
    const row = this.rows(
      "SELECT * FROM rides WHERE ride_uuid = ?",
      [rideUuid],
    )[0];
    return row === undefined ? null : formatRow(row);
  }

  async getRideDetail(
    rideUuid: string,
  ): Promise<VaultRideDetail | null> {
    await this.ready();
    const ride = await this.getRide(rideUuid);
    if (ride === null) return null;
    return {
      ride,
      intervals: this.rows(
        "SELECT * FROM ride_intervals WHERE ride_uuid = ? ORDER BY step_index",
        [rideUuid],
      ).map(formatRow),
      peaks: this.rows(
        "SELECT * FROM ride_peaks WHERE ride_uuid = ? ORDER BY duration_s",
        [rideUuid],
      ).map(formatRow),
      laps: this.rows(
        "SELECT * FROM activity_laps WHERE ride_uuid = ? ORDER BY lap_index",
        [rideUuid],
      ).map(formatRow),
    };
  }

  async patchRide(
    rideUuid: string,
    input: object,
  ): Promise<VaultJsonObject | null> {
    await this.ready();
    const updates: string[] = [];
    const bindings: SqlStorageValue[] = [];
    if (Object.prototype.hasOwnProperty.call(input, "name")) {
      updates.push("name = ?");
      bindings.push(readString(input, ["name"], "Ride"));
    }
    if (Object.prototype.hasOwnProperty.call(input, "notes")) {
      updates.push("notes = ?");
      bindings.push(readString(input, ["notes"], ""));
    }
    if (Object.prototype.hasOwnProperty.call(input, "rpe")) {
      updates.push("rpe = ?");
      bindings.push(readNullableNumber(input, ["rpe"]));
    }
    if (Object.prototype.hasOwnProperty.call(input, "feel")) {
      updates.push("feel = ?");
      bindings.push(readNullableNumber(input, ["feel"]));
    }
    if (Object.prototype.hasOwnProperty.call(input, "strava_upload_status")
      || Object.prototype.hasOwnProperty.call(input, "stravaUploadStatus")) {
      const status = readString(
        input,
        ["strava_upload_status", "stravaUploadStatus"],
        "not_connected",
      );
      if (!["not_connected", "pending", "uploaded", "failed", "skipped"].includes(status)) {
        throw new Error("Invalid Strava upload status");
      }
      updates.push("strava_upload_status = ?");
      bindings.push(status);
    }
    if (Object.prototype.hasOwnProperty.call(input, "strava_upload_id")
      || Object.prototype.hasOwnProperty.call(input, "stravaUploadId")) {
      updates.push("strava_upload_id = ?");
      bindings.push(readNullableString(input, ["strava_upload_id", "stravaUploadId"]));
    }
    if (Object.prototype.hasOwnProperty.call(input, "strava_activity_id")
      || Object.prototype.hasOwnProperty.call(input, "stravaActivityId")) {
      updates.push("strava_activity_id = ?");
      bindings.push(readNullableString(input, ["strava_activity_id", "stravaActivityId"]));
    }
    if (Object.prototype.hasOwnProperty.call(input, "strava_error")
      || Object.prototype.hasOwnProperty.call(input, "stravaError")) {
      updates.push("strava_error = ?");
      bindings.push(readNullableString(input, ["strava_error", "stravaError"]));
    }
    if (updates.length === 0) return this.getRide(rideUuid);
    updates.push("updated_at = ?");
    bindings.push(nowIso(), rideUuid);
    this.sql.exec(
      `UPDATE rides SET ${updates.join(", ")} WHERE ride_uuid = ?`,
      ...bindings,
    );
    return this.getRide(rideUuid);
  }

  async deleteRide(rideUuid: string): Promise<{ ok: true }> {
    await this.ready();
    this.sql.exec("DELETE FROM rides WHERE ride_uuid = ?", rideUuid);
    return { ok: true };
  }

  async upsertRideIntervals(
    rideUuid: string,
    intervals: object[],
  ): Promise<VaultJsonObject[]> {
    await this.ready();
    this.sql.exec("DELETE FROM ride_intervals WHERE ride_uuid = ?", rideUuid);
    for (let index = 0; index < intervals.length; index += 1) {
      const value = intervals[index];
      if (!isRecord(value)) continue;
      this.sql.exec(
        `INSERT INTO ride_intervals (
          ride_uuid, step_index, label, mode, is_work_interval,
          planned_duration_s, actual_duration_s, target_watts,
          actual_avg_watts, pct_of_target, avg_hr, max_hr, hr_drift_bpm,
          avg_cadence, erg_bias_pct, status
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
        rideUuid,
        readNumber(value, ["step_index", "stepIndex"], index),
        readString(value, ["label"], ""),
        readString(value, ["mode"], "erg"),
        readBoolean(value, ["is_work_interval", "isWorkInterval"]) ? 1 : 0,
        readNumber(value, ["planned_duration_s", "plannedDurationS"], 0),
        readNumber(value, ["actual_duration_s", "actualDurationS"], 0),
        readNullableNumber(value, ["target_watts", "targetWatts"]),
        readNullableNumber(value, ["actual_avg_watts", "actualAvgWatts"]),
        readNullableNumber(value, ["pct_of_target", "pctOfTarget"]),
        readNullableNumber(value, ["avg_hr", "avgHr"]),
        readNullableNumber(value, ["max_hr", "maxHr"]),
        readNullableNumber(value, ["hr_drift_bpm", "hrDriftBpm"]),
        readNullableNumber(value, ["avg_cadence", "avgCadence"]),
        readNumber(value, ["erg_bias_pct", "ergBiasPct"], 100),
        readString(value, ["status"], "completed"),
      );
    }
    return this.rows(
      "SELECT * FROM ride_intervals WHERE ride_uuid = ? ORDER BY step_index",
      [rideUuid],
    ).map(formatRow);
  }

  async upsertRidePeaks(
    rideUuid: string,
    peaks: object[],
  ): Promise<VaultJsonObject[]> {
    await this.ready();
    this.sql.exec("DELETE FROM ride_peaks WHERE ride_uuid = ?", rideUuid);
    for (const value of peaks) {
      if (!isRecord(value)) continue;
      const duration = readNumber(value, ["duration_s", "durationS"], 0);
      const watts = readNumber(value, ["watts"], -1);
      if (![5, 15, 30, 60, 120, 300, 480, 720, 1200, 1800, 3600].includes(duration)) {
        throw new Error("Invalid MMP duration");
      }
      this.upsert("ride_peaks", "ride_uuid", {
        ride_uuid: rideUuid,
        duration_s: duration,
        watts,
        w_per_kg: readNullableNumber(value, ["w_per_kg", "wPerKg"]),
      }, "ride_uuid, duration_s");
    }
    return this.rows(
      "SELECT * FROM ride_peaks WHERE ride_uuid = ? ORDER BY duration_s",
      [rideUuid],
    ).map(formatRow);
  }

  async upsertActivityLaps(
    rideUuid: string,
    laps: object[],
  ): Promise<VaultJsonObject[]> {
    await this.ready();
    this.sql.exec("DELETE FROM activity_laps WHERE ride_uuid = ?", rideUuid);
    for (let index = 0; index < laps.length; index += 1) {
      const value = laps[index];
      if (!isRecord(value)) continue;
      this.sql.exec(
        `INSERT INTO activity_laps (
          ride_uuid, lap_index, duration_s, distance_m,
          avg_pace_s_per_km, gap_s_per_km, avg_power, avg_hr,
          max_hr, avg_cadence, elevation_gain_m, elevation_loss_m
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
        rideUuid,
        readNumber(value, ["lap_index", "lapIndex"], index),
        readNumber(value, ["duration_s", "durationS"], 0),
        readNullableNumber(value, ["distance_m", "distanceM"]),
        readNullableNumber(value, ["avg_pace_s_per_km", "avgPaceSPerKm"]),
        readNullableNumber(value, ["gap_s_per_km", "gapSPerKm"]),
        readNullableNumber(value, ["avg_power", "avgPower"]),
        readNullableNumber(value, ["avg_hr", "avgHr"]),
        readNullableNumber(value, ["max_hr", "maxHr"]),
        readNullableNumber(value, ["avg_cadence", "avgCadence"]),
        readNullableNumber(value, ["elevation_gain_m", "elevationGainM"]),
        readNullableNumber(value, ["elevation_loss_m", "elevationLossM"]),
      );
    }
    return this.rows(
      "SELECT * FROM activity_laps WHERE ride_uuid = ? ORDER BY lap_index",
      [rideUuid],
    ).map(formatRow);
  }

  async listPmc(
    startDay?: string,
    endDay?: string,
  ): Promise<VaultJsonObject[]> {
    await this.ready();
    let query = "SELECT * FROM daily_pmc";
    const bindings: SqlStorageValue[] = [];
    if (startDay !== undefined && endDay !== undefined) {
      query += " WHERE day >= ? AND day <= ?";
      bindings.push(startDay, endDay);
    }
    query += " ORDER BY day ASC";
    return this.rows(query, bindings).map(formatRow);
  }

  async upsertPmc(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const day = readString(input, ["day"], "");
    if (!isValidDay(day)) throw new Error("day must be YYYY-MM-DD");
    this.upsert("daily_pmc", "day", {
      day,
      total_tss: readNumber(input, ["total_tss", "totalTss"]),
      ctl: readNumber(input, ["ctl"]),
      atl: readNumber(input, ["atl"]),
      tsb: readNumber(input, ["tsb"]),
      ramp_rate_7d: readNumber(input, ["ramp_rate_7d", "rampRate7d"]),
      updated_at: nowIso(),
    });
    const row = this.rows(
      "SELECT * FROM daily_pmc WHERE day = ?",
      [day],
    )[0];
    if (row === undefined) throw new Error("PMC point missing after upsert");
    return formatRow(row);
  }

  async listDailyBiometrics(
    startDay?: string,
    endDay?: string,
  ): Promise<VaultJsonObject[]> {
    await this.ready();
    let query = "SELECT * FROM daily_biometrics";
    const bindings: SqlStorageValue[] = [];
    if (startDay !== undefined && endDay !== undefined) {
      query += " WHERE day >= ? AND day <= ?";
      bindings.push(startDay, endDay);
    }
    query += " ORDER BY day DESC";
    return this.rows(query, bindings).map(formatRow);
  }

  async upsertDailyBiometrics(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const record = isRecord(input) ? input : {};
    const day = readString(input, ["day"], "");
    if (!isValidDay(day)) throw new Error("day must be YYYY-MM-DD");
    let raw = isRecord(record.raw)
      ? record.raw
      : isRecord(record.raw_json)
        ? record.raw_json
        : {};
    const incomingSource = readString(
      input,
      ["source"],
      "garmin_personal",
    );
    const existing = this.rows(
      "SELECT * FROM daily_biometrics WHERE day = ?",
      [day],
    )[0];
    let hrv = readNullableNumber(input, ["hrv_rmssd_ms", "hrvRmssdMs"]);
    let restingHr = readNullableNumber(
      input,
      ["resting_hr_bpm", "restingHrBpm"],
    );
    let source = incomingSource;
    if (existing
      && rowString(existing, "source") === "polar_h10"
      && incomingSource === "garmin_personal") {
      hrv = typeof existing.hrv_rmssd_ms === "number"
        ? existing.hrv_rmssd_ms
        : hrv;
      restingHr = typeof existing.resting_hr_bpm === "number"
        ? existing.resting_hr_bpm
        : restingHr;
      source = "polar_h10";
      const existingRaw = parseJson(existing.raw_json);
      if (isRecord(existingRaw)) raw = existingRaw;
    }
    this.upsert("daily_biometrics", "day", {
      day,
      hrv_rmssd_ms: hrv,
      hrv_status: readNullableString(input, ["hrv_status", "hrvStatus"]),
      resting_hr_bpm: restingHr,
      sleep_duration_s: readNullableNumber(input, ["sleep_duration_s", "sleepDurationS"]),
      sleep_deep_s: readNullableNumber(input, ["sleep_deep_s", "sleepDeepS"]),
      sleep_rem_s: readNullableNumber(input, ["sleep_rem_s", "sleepRemS"]),
      sleep_light_s: readNullableNumber(input, ["sleep_light_s", "sleepLightS"]),
      sleep_awake_s: readNullableNumber(input, ["sleep_awake_s", "sleepAwakeS"]),
      sleep_score: readNullableNumber(input, ["sleep_score", "sleepScore"]),
      body_battery_high: readNullableNumber(input, ["body_battery_high", "bodyBatteryHigh"]),
      body_battery_low: readNullableNumber(input, ["body_battery_low", "bodyBatteryLow"]),
      body_battery_charged: readNullableNumber(input, ["body_battery_charged", "bodyBatteryCharged"]),
      stress_avg: readNullableNumber(input, ["stress_avg", "stressAvg"]),
      steps: readNullableNumber(input, ["steps"]),
      spo2_avg: readNullableNumber(input, ["spo2_avg", "spo2Avg"]),
      weight_kg: readNullableNumber(input, ["weight_kg", "weightKg"]),
      cycle_phase: readNullableString(input, ["cycle_phase", "cyclePhase"]),
      raw_json: JSON.stringify(raw),
      source,
      updated_at: nowIso(),
    });
    const row = this.rows(
      "SELECT * FROM daily_biometrics WHERE day = ?",
      [day],
    )[0];
    if (row === undefined) throw new Error("Biometrics missing after upsert");
    return formatRow(row);
  }

  async listRoutes(): Promise<VaultJsonObject[]> {
    await this.ready();
    return this.rows(
      "SELECT * FROM routes ORDER BY created_at DESC",
    ).map(formatRow);
  }

  async upsertRoute(
    input: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    const id = readString(input, ["id"], crypto.randomUUID());
    const name = readString(input, ["name"], "").trim();
    const source = readString(input, ["source"], "");
    const distance = readNumber(input, ["distance_m", "distanceM"], 0);
    const pointCount = readNumber(input, ["point_count", "pointCount"], 0);
    if (name.length === 0) throw new Error("Route name is required");
    if (!["gpx", "fit_extract", "preset"].includes(source)) {
      throw new Error("Invalid route source");
    }
    if (distance <= 0) throw new Error("distance_m must be greater than 0");
    if (!Number.isInteger(pointCount) || pointCount < 2) {
      throw new Error("point_count must be at least 2");
    }
    this.upsert("routes", "id", {
      id,
      name,
      source,
      distance_m: distance,
      total_ascent_m: readNumber(input, ["total_ascent_m", "totalAscentM"]),
      max_grade_pct: readNumber(input, ["max_grade_pct", "maxGradePct"]),
      point_count: pointCount,
      r2_route_key: readString(input, ["r2_route_key", "r2RouteKey"]),
      created_at: nowIso(),
    });
    const row = this.rows(
      "SELECT * FROM routes WHERE id = ?",
      [id],
    )[0];
    if (row === undefined) throw new Error("Route missing after upsert");
    return formatRow(row);
  }

  async deleteRoute(id: string): Promise<{ ok: true }> {
    await this.ready();
    this.sql.exec("DELETE FROM routes WHERE id = ?", id);
    return { ok: true };
  }

  async setProviderCredentials(
    providerOrInput: string | object,
    credentialsOrOptions?: object,
    maybeMetadata?: object,
  ): Promise<VaultJsonObject> {
    await this.ready();
    let provider: string;
    let credentials: VaultJsonValue | undefined;
    let metadata: VaultJsonObject;
    if (typeof providerOrInput === "string") {
      provider = providerOrInput;
      credentials = isVaultJsonValue(credentialsOrOptions)
        ? credentialsOrOptions
        : undefined;
      metadata = isRecord(maybeMetadata) ? maybeMetadata : {};
    } else {
      const record = isRecord(providerOrInput) ? providerOrInput : {};
      provider = readString(record, ["provider"], "");
      credentials = Object.prototype.hasOwnProperty.call(record, "credentials")
        ? isVaultJsonValue(record.credentials)
          ? record.credentials
          : undefined
        : isVaultJsonValue(record)
          ? record
          : undefined;
      metadata = isRecord(record.metadata) ? record.metadata : record;
    }
    if (provider !== "strava" && provider !== "garmin_personal") {
      throw new Error("Invalid provider");
    }
    if (credentials === undefined) {
      throw new Error("Provider credentials are required");
    }
    const encrypted = await encryptProviderCredentialsV2(
      this.env,
      this.userId,
      provider,
      credentials,
    );
    const existing = this.rows(
      "SELECT * FROM provider_connections WHERE provider = ?",
      [provider],
    )[0];
    const existingExpires = typeof existing?.expires_at === "number"
      ? existing.expires_at
      : null;
    const hasMetadata = (keys: readonly string[]): boolean =>
      keys.some((key) => Object.prototype.hasOwnProperty.call(metadata, key));
    const expiresAt = hasMetadata(["expires_at", "expiresAt"])
      ? readNullableNumber(metadata, ["expires_at", "expiresAt"])
      : existingExpires;
    const scope = hasMetadata(["scope"])
      ? readString(metadata, ["scope"], "")
      : existing ? rowString(existing, "scope") : "";
    const externalAthleteId = hasMetadata([
      "external_athlete_id",
      "externalAthleteId",
    ])
      ? readNullableString(metadata, ["external_athlete_id", "externalAthleteId"])
      : existing ? rowString(existing, "external_athlete_id") || null : null;
    const lastSyncAt = hasMetadata(["last_sync_at", "lastSyncAt"])
      ? readNullableString(metadata, ["last_sync_at", "lastSyncAt"])
      : existing ? rowString(existing, "last_sync_at") || null : null;
    const syncCursor = hasMetadata(["sync_cursor", "syncCursor"])
      ? readNullableString(metadata, ["sync_cursor", "syncCursor"])
      : existing ? rowString(existing, "sync_cursor") || null : null;
    const lastError = hasMetadata(["last_error", "lastError"])
      ? readNullableString(metadata, ["last_error", "lastError"])
      : existing ? rowString(existing, "last_error") || null : null;
    this.upsert("provider_connections", "provider", {
      provider,
      credentials_encrypted: encrypted,
      expires_at: expiresAt,
      scope,
      external_athlete_id: externalAthleteId,
      last_sync_at: lastSyncAt,
      sync_cursor: syncCursor,
      last_error: lastError,
      updated_at: nowIso(),
    });
    return (await this.getProviderCredentials(provider)) ?? {};
  }

  async getProviderCredentials(
    provider: string,
  ): Promise<VaultJsonObject | null> {
    await this.ready();
    if (provider !== "strava" && provider !== "garmin_personal") {
      throw new Error("Invalid provider");
    }
    const row = this.rows(
      "SELECT * FROM provider_connections WHERE provider = ?",
      [provider],
    )[0];
    if (row === undefined) return null;
    const encrypted = rowString(row, "credentials_encrypted");
    const credentials: unknown = await decryptProviderCredentialsV2(
      this.env,
      this.userId,
      provider,
      encrypted,
    );
    const result = formatRow(row);
    delete result.credentials_encrypted;
    result.credentials = isVaultJsonValue(credentials) ? credentials : null;
    return result;
  }

  async listProviderCredentials(): Promise<VaultJsonObject[]> {
    await this.ready();
    const rows = this.rows(
      "SELECT * FROM provider_connections ORDER BY provider",
    );
    const result: VaultJsonObject[] = [];
    for (const row of rows) {
      const provider = rowString(row, "provider");
      const connection = await this.getProviderCredentials(provider);
      if (connection !== null) result.push(connection);
    }
    return result;
  }

  async deleteProviderCredentials(
    provider: string,
  ): Promise<{ ok: true }> {
    await this.ready();
    this.sql.exec(
      "DELETE FROM provider_connections WHERE provider = ?",
      provider,
    );
    return { ok: true };
  }

  async exportAll(): Promise<VaultExport> {
    await this.ready();
    const profileRow = this.rows(
      "SELECT * FROM athlete_profile WHERE id = 1",
    )[0];
    const profile = profileRow === undefined ? null : formatRow(profileRow);
    if (profile !== null) profile.user_id = this.userId;
    const providerConnections: VaultJsonObject[] = [];
    for (const row of this.rows(
      "SELECT * FROM provider_connections ORDER BY provider",
    )) {
      const provider = rowString(row, "provider");
      const connection = await this.getProviderCredentials(provider);
      if (connection !== null) {
        const exported = formatRow(row);
        exported.credentials = connection.credentials ?? null;
        providerConnections.push(exported);
      }
    }
    return {
      schema_version: 1,
      user_id: this.userId,
      athlete_profile: profile,
      athlete_thresholds: this.rows(
        "SELECT * FROM athlete_thresholds",
      ).map(formatRow),
      training_blocks: this.rows(
        "SELECT * FROM training_blocks",
      ).map(formatRow),
      coaching_notes: this.rows(
        "SELECT * FROM coaching_notes",
      ).map(formatRow),
      workouts: this.rows(
        "SELECT * FROM workouts",
      ).map(formatRow),
      planned_sessions: this.rows(
        "SELECT * FROM planned_sessions",
      ).map(formatRow),
      rides: this.rows(
        "SELECT * FROM rides",
      ).map(formatRow),
      ride_intervals: this.rows(
        "SELECT * FROM ride_intervals",
      ).map(formatRow),
      ride_peaks: this.rows(
        "SELECT * FROM ride_peaks",
      ).map(formatRow),
      activity_laps: this.rows(
        "SELECT * FROM activity_laps",
      ).map(formatRow),
      daily_pmc: this.rows(
        "SELECT * FROM daily_pmc",
      ).map(formatRow),
      daily_biometrics: this.rows(
        "SELECT * FROM daily_biometrics",
      ).map(formatRow),
      routes: this.rows(
        "SELECT * FROM routes",
      ).map(formatRow),
      provider_connections: providerConnections,
    };
  }

  async deleteAll(): Promise<{ ok: true }> {
    await this.ready();
    for (const table of [
      "ride_intervals",
      "ride_peaks",
      "activity_laps",
      "planned_sessions",
      "rides",
      "workouts",
      "coaching_notes",
      "training_blocks",
      "athlete_thresholds",
      "daily_pmc",
      "daily_biometrics",
      "routes",
      "provider_connections",
    ]) {
      this.sql.exec(`DELETE FROM ${table}`);
    }
    this.sql.exec("DELETE FROM athlete_profile");
    const now = nowIso();
    this.sql.exec(
      `INSERT INTO athlete_profile (
        id, display_name, timezone, units, primary_sports_json,
        features_json, default_route_id, created_at, updated_at
      ) VALUES (1, 'Athlete', 'UTC', 'metric', '["cycling"]',
        '{"indoor_trainer":true}', NULL, ?, ?)`,
      now,
      now,
    );
    return { ok: true };
  }

  async getRides(
    options: object = {},
  ): Promise<VaultJsonObject[]> {
    return this.listRides(options);
  }

  async getRoutes(): Promise<VaultJsonObject[]> {
    return this.listRoutes();
  }

  async clearAll(): Promise<{ ok: true }> {
    return this.deleteAll();
  }

  async importMigrationRows(
    table: string,
    rows: VaultJsonObject[],
  ): Promise<{ upserted: number }> {
    const allowedTables = new Set<string>([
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
    if (!allowedTables.has(table)) {
      throw new Error(`Unsupported migration table: ${table}`);
    }
    await this.ready();
    if (rows.length === 0) return { upserted: 0 };

    const validColumns = new Set<string>(
      this.rows(`PRAGMA table_info("${table}")`)
        .map((col) => col.name)
        .filter((name): name is string => typeof name === "string"),
    );

    let upserted = 0;
    try {
      this.sql.exec("PRAGMA foreign_keys = OFF");
    } catch {
      // DO SQLite may disallow toggling PRAGMA foreign_keys; topological order handles FKs.
    }
    try {
      this.ctx.storage.transactionSync(() => {
        for (const rawRow of rows) {
          const normalized: Record<string, SqlStorageValue> = {};
          for (const [key, value] of Object.entries(rawRow)) {
            if (key === "user_id" || !validColumns.has(key)) continue;
            if (value === null || typeof value === "string" || typeof value === "number") {
              normalized[key] = value;
            } else if (typeof value === "boolean") {
              normalized[key] = value ? 1 : 0;
            } else {
              normalized[key] = JSON.stringify(value);
            }
          }
          if (table === "athlete_profile") {
            normalized.id = 1;
          }
          if (
            table === "provider_connections" &&
            typeof normalized.credentials_encrypted !== "string"
          ) {
            normalized.credentials_encrypted = "";
          }
          const cols = Object.keys(normalized);
          if (cols.length === 0) continue;
          const colList = cols.map((col) => `"${col}"`).join(", ");
          const placeholders = cols.map(() => "?").join(", ");
          const values = cols.map((col) => normalized[col] ?? null);
          this.sql.exec(
            `INSERT OR REPLACE INTO "${table}" (${colList}) VALUES (${placeholders})`,
            ...values,
          );
          upserted += 1;
        }
      });
    } finally {
      try {
        this.sql.exec("PRAGMA foreign_keys = ON");
      } catch {
        // Ignore if PRAGMA foreign_keys is restricted.
      }
    }
    return { upserted };
  }

  async getMigrationSnapshot(requestedTables?: string[]): Promise<{
    tables: Record<string, VaultJsonObject[]>;
  }> {
    await this.ready();
    const tableNames = [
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
    ] as const;
    const filter =
      requestedTables && requestedTables.length > 0
        ? new Set<string>(requestedTables)
        : null;
    const tables: Record<string, VaultJsonObject[]> = {};
    for (const table of tableNames) {
      if (filter && !filter.has(table)) continue;
      const rawRows = this.rows(`SELECT * FROM "${table}"`);
      tables[table] = rawRows.map((row) => {
        const plain: VaultJsonObject = {};
        for (const [key, value] of Object.entries(row)) {
          if (table === "athlete_profile" && key === "id") continue;
          if (
            value === null ||
            typeof value === "string" ||
            typeof value === "number"
          ) {
            plain[key] = value;
          }
        }
        return plain;
      });
    }
    return { tables };
  }
}
