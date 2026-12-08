import type { WorkerEnv } from "../lib/types";
import type { VaultJsonObject } from "../do/userVault";
import {
  GarminClientError,
  downloadGarminActivityFit,
  fetchGarminActivities,
  fetchGarminDailyBiometrics,
  getValidGarminAccessToken,
  invalidateAndRefreshGarminAccessToken,
  sanitizeGarminActivityName,
  type GarminActivitySummary,
  type GarminCredentialVault,
} from "./garminClient";
import { recomputePmcFromDay } from "./pmc";

export interface GarminSyncOptions {
  days?: number;
  start_date?: string;
  end_date?: string;
  skip_pmc_recompute?: boolean;
  max_activities?: number;
  include_biometrics?: boolean;
}

export interface GarminSyncResult {
  ok: boolean;
  start_date: string;
  end_date: string;
  activities_found: number;
  activities_imported: number;
  activities_skipped: number;
  has_more: boolean;
  remaining_activities: number;
  biometrics_upserted: number;
  pmc_recomputed_from: string | null;
  error: string | null;
  rate_limited: boolean;
}

export interface GarminSyncVault extends GarminCredentialVault {
  getProfile(): Promise<VaultJsonObject>;
  listThresholds(): Promise<VaultJsonObject[]>;
  listRides(options?: object): Promise<VaultJsonObject[]>;
  listPmc(startDay?: string, endDay?: string): Promise<VaultJsonObject[]>;
  listDailyBiometrics(startDay?: string, endDay?: string): Promise<VaultJsonObject[]>;
  upsertRide(input: object): Promise<VaultJsonObject>;
  upsertRideIntervals(rideUuid: string, intervals: object[]): Promise<VaultJsonObject[]>;
  upsertRidePeaks(rideUuid: string, peaks: object[]): Promise<VaultJsonObject[]>;
  upsertActivityLaps(rideUuid: string, laps: object[]): Promise<VaultJsonObject[]>;
  upsertDailyBiometrics(input: object): Promise<VaultJsonObject>;
  upsertPmc(input: object): Promise<VaultJsonObject>;
  deleteRide(rideUuid: string): Promise<{ ok: true }>;
  getRideDetail(rideUuid: string): Promise<{
    ride: VaultJsonObject;
    intervals: VaultJsonObject[];
    peaks: VaultJsonObject[];
    laps: VaultJsonObject[];
  } | null>;
  setGarminSyncCursor?(cursor: string | null): Promise<{ ok: true }>;
  updateGarminConnection?(metadata: object): Promise<VaultJsonObject | null>;
  scheduleGarminAlarm?(delayMs?: number): Promise<{ ok: true }>;
}

export interface GarminSyncContext {
  env: WorkerEnv;
  vault: GarminSyncVault;
  userId: string;
}

interface GarminSyncCursor {
  start_date: string;
  end_date: string;
  include_biometrics: boolean;
  skip_pmc_recompute: boolean;
  activities: GarminActivitySummary[];
  found: number;
  imported: number;
  skipped: number;
  earliest_imported_day: string | null;
  biometrics_upserted: number;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readString(value: unknown, keys: readonly string[], fallback = ""): string {
  if (!isRecord(value)) return fallback;
  for (const key of keys) {
    if (typeof value[key] === "string") return value[key];
  }
  return fallback;
}

function readNumber(value: unknown, keys: readonly string[], fallback = 0): number {
  if (!isRecord(value)) return fallback;
  for (const key of keys) {
    if (typeof value[key] === "number" && Number.isFinite(value[key])) return value[key];
  }
  return fallback;
}

function validDay(value: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value)) return false;
  const date = new Date(`${value}T00:00:00Z`);
  return !Number.isNaN(date.valueOf()) && date.toISOString().slice(0, 10) === value;
}

function today(): string {
  return new Date().toISOString().slice(0, 10);
}

function shiftDay(day: string, delta: number): string | null {
  const date = new Date(`${day}T00:00:00Z`);
  if (Number.isNaN(date.valueOf())) return null;
  date.setUTCDate(date.getUTCDate() + delta);
  return date.toISOString().slice(0, 10);
}

function splitRange(start: string, end: string): Array<[string, string]> {
  const chunks: Array<[string, string]> = [];
  let cursor = start;
  while (cursor <= end) {
    const shifted = shiftDay(cursor, 27) ?? end;
    const chunkEnd = shifted > end ? end : shifted;
    chunks.push([cursor, chunkEnd]);
    const next = shiftDay(chunkEnd, 1);
    if (!next) break;
    cursor = next;
  }
  return chunks;
}

function normalizeStart(startTime: string, timezone: string): [string, string] {
  let candidate = startTime.trim();
  if (!candidate) {
    const day = today();
    return [`${day}T12:00:00Z`, day];
  }
  if (!candidate.includes("T")) candidate = candidate.replace(" ", "T");
  if (!candidate.endsWith("Z") && !/[+-]\d\d:\d\d$/.test(candidate)) candidate = `${candidate}Z`;
  const date = new Date(candidate);
  if (Number.isNaN(date.valueOf())) {
    const day = today();
    return [`${day}T12:00:00Z`, day];
  }
  const parts = new Intl.DateTimeFormat("en-CA", {
    timeZone: timezone,
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).formatToParts(date);
  const value = (type: string): string =>
    parts.find((entry) => entry.type === type)?.value ?? "";
  return [date.toISOString().replace(".000Z", "Z"), `${value("year")}-${value("month")}-${value("day")}`];
}

async function saveCursor(context: GarminSyncContext, cursor: GarminSyncCursor | null): Promise<void> {
  if (context.vault.setGarminSyncCursor) {
    await context.vault.setGarminSyncCursor(cursor ? JSON.stringify(cursor) : null);
    return;
  }
  if (!cursor) return;
  const connection = await context.vault.getProviderCredentials("garmin_personal");
  if (!connection) return;
  await context.vault.setProviderCredentials(
    "garmin_personal",
    isRecord(connection.credentials) ? connection.credentials : {},
    { ...connection, sync_cursor: JSON.stringify(cursor) },
  );
}

async function authRetry<T>(
  context: GarminSyncContext,
  operation: (token: string) => Promise<T>,
): Promise<T> {
  let refreshed = false;
  let token = await getValidGarminAccessToken(context.vault);
  while (true) {
    try {
      return await operation(token);
    } catch (error) {
      if (error instanceof GarminClientError
        && error.isAuthFailed()
        && !refreshed) {
        refreshed = true;
        token = await invalidateAndRefreshGarminAccessToken(context.vault);
        continue;
      }
      throw error;
    }
  }
}

function mapSport(typeKey: string): string {
  const key = typeKey.toLowerCase();
  if (/running|run|track|trail/.test(key)) return "running";
  if (/strength|weight|training/.test(key)) return "strength";
  if (/mobility|yoga|pilates|stretch/.test(key)) return "mobility";
  if (/cycling|biking|bike|virtual_ride|road_bike|mountain_bike/.test(key)) return "cycling";
  return "other";
}

async function decodeFit(
  fitBytes: Uint8Array,
  thresholds: Record<string, unknown>,
): Promise<Record<string, unknown> | null> {
  if (fitBytes.length === 0) return null;
  try {
    const core = await import("@paincave/core-wasm");
    const parsed: unknown = JSON.parse(
      core.parseFitAndComputeSummary(fitBytes, JSON.stringify(thresholds)),
    );
    return isRecord(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

function fallbackLaps(
  duration: number,
  distance: number | null,
  avgHr: number | null,
  avgCadence: number | null,
): object[] {
  if (!distance || distance < 50) return [];
  const count = Math.max(1, Math.ceil(distance / 1000));
  const laps: object[] = [];
  for (let index = 0; index < count; index += 1) {
    const lapDistance = Math.min(1000, distance - index * 1000);
    laps.push({
      lap_index: index,
      duration_s: Math.max(1, Math.round(duration * lapDistance / distance)),
      distance_m: lapDistance,
      avg_pace_s_per_km: lapDistance > 0
        ? (duration * lapDistance / distance) / (lapDistance / 1000)
        : null,
      avg_hr: avgHr,
      max_hr: avgHr,
      avg_cadence: avgCadence,
      elevation_gain_m: 0,
      elevation_loss_m: 0,
    });
  }
  return laps;
}

function syncResult(
  cursor: GarminSyncCursor,
  rateLimited = false,
  error: string | null = null,
): GarminSyncResult {
  return {
    ok: error === null,
    start_date: cursor.start_date,
    end_date: cursor.end_date,
    activities_found: cursor.found,
    activities_imported: cursor.imported,
    activities_skipped: cursor.skipped,
    has_more: cursor.activities.length > 0,
    remaining_activities: cursor.activities.length,
    biometrics_upserted: cursor.biometrics_upserted,
    pmc_recomputed_from: cursor.earliest_imported_day,
    error,
    rate_limited: rateLimited,
  };
}

async function syncError(
  context: GarminSyncContext,
  cursor: GarminSyncCursor,
  error: unknown,
): Promise<GarminSyncResult> {
  const clientError = error instanceof GarminClientError
    ? error
    : new GarminClientError(
        "internal",
        error instanceof Error ? error.message : "Garmin sync failed",
      );
  await saveCursor(context, cursor.activities.length > 0 ? cursor : null);
  if (context.vault.updateGarminConnection) {
    await context.vault.updateGarminConnection({ last_error: clientError.message });
  }
  if (clientError.isRateLimited() && context.vault.scheduleGarminAlarm) {
    await context.vault.scheduleGarminAlarm(
      (clientError.retryAfterSeconds ?? 60) * 1000,
    );
  }
  return syncResult(cursor, clientError.isRateLimited(), clientError.message);
}

async function finishSync(
  context: GarminSyncContext,
  cursor: GarminSyncCursor,
): Promise<void> {
  await saveCursor(context, null);
  if (context.vault.updateGarminConnection) {
    await context.vault.updateGarminConnection({
      last_sync_at: new Date().toISOString(),
      last_error: null,
      sync_cursor: null,
    });
  }
  if (cursor.include_biometrics) {
    let count = 0;
    for (const [start, end] of splitRange(cursor.start_date, cursor.end_date)) {
      const rows = await authRetry(context, (token) =>
        fetchGarminDailyBiometrics(token, start, end)
      );
      for (const row of rows) {
        await context.vault.upsertDailyBiometrics(row);
        count += 1;
      }
    }
    cursor.biometrics_upserted = count;
  }
  if (!cursor.skip_pmc_recompute && cursor.earliest_imported_day) {
    await recomputePmcFromDay(context.vault, cursor.earliest_imported_day);
  }
}

async function processOne(
  context: GarminSyncContext,
  cursor: GarminSyncCursor,
): Promise<GarminSyncResult> {
  const activity = cursor.activities[0];
  if (!activity) {
    try {
      await finishSync(context, cursor);
      return syncResult(cursor);
    } catch (error) {
      return syncError(context, cursor, error);
    }
  }
  const rides = await context.vault.listRides({});
  if (rides.some((ride) =>
    readString(ride, ["external_provider", "externalProvider"]) === "garmin_personal"
    && readString(ride, ["external_id", "externalId"]) === activity.activity_id
  )) {
    cursor.activities = cursor.activities.slice(1);
    cursor.skipped += 1;
    await saveCursor(context, cursor.activities.length > 0 ? cursor : null);
    if (cursor.activities.length === 0) {
      try {
        await finishSync(context, cursor);
        return syncResult(cursor);
      } catch (error) {
        return syncError(context, cursor, error);
      }
    }
    return syncResult(cursor);
  }
  let fitBytes: Uint8Array<ArrayBuffer>;
  try {
    fitBytes = await authRetry(context, (token) =>
      downloadGarminActivityFit(token, activity.activity_id)
    );
  } catch (error) {
    return syncError(context, cursor, error);
  }
  const profile = await context.vault.getProfile();
  const timezone = readString(profile, ["timezone"], "UTC");
  const [startedAt, rideDay] = normalizeStart(activity.start_time_gmt, timezone);
  const thresholds = await context.vault.listThresholds();
  const effective = thresholds
    .filter((threshold) =>
      readString(threshold, ["effective_from", "effectiveFrom"]) <= rideDay
    )
    .sort((a, b) =>
      readString(b, ["effective_from", "effectiveFrom"])
        .localeCompare(readString(a, ["effective_from", "effectiveFrom"]))
    )[0];
  const ftp = readNumber(effective ?? {}, ["ftp_watts", "ftpWatts"], 200);
  const lthr = typeof effective?.lthr_bpm === "number"
    ? effective.lthr_bpm
    : typeof effective?.lthrBpm === "number"
      ? effective.lthrBpm
      : null;
  const hrmax = typeof effective?.hrmax_bpm === "number"
    ? effective.hrmax_bpm
    : typeof effective?.hrmaxBpm === "number"
      ? effective.hrmaxBpm
      : null;
  const thresholdPace = typeof effective?.threshold_pace_s_per_km === "number"
    ? effective.threshold_pace_s_per_km
    : typeof effective?.thresholdPaceSPerKm === "number"
      ? effective.thresholdPaceSPerKm
      : null;
  const weight = typeof effective?.weight_kg === "number"
    ? effective.weight_kg
    : typeof effective?.weightKg === "number"
      ? effective.weightKg
      : null;
  const sport = mapSport(activity.type_key);
  const fitSummary = await decodeFit(fitBytes, {
    ftp_watts: ftp,
    lthr_bpm: lthr,
    hrmax_bpm: hrmax,
    weight_kg: weight,
    threshold_pace_s_per_km: thresholdPace,
  });
  const duration = Math.max(
    0,
    Math.round(readNumber(fitSummary ?? {}, ["duration_s", "durationS"], activity.duration_s)),
  );
  const elapsed = Math.max(
    duration,
    Math.round(readNumber(fitSummary ?? {}, ["elapsed_s", "elapsedS"], duration)),
  );
  const distance =
    readNumber(fitSummary ?? {}, ["distance_m", "distanceM"], activity.distance_m ?? 0)
    || null;
  const elevationGain =
    readNumber(
      fitSummary ?? {},
      ["elevation_gain_m", "elevationGainM"],
      activity.elevation_gain_m ?? 0,
    ) || null;
  const rideUuid = `garmin-${activity.activity_id}`;
  const r2Key = fitBytes.length > 0
    ? `users/${context.userId}/fits/${rideUuid}.fit`
    : "";
  if (r2Key) {
    await context.env.RIDES_BUCKET.put(r2Key, fitBytes, {
      httpMetadata: { contentType: "application/vnd.ant.fit" },
      customMetadata: { user_id: context.userId, ride_uuid: rideUuid },
    });
  }
  const laps = sport === "running"
    ? Array.isArray(fitSummary?.laps)
      ? fitSummary.laps
      : fallbackLaps(duration, distance, activity.avg_hr, activity.avg_cadence)
    : [];
  const rideInput: Record<string, unknown> = {
    ride_uuid: rideUuid,
    name: sanitizeGarminActivityName(activity.activity_name),
    source: "external_sync",
    started_at: startedAt,
    ride_day: rideDay,
    r2_fit_key: r2Key,
    fit_bytes: fitBytes.length,
    duration_s: duration,
    elapsed_s: elapsed,
    work_kj: readNumber(fitSummary ?? {}, ["work_kj", "workKj"]),
    distance_m: distance,
    elevation_gain_m: elevationGain,
    elevation_loss_m:
      readNumber(fitSummary ?? {}, ["elevation_loss_m", "elevationLossM"]) || null,
    avg_power: readNumber(fitSummary ?? {}, ["avg_power", "avgPower"]) || null,
    np_watts: readNumber(fitSummary ?? {}, ["np_watts", "npWatts"]) || null,
    intensity_factor:
      readNumber(fitSummary ?? {}, ["intensity_factor", "intensityFactor"]) || null,
    tss: readNumber(fitSummary ?? {}, ["tss"], duration > 0 ? (duration / 3600) * 40 : 0),
    avg_hr:
      readNumber(fitSummary ?? {}, ["avg_hr", "avgHr"], activity.avg_hr ?? 0) || null,
    max_hr:
      readNumber(fitSummary ?? {}, ["max_hr", "maxHr"], activity.max_hr ?? 0) || null,
    avg_cadence:
      readNumber(
        fitSummary ?? {},
        ["avg_cadence", "avgCadence", "avg_cadence_spm"],
        activity.avg_cadence ?? 0,
      ) || null,
    power_zones_json: fitSummary?.power_zones ?? {},
    hr_zones_json: fitSummary?.hr_zones ?? {},
    quality_flags_json: fitSummary?.quality_flags ?? {},
    ftp_snapshot: Number.isFinite(ftp) ? Math.round(ftp) : 200,
    lthr_snapshot: lthr,
    hrmax_snapshot: hrmax,
    weight_kg_snapshot: weight,
    sport,
    external_provider: "garmin_personal",
    external_id: activity.activity_id,
    avg_pace_s_per_km: sport === "running"
      ? readNumber(fitSummary ?? {}, ["avg_pace_s_per_km", "avgPaceSPerKm"]) || null
      : null,
    gap_s_per_km: sport === "running"
      ? readNumber(fitSummary ?? {}, ["gap_s_per_km", "gapSPerKm"]) || null
      : null,
    threshold_pace_snapshot: thresholdPace,
  };
  try {
    await context.vault.upsertRide(rideInput);
    if (laps.length > 0) {
      await context.vault.upsertActivityLaps(rideUuid, laps);
    }
    if (Array.isArray(fitSummary?.intervals)) {
      await context.vault.upsertRideIntervals(rideUuid, fitSummary.intervals);
    }
    if (Array.isArray(fitSummary?.peaks)) {
      await context.vault.upsertRidePeaks(rideUuid, fitSummary.peaks);
    }
  } catch (error) {
    await context.vault.deleteRide(rideUuid);
    if (r2Key) await context.env.RIDES_BUCKET.delete(r2Key);
    throw error;
  }
  cursor.activities = cursor.activities.slice(1);
  cursor.imported += 1;
  cursor.earliest_imported_day =
    cursor.earliest_imported_day === null || rideDay < cursor.earliest_imported_day
      ? rideDay
      : cursor.earliest_imported_day;
  if (cursor.activities.length > 0) {
    await saveCursor(context, cursor);
    if (context.vault.scheduleGarminAlarm) {
      await context.vault.scheduleGarminAlarm(100);
    }
    return syncResult(cursor);
  }
  try {
    await finishSync(context, cursor);
    return syncResult(cursor);
  } catch (error) {
    return syncError(context, cursor, error);
  }
}

function readCursor(connection: VaultJsonObject | null): GarminSyncCursor | null {
  if (!connection || typeof connection.sync_cursor !== "string") return null;
  try {
    const parsed: unknown = JSON.parse(connection.sync_cursor);
    if (!isRecord(parsed)
      || typeof parsed.start_date !== "string"
      || typeof parsed.end_date !== "string"
      || !Array.isArray(parsed.activities)) {
      return null;
    }
    const activities: GarminActivitySummary[] = [];
    for (const activity of parsed.activities) {
      if (!isRecord(activity)
        || typeof activity.activity_id !== "string"
        || typeof activity.activity_name !== "string"
        || typeof activity.type_key !== "string"
        || typeof activity.start_time_gmt !== "string") {
        continue;
      }
      activities.push({
        activity_id: activity.activity_id,
        activity_name: activity.activity_name,
        type_key: activity.type_key,
        start_time_gmt: activity.start_time_gmt,
        duration_s: typeof activity.duration_s === "number" ? activity.duration_s : 0,
        distance_m: typeof activity.distance_m === "number" ? activity.distance_m : null,
        elevation_gain_m: typeof activity.elevation_gain_m === "number"
          ? activity.elevation_gain_m
          : null,
        avg_hr: typeof activity.avg_hr === "number" ? activity.avg_hr : null,
        max_hr: typeof activity.max_hr === "number" ? activity.max_hr : null,
        avg_cadence: typeof activity.avg_cadence === "number"
          ? activity.avg_cadence
          : null,
      });
    }
    return {
      start_date: parsed.start_date,
      end_date: parsed.end_date,
      include_biometrics: parsed.include_biometrics !== false,
      skip_pmc_recompute: parsed.skip_pmc_recompute === true,
      activities,
      found: typeof parsed.found === "number" ? parsed.found : activities.length,
      imported: typeof parsed.imported === "number" ? parsed.imported : 0,
      skipped: typeof parsed.skipped === "number" ? parsed.skipped : 0,
      earliest_imported_day:
        typeof parsed.earliest_imported_day === "string"
          ? parsed.earliest_imported_day
          : null,
      biometrics_upserted:
        typeof parsed.biometrics_upserted === "number"
          ? parsed.biometrics_upserted
          : 0,
    };
  } catch {
    return null;
  }
}

export async function syncGarminUser(
  context: GarminSyncContext,
  options?: GarminSyncOptions,
): Promise<GarminSyncResult>;
export async function syncGarminUser(
  vault: GarminSyncVault,
  env: WorkerEnv,
  options?: GarminSyncOptions,
): Promise<GarminSyncResult>;
export async function syncGarminUser(
  contextOrVault: GarminSyncContext | GarminSyncVault,
  envOrOptions?: WorkerEnv | GarminSyncOptions,
  maybeOptions?: GarminSyncOptions,
): Promise<GarminSyncResult> {
  let context: GarminSyncContext;
  let options: GarminSyncOptions | undefined;
  if ("vault" in contextOrVault
    && "env" in contextOrVault
    && "userId" in contextOrVault) {
    context = contextOrVault;
    options = envOrOptions as GarminSyncOptions | undefined;
  } else {
    const profile = await contextOrVault.getProfile();
    options = maybeOptions ??
      (envOrOptions && "days" in envOrOptions ? envOrOptions : undefined);
    context = {
      env: envOrOptions as WorkerEnv,
      vault: contextOrVault,
      userId: readString(profile, ["user_id", "userId"], "unknown"),
    };
  }
  const connection = await context.vault.getProviderCredentials("garmin_personal");
  if (!connection) {
    throw new GarminClientError("auth_failed", "Garmin Personal API is not connected");
  }
  let startDay: string;
  let endDay: string;
  if (options?.start_date !== undefined || options?.end_date !== undefined) {
    if (!options.start_date
      || !options.end_date
      || !validDay(options.start_date)
      || !validDay(options.end_date)
      || options.start_date > options.end_date) {
      throw new GarminClientError(
        "other",
        "Invalid start_date or end_date (expected YYYY-MM-DD with start_date <= end_date)",
      );
    }
    const span =
      (new Date(`${options.end_date}T00:00:00Z`).valueOf()
        - new Date(`${options.start_date}T00:00:00Z`).valueOf())
        / 86400000 + 1;
    if (span > 90) {
      throw new GarminClientError(
        "other",
        "Explicit Garmin sync date range exceeds maximum of 90 days",
      );
    }
    startDay = options.start_date;
    endDay = options.end_date;
  } else {
    const prior = typeof connection.last_sync_at === "string";
    const lookback = options?.days
      ? Math.max(1, Math.min(31, Math.floor(options.days)))
      : prior
        ? 3
        : 14;
    startDay = shiftDay(today(), -(lookback - 1)) ?? today();
    endDay = today();
  }
  let cursor = readCursor(connection);
  if (cursor && (cursor.start_date !== startDay || cursor.end_date !== endDay)) {
    cursor = null;
  }
  if (cursor) return processOne(context, cursor);
  let activities: GarminActivitySummary[] = [];
  try {
    for (const [chunkStart, chunkEnd] of splitRange(startDay, endDay)) {
      const chunk = await authRetry(context, (token) =>
        fetchGarminActivities(token, chunkStart, chunkEnd)
      );
      for (const activity of chunk) {
        if (!activities.some((item) => item.activity_id === activity.activity_id)) {
          activities.push(activity);
        }
      }
    }
  } catch (error) {
    const clientError = error instanceof GarminClientError
      ? error
      : new GarminClientError(
          "internal",
          error instanceof Error ? error.message : "Garmin sync failed",
        );
    return {
      ok: false,
      start_date: startDay,
      end_date: endDay,
      activities_found: 0,
      activities_imported: 0,
      activities_skipped: 0,
      has_more: false,
      remaining_activities: 0,
      biometrics_upserted: 0,
      pmc_recomputed_from: null,
      error: clientError.message,
      rate_limited: clientError.isRateLimited(),
    };
  }
  const rides = await context.vault.listRides({});
  const existingIds = new Set(
    rides
      .filter((ride) =>
        readString(ride, ["external_provider", "externalProvider"]) === "garmin_personal"
      )
      .map((ride) => readString(ride, ["external_id", "externalId"]))
      .filter((id) => id.length > 0),
  );
  const skipped = activities.filter((activity) =>
    existingIds.has(activity.activity_id)
  ).length;
  activities = activities.filter((activity) =>
    !existingIds.has(activity.activity_id)
  );
  cursor = {
    start_date: startDay,
    end_date: endDay,
    include_biometrics: options?.include_biometrics !== false,
    skip_pmc_recompute: options?.skip_pmc_recompute === true,
    activities,
    found: activities.length + skipped,
    imported: 0,
    skipped,
    earliest_imported_day: null,
    biometrics_upserted: 0,
  };
  await saveCursor(context, activities.length > 0 ? cursor : null);
  if (activities.length === 0) {
    try {
      await finishSync(context, cursor);
      return syncResult(cursor);
    } catch (error) {
      return syncError(context, cursor, error);
    }
  }
  const processed = await processOne(context, cursor);
  if (processed.has_more && context.vault.scheduleGarminAlarm) {
    await context.vault.scheduleGarminAlarm(100);
  }
  return processed;
}

export const sync_garmin_user = syncGarminUser;

export async function syncGarminAlarmTick(
  context: GarminSyncContext,
): Promise<GarminSyncResult | null> {
  const connection = await context.vault.getProviderCredentials("garmin_personal");
  const cursor = readCursor(connection);
  if (!cursor) return null;
  const syncResult = await processOne(context, cursor);
  if (syncResult.has_more && context.vault.scheduleGarminAlarm) {
    await context.vault.scheduleGarminAlarm(100);
  }
  return syncResult;
}

export const sync_garmin_alarm_tick = syncGarminAlarmTick;
