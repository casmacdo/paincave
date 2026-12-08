import type { VaultJsonObject } from "../do/userVault";

export const GARMIN_PERSONAL_API_BASE =
  "https://personal.connectapi.garmin.com";

export class GarminClientError extends Error {
  readonly kind: "rate_limited" | "auth_failed" | "internal" | "other";
  readonly retryAfterSeconds: number | null;

  constructor(
    kind: "rate_limited" | "auth_failed" | "internal" | "other",
    message: string,
    retryAfterSeconds: number | null = null,
  ) {
    super(message);
    this.name = "GarminClientError";
    this.kind = kind;
    this.retryAfterSeconds = retryAfterSeconds;
  }

  isRateLimited(): boolean { return this.kind === "rate_limited"; }
  isAuthFailed(): boolean { return this.kind === "auth_failed"; }
  isInternal(): boolean { return this.kind === "internal"; }
  messageText(): string { return this.message; }
  messageValue(): string { return this.message; }
}

export interface GarminCredentialVault {
  getProviderCredentials(provider: string): Promise<VaultJsonObject | null>;
  setProviderCredentials(
    provider: string,
    credentials: object,
    metadata?: object,
  ): Promise<VaultJsonObject>;
}

export interface GarminActivitySummary {
  activity_id: string;
  activity_name: string;
  type_key: string;
  start_time_gmt: string;
  duration_s: number;
  distance_m: number | null;
  elevation_gain_m: number | null;
  avg_hr: number | null;
  max_hr: number | null;
  avg_cadence: number | null;
}

export interface GarminTokenExchange {
  token: string;
  expiresAt: number;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readString(value: unknown, keys: readonly string[]): string | null {
  if (!isRecord(value)) return null;
  for (const key of keys) {
    if (typeof value[key] === "string") return value[key];
  }
  return null;
}

function retryAfter(response: Response): number | null {
  const parsed = Number.parseInt(
    response.headers.get("Retry-After")?.trim() ?? "",
    10,
  );
  return Number.isFinite(parsed) && parsed >= 0 ? parsed : null;
}

export function sanitizeGarminActivityName(raw: string): string {
  const trimmed = raw.trim();
  return trimmed ? trimmed.slice(0, 200) : "Garmin Activity";
}

export const sanitize_garmin_activity_name = sanitizeGarminActivityName;

export function filterNegativeGarminSentinels(value: unknown): unknown {
  if (typeof value === "number") return value < 0 ? null : value;
  if (Array.isArray(value)) {
    return value.map((item) => filterNegativeGarminSentinels(item));
  }
  if (isRecord(value)) {
    const result: Record<string, unknown> = {};
    for (const [key, nested] of Object.entries(value)) {
      result[key] = filterNegativeGarminSentinels(nested);
    }
    return result;
  }
  return value;
}

export const filter_negative_garmin_sentinels =
  filterNegativeGarminSentinels;

function decodeJwtExp(token: string): number | null {
  const payload = token.split(".")[1];
  if (!payload) return null;
  try {
    const padded = payload.replace(/-/g, "+").replace(/_/g, "/")
      .padEnd(Math.ceil(payload.replace(/-/g, "+").replace(/_/g, "/").length / 4) * 4, "=");
    const parsed: unknown = JSON.parse(atob(padded));
    return isRecord(parsed) && typeof parsed.exp === "number"
      ? parsed.exp
      : null;
  } catch {
    return null;
  }
}

export async function exchangeGarminPersonalToken(
  apiKey: string,
): Promise<GarminTokenExchange> {
  const url = `${GARMIN_PERSONAL_API_BASE}/personalapitoken-service/personal-api/personal-api-key/token`;
  let response: Response;
  try {
    response = await fetch(url, {
      method: "POST",
      headers: {
        Authorization: `ApiKey ${apiKey}`,
        Accept: "text/plain, */*",
      },
    });
  } catch (error) {
    throw new GarminClientError(
      "other",
      error instanceof Error ? error.message : "Garmin token request failed",
    );
  }
  if (response.status === 429) {
    throw new GarminClientError(
      "rate_limited",
      "Garmin Personal API returned HTTP 429 on token exchange",
      retryAfter(response),
    );
  }
  if (response.status === 401 || response.status === 403) {
    throw new GarminClientError(
      "auth_failed",
      `Garmin Personal API rejected key (${response.status})`,
    );
  }
  if (!response.ok || response.status === 204) {
    throw new GarminClientError(
      "other",
      `Garmin token exchange failed (${response.status})`,
    );
  }

  const text = (await response.text()).trim();
  let token = text.replace(/^"|"$/g, "").trim();
  let expiresAt: number | null = null;
  if (text.startsWith("{")) {
    try {
      const parsed: unknown = JSON.parse(text);
      if (isRecord(parsed)) {
        if (typeof (parsed.access_token ?? parsed.token) === "string") {
          token = String(parsed.access_token ?? parsed.token).trim();
        }
        if (typeof parsed.expires_in === "number") {
          expiresAt = Math.floor(Date.now() / 1000) +
            Math.min(86400, parsed.expires_in);
        }
      }
    } catch {
      throw new GarminClientError("other", "Invalid Garmin token JSON");
    }
  }
  if (!token) {
    throw new GarminClientError("other", "Garmin returned an empty token");
  }
  const now = Math.floor(Date.now() / 1000);
  const jwtExp = decodeJwtExp(token);
  const value = jwtExp ?? expiresAt ?? now + 82800;
  return { token, expiresAt: value - 300 };
}

export const exchange_garmin_personal_token =
  exchangeGarminPersonalToken;

export async function connectGarminPersonalKey(
  vault: GarminCredentialVault,
  apiKey: string,
): Promise<GarminTokenExchange> {
  const trimmed = apiKey.trim();
  if (trimmed.length < 12 || trimmed.length > 512) {
    throw new GarminClientError(
      "auth_failed",
      "Garmin Personal API key length must be between 12 and 512 characters",
    );
  }
  const exchanged = await exchangeGarminPersonalToken(trimmed);
  await vault.setProviderCredentials(
    "garmin_personal",
    { api_key: trimmed, access_token: exchanged.token },
    { expires_at: exchanged.expiresAt, scope: "garmin_personal", last_error: null },
  );
  return exchanged;
}

export const connect_garmin_personal_key = connectGarminPersonalKey;

export async function getValidGarminAccessToken(
  vault: GarminCredentialVault,
): Promise<string> {
  const connection = await vault.getProviderCredentials("garmin_personal");
  if (!connection) {
    throw new GarminClientError("auth_failed", "Garmin Personal API is not connected");
  }
  const credentials = isRecord(connection.credentials)
    ? connection.credentials
    : {};
  const accessToken =
    readString(credentials, ["access_token", "accessToken", "token"]) ?? "";
  const expiresAt =
    typeof connection.expires_at === "number"
      ? connection.expires_at
      : typeof credentials.expires_at === "number"
        ? credentials.expires_at
        : 0;
  if (accessToken && expiresAt > Math.floor(Date.now() / 1000) + 120) {
    return accessToken;
  }
  const apiKey = readString(credentials, [
    "api_key",
    "apiKey",
    "personal_api_key",
    "personalApiKey",
  ]);
  if (!apiKey) {
    throw new GarminClientError("auth_failed", "Garmin Personal API credentials missing");
  }
  const exchanged = await exchangeGarminPersonalToken(apiKey);
  await vault.setProviderCredentials(
    "garmin_personal",
    { api_key: apiKey, access_token: exchanged.token },
    {
      expires_at: exchanged.expiresAt,
      scope: "garmin_personal",
      sync_cursor: typeof connection.sync_cursor === "string"
        ? connection.sync_cursor
        : null,
      last_error: null,
    },
  );
  return exchanged.token;
}

export const get_valid_garmin_access_token = getValidGarminAccessToken;

export async function invalidateAndRefreshGarminAccessToken(
  vault: GarminCredentialVault,
): Promise<string> {
  const connection = await vault.getProviderCredentials("garmin_personal");
  if (!connection) {
    throw new GarminClientError("auth_failed", "Garmin Personal API is not connected");
  }
  const credentials = isRecord(connection.credentials)
    ? connection.credentials
    : {};
  const apiKey = readString(credentials, [
    "api_key",
    "apiKey",
    "personal_api_key",
    "personalApiKey",
  ]);
  if (!apiKey) {
    throw new GarminClientError("auth_failed", "Garmin Personal API credentials missing");
  }
  const exchanged = await exchangeGarminPersonalToken(apiKey);
  await vault.setProviderCredentials(
    "garmin_personal",
    { api_key: apiKey, access_token: exchanged.token },
    {
      expires_at: exchanged.expiresAt,
      scope: "garmin_personal",
      sync_cursor: typeof connection.sync_cursor === "string"
        ? connection.sync_cursor
        : null,
      last_error: null,
    },
  );
  return exchanged.token;
}

export const invalidate_and_refresh_garmin_access_token =
  invalidateAndRefreshGarminAccessToken;

export async function garminFetchJson(
  accessToken: string,
  url: string,
): Promise<unknown> {
  let response: Response;
  try {
    response = await fetch(url, {
      headers: {
        Authorization: `Bearer ${accessToken}`,
        Accept: "application/json, */*",
      },
    });
  } catch (error) {
    throw new GarminClientError(
      "other",
      error instanceof Error ? error.message : "Garmin API request failed",
    );
  }
  if (response.status === 429) {
    throw new GarminClientError(
      "rate_limited",
      "Garmin Personal API returned HTTP 429 Too Many Requests",
      retryAfter(response),
    );
  }
  if (response.status === 401 || response.status === 403) {
    throw new GarminClientError("auth_failed", `Garmin authentication error (${response.status})`);
  }
  if (!response.ok) {
    const text = (await response.text()).replace(/[\u0000-\u001f]/g, " ").trim();
    throw new GarminClientError("other", `Garmin API error (${response.status}): ${text.slice(0, 500)}`);
  }
  if (response.status === 204) return null;
  const text = await response.text();
  if (!text.trim()) return null;
  try {
    return JSON.parse(text) as unknown;
  } catch {
    throw new GarminClientError("other", "Garmin API returned invalid JSON");
  }
}

export async function fetchGarminActivities(
  accessToken: string,
  startDay: string,
  endDay: string,
): Promise<GarminActivitySummary[]> {
  const url = `${GARMIN_PERSONAL_API_BASE}/activitylist-service/activities/search/activities` +
    `?startDate=${encodeURIComponent(startDay)}&endDate=${encodeURIComponent(endDay)}&limit=100`;
  const value = await garminFetchJson(accessToken, url);
  const items = Array.isArray(value)
    ? value
    : isRecord(value)
      ? value.activities ?? value.activityList ?? value.data ?? null
      : null;
  if (!Array.isArray(items)) return [];
  const output: GarminActivitySummary[] = [];
  for (const item of items) {
    if (!isRecord(item)) continue;
    const idValue = item.activityId ?? item.activity_id;
    const activityId = typeof idValue === "string"
      ? idValue
      : typeof idValue === "number" && Number.isFinite(idValue)
        ? String(idValue)
        : "";
    if (!activityId || /^-/.test(activityId) || activityId === "0") continue;
    const activityType = isRecord(item.activityType) ? item.activityType : {};
    const typeKey = typeof activityType.typeKey === "string"
      ? activityType.typeKey
      : typeof item.typeKey === "string"
        ? item.typeKey
        : typeof item.sport === "string"
          ? item.sport
          : "other";
    const number = (nested: unknown): number | null =>
      typeof nested === "number" && Number.isFinite(nested) && nested >= 0
        ? nested
        : null;
    const positive = (nested: unknown): number | null =>
      typeof nested === "number" && Number.isFinite(nested) && nested > 0
        ? Math.floor(nested)
        : null;
    output.push({
      activity_id: activityId,
      activity_name: sanitizeGarminActivityName(
        typeof item.activityName === "string"
          ? item.activityName
          : typeof item.activity_name === "string"
            ? item.activity_name
            : "",
      ),
      type_key: typeKey,
      start_time_gmt: typeof item.startTimeGMT === "string"
        ? item.startTimeGMT
        : typeof item.start_time_gmt === "string"
          ? item.start_time_gmt
          : typeof item.startTime === "string"
            ? item.startTime
            : "",
      duration_s: number(item.duration) ?? 0,
      distance_m: number(item.distance),
      elevation_gain_m: number(item.elevationGain ?? item.elevation_gain),
      avg_hr: positive(item.averageHR),
      max_hr: positive(item.maxHR),
      avg_cadence: positive(
        item.averageRunningCadenceInStepsPerMinute ??
          item.averageBikingCadenceInRevPerMinute ??
          item.averageCadence,
      ),
    });
  }
  return output;
}

export const fetch_garmin_activities = fetchGarminActivities;

export async function downloadGarminActivityFit(
  accessToken: string,
  activityId: string,
): Promise<Uint8Array<ArrayBuffer>> {
  const url = `${GARMIN_PERSONAL_API_BASE}/download-service/files/activity/${encodeURIComponent(activityId)}`;
  let response: Response;
  try {
    response = await fetch(url, {
      headers: {
        Authorization: `Bearer ${accessToken}`,
        Accept: "application/octet-stream, */*",
      },
    });
  } catch (error) {
    throw new GarminClientError(
      "other",
      error instanceof Error ? error.message : "Garmin FIT request failed",
    );
  }
  if (response.status === 429) {
    throw new GarminClientError(
      "rate_limited",
      "Garmin Personal API returned HTTP 429 on FIT download",
      retryAfter(response),
    );
  }
  if (response.status === 401 || response.status === 403) {
    throw new GarminClientError("auth_failed", `Garmin FIT authentication error (${response.status})`);
  }
  if (response.status === 204) return new Uint8Array(new ArrayBuffer(0));
  if (!response.ok) {
    throw new GarminClientError("other", `Garmin FIT download failed (${response.status})`);
  }
  return new Uint8Array(await response.arrayBuffer());
}

export const download_garmin_activity_fit = downloadGarminActivityFit;

export interface GarminBiometricRow {
  day: string;
  source: "garmin_personal";
  hrv_rmssd_ms?: number;
  hrv_status?: string;
  resting_hr_bpm?: number;
  sleep_duration_s?: number;
  sleep_deep_s?: number;
  sleep_rem_s?: number;
  sleep_light_s?: number;
  sleep_awake_s?: number;
  sleep_score?: number;
  body_battery_high?: number;
  body_battery_low?: number;
  body_battery_charged?: number;
  stress_avg?: number;
  steps?: number;
  weight_kg?: number;
  raw_json: Record<string, unknown>;
}

function nestedNumber(
  value: unknown,
  keys: readonly string[],
  minimum = 0,
): number | null {
  if (!isRecord(value)) return null;
  for (const key of keys) {
    const nested = value[key];
    if (typeof nested === "number"
      && Number.isFinite(nested)
      && nested >= minimum) {
      return nested;
    }
  }
  return null;
}

function nestedRecord(
  value: unknown,
  keys: readonly string[],
): Record<string, unknown> | null {
  if (!isRecord(value)) return null;
  for (const key of keys) {
    if (isRecord(value[key])) return value[key];
  }
  return null;
}

export async function fetchGarminDailyBiometrics(
  accessToken: string,
  startDay: string,
  endDay: string,
): Promise<GarminBiometricRow[]> {
  const byDay = new Map<string, GarminBiometricRow>();
  const ensure = (day: string): GarminBiometricRow => {
    let row = byDay.get(day);
    if (!row) {
      row = { day, source: "garmin_personal", raw_json: {} };
      byDay.set(day, row);
    }
    return row;
  };
  const summaries = await garminFetchJson(
    accessToken,
    `${GARMIN_PERSONAL_API_BASE}/usersummary-service/v2/dailysummaries` +
      `?startDate=${encodeURIComponent(startDay)}&endDate=${encodeURIComponent(endDay)}`,
  );
  const summaryItems = Array.isArray(summaries)
    ? summaries
    : isRecord(summaries)
      ? summaries.data ?? summaries.summaries ?? []
      : [];
  if (Array.isArray(summaryItems)) {
    for (const summary of summaryItems) {
      if (!isRecord(summary) || typeof summary.calendarDate !== "string") continue;
      const row = ensure(summary.calendarDate);
      const heart = nestedRecord(summary, ["heartRate", "heart_rate"]);
      const movement = nestedRecord(summary, ["movement"]);
      const stress = nestedRecord(summary, ["stress"]);
      const battery = nestedRecord(summary, ["bodyBattery", "body_battery"]);
      row.resting_hr_bpm =
        nestedNumber(summary, ["restingHeartRate", "resting_heart_rate"], 30)
        ?? nestedNumber(heart, ["restingValue", "resting_value"], 30)
        ?? undefined;
      row.steps =
        nestedNumber(summary, ["totalSteps", "total_steps"])
        ?? nestedNumber(movement, ["steps"])
        ?? undefined;
      row.stress_avg =
        nestedNumber(summary, ["averageStressLevel", "average_stress_level"])
        ?? nestedNumber(stress, ["avgLevel", "avg_level"])
        ?? undefined;
      row.body_battery_high =
        nestedNumber(summary, ["bodyBatteryHighestValue", "body_battery_high"])
        ?? nestedNumber(battery, ["maxValue", "max_value"])
        ?? undefined;
      row.body_battery_low =
        nestedNumber(summary, ["bodyBatteryLowestValue", "body_battery_low"])
        ?? nestedNumber(battery, ["minValue", "min_value"])
        ?? undefined;
      row.body_battery_charged =
        nestedNumber(summary, ["bodyBatteryChargedValue", "body_battery_charged"])
        ?? nestedNumber(battery, ["chargedValue", "charged_value"])
        ?? undefined;
    }
  }

  const hrv = await garminFetchJson(
    accessToken,
    `${GARMIN_PERSONAL_API_BASE}/hrv-service/hrv/daily/${startDay}/${endDay}`,
  );
  const hrvItems = isRecord(hrv)
    ? hrv.hrvSummaries ?? hrv.data ?? []
    : [];
  if (Array.isArray(hrvItems)) {
    for (const item of hrvItems) {
      if (!isRecord(item) || typeof item.calendarDate !== "string") continue;
      const row = ensure(item.calendarDate);
      row.hrv_rmssd_ms =
        nestedNumber(item, ["lastNightAvg", "last_night_avg", "hrvValue"], 1)
        ?? undefined;
      row.hrv_status =
        typeof item.status === "string" ? item.status : undefined;
    }
  }

  const sleep = await garminFetchJson(
    accessToken,
    `${GARMIN_PERSONAL_API_BASE}/sleep-service/sleep/dailySleepSummariesByDate` +
      `?startDate=${encodeURIComponent(startDay)}&endDate=${encodeURIComponent(endDay)}`,
  );
  const sleepItems = Array.isArray(sleep)
    ? sleep
    : isRecord(sleep)
      ? sleep.dailySleepDTO ?? sleep.data ?? []
      : [];
  for (const item of (Array.isArray(sleepItems) ? sleepItems : [sleepItems])) {
    if (!isRecord(item)) continue;
    const day = typeof item.calendarDate === "string"
      ? item.calendarDate
      : typeof item.date === "string"
        ? item.date
        : "";
    if (!day) continue;
    const row = ensure(day);
    row.sleep_duration_s =
      nestedNumber(item, ["sleepTimeSeconds", "sleep_time_s"]) ?? undefined;
    row.sleep_deep_s =
      nestedNumber(item, ["deepSleepSeconds", "deep_sleep_s"]) ?? undefined;
    row.sleep_rem_s =
      nestedNumber(item, ["remSleepSeconds", "rem_sleep_s"]) ?? undefined;
    row.sleep_light_s =
      nestedNumber(item, ["lightSleepSeconds", "light_sleep_s"]) ?? undefined;
    row.sleep_awake_s =
      nestedNumber(item, ["awakeSleepSeconds", "awake_sleep_s"]) ?? undefined;
    const score = nestedRecord(item, ["sleepScores", "sleep_scores"]);
    const overall = score ? nestedRecord(score, ["overall"]) : null;
    row.sleep_score =
      nestedNumber(item, ["sleepScore", "sleep_score"])
      ?? nestedNumber(overall, ["value"])
      ?? undefined;
  }

  const battery = await garminFetchJson(
    accessToken,
    `${GARMIN_PERSONAL_API_BASE}/wellness-service/wellness/bodyBattery/reports/daily` +
      `?startDate=${encodeURIComponent(startDay)}&endDate=${encodeURIComponent(endDay)}`,
  );
  const batteryItems = Array.isArray(battery)
    ? battery
    : isRecord(battery)
      ? battery.data ?? []
      : [];
  if (Array.isArray(batteryItems)) {
    for (const item of batteryItems) {
      if (!isRecord(item)) continue;
      const day = typeof item.date === "string"
        ? item.date
        : typeof item.calendarDate === "string"
          ? item.calendarDate
          : "";
      if (!day) continue;
      const row = ensure(day);
      row.body_battery_charged =
        nestedNumber(item, ["charged", "chargedValue", "charged_value"]) ?? undefined;
      const low = nestedNumber(item, ["low", "lowest", "lowestValue", "minValue"]);
      const high = nestedNumber(item, ["high", "highest", "highestValue", "maxValue"]);
      row.body_battery_low = low ?? undefined;
      row.body_battery_high = high ?? undefined;
      if (Array.isArray(item.bodyBatteryValuesArray)) {
        const values = item.bodyBatteryValuesArray
          .filter((entry): entry is unknown[] =>
            Array.isArray(entry) && typeof entry[1] === "number"
          )
          .map((entry) => entry[1] as number)
          .filter((value) => Number.isFinite(value) && value >= 0);
        if (values.length > 0) {
          row.body_battery_low = Math.min(...values);
          row.body_battery_high = Math.max(...values);
        }
      }
    }
  }

  const weight = await garminFetchJson(
    accessToken,
    `${GARMIN_PERSONAL_API_BASE}/weight-service/weight/range/${startDay}/${endDay}?includeAll=true`,
  );
  const weightItems = isRecord(weight)
    ? weight.dailyWeightSummaries ?? weight.data ?? weight.summaries ?? []
    : Array.isArray(weight)
      ? weight
      : [];
  if (Array.isArray(weightItems)) {
    for (const item of weightItems) {
      if (!isRecord(item)) continue;
      const day = typeof item.summaryDate === "string"
        ? item.summaryDate
        : typeof item.calendarDate === "string"
          ? item.calendarDate
          : typeof item.date === "string"
            ? item.date
            : "";
      if (!day) continue;
      const latest = nestedRecord(item, ["latestWeight", "latest_weight"]);
      const grams = nestedNumber(item, ["weight", "weightKg", "weight_kg"]);
      const kg = latest
        ? nestedNumber(latest, ["weight", "weightKg", "weight_kg"])
          ?? nestedNumber(latest, ["value"])
        : grams;
      const weightKg = kg === null ? null : kg > 1000 ? kg / 1000 : kg;
      if (weightKg !== null && weightKg >= 35 && weightKg <= 200) {
        ensure(day).weight_kg = weightKg;
      }
    }
  }
  return Array.from(byDay.values());
}

export const fetch_garmin_daily_biometrics =
  fetchGarminDailyBiometrics;
