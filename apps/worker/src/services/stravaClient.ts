import type { WorkerEnv } from "../lib/types";
import type { VaultJsonObject } from "../do/userVault";
import { resolvePublicOrigin } from "../lib/better-auth";

export const STRAVA_AUTHORIZE_URL = "https://www.strava.com/oauth/authorize";
export const STRAVA_TOKEN_URL = "https://www.strava.com/oauth/token";
export const STRAVA_UPLOAD_URL = "https://www.strava.com/api/v3/uploads";

export type StravaEnv = WorkerEnv & {
  STRAVA_CLIENT_ID?: string;
  STRAVA_CLIENT_SECRET?: string;
};

export interface StravaUploadOutcome {
  ride_uuid: string;
  status: "uploaded" | "failed" | "pending" | "not_connected";
  upload_id: string | null;
  activity_id: string | null;
  error: string | null;
}

export interface StravaVault {
  getProviderCredentials(provider: string): Promise<VaultJsonObject | null>;
  setProviderCredentials(
    provider: string,
    credentials: object,
    metadata?: object,
  ): Promise<VaultJsonObject>;
  getRide(rideUuid: string): Promise<VaultJsonObject | null>;
  patchRide(
    rideUuid: string,
    input: object,
  ): Promise<VaultJsonObject | null>;
  scheduleStravaAlarm?(delayMs?: number): Promise<{ ok: true }>;
  registerStravaOAuthState?(stateHash: string, expiresAt: number): Promise<{ ok: true }>;
  consumeStravaOAuthState?(stateHash: string): Promise<{ ok: true; consumed: boolean }>;
}

interface StravaTokenResponse {
  access_token: string;
  refresh_token?: string;
  expires_at?: number;
  scope?: string;
  athlete?: { id?: string | number };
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
    if (typeof value[key] === "number" && Number.isFinite(value[key])) {
      return value[key];
    }
  }
  return fallback;
}

export function isStravaConfigured(env: StravaEnv): boolean {
  return Boolean(
    env.STRAVA_CLIENT_ID?.trim()
    && env.STRAVA_CLIENT_SECRET?.trim(),
  );
}

export function resolveStravaCallbackUrl(
  env: StravaEnv,
  request: Request,
): string {
  return `${resolvePublicOrigin(env, request).replace(/\/$/, "")}/api/strava/callback`;
}

export function buildStravaAuthorizeUrl(
  env: StravaEnv,
  request: Request,
  state: string,
): string {
  const clientId = env.STRAVA_CLIENT_ID?.trim();
  if (!clientId) throw new Error("Strava not configured");
  if (!env.STRAVA_CLIENT_SECRET?.trim()) {
    throw new Error("Strava secret not configured");
  }
  const params = new URLSearchParams({
    client_id: clientId,
    redirect_uri: resolveStravaCallbackUrl(env, request),
    response_type: "code",
    approval_prompt: "auto",
    scope: "activity:write,read",
    state,
  });
  return `${STRAVA_AUTHORIZE_URL}?${params.toString()}`;
}

export const build_strava_authorize_url = buildStravaAuthorizeUrl;
export const is_strava_configured = isStravaConfigured;
export const resolve_strava_callback_url = resolveStravaCallbackUrl;

async function parseTokenResponse(
  response: Response,
  errorPrefix: string,
): Promise<StravaTokenResponse> {
  if (!response.ok) {
    const text = (await response.text()).replace(/[\u0000-\u001f]/g, " ").trim();
    throw new Error(`${errorPrefix} (${response.status}): ${text.slice(0, 500)}`);
  }
  const parsed: unknown = await response.json();
  if (!isRecord(parsed)
    || typeof parsed.access_token !== "string") {
    throw new Error(`${errorPrefix}: invalid token response`);
  }
  return {
    access_token: parsed.access_token,
    refresh_token:
      typeof parsed.refresh_token === "string"
        ? parsed.refresh_token
        : undefined,
    expires_at:
      typeof parsed.expires_at === "number"
        ? parsed.expires_at
        : undefined,
    scope: typeof parsed.scope === "string" ? parsed.scope : undefined,
    athlete: isRecord(parsed.athlete)
      ? { id: typeof parsed.athlete.id === "string" || typeof parsed.athlete.id === "number"
          ? parsed.athlete.id
          : undefined }
      : undefined,
  };
}

export async function exchangeStravaCode(
  env: StravaEnv,
  vault: StravaVault,
  code: string,
): Promise<VaultJsonObject> {
  const clientId = env.STRAVA_CLIENT_ID?.trim();
  const clientSecret = env.STRAVA_CLIENT_SECRET?.trim();
  if (!clientId || !clientSecret) throw new Error("Strava OAuth is not configured");
  const body = new URLSearchParams({
    client_id: clientId,
    client_secret: clientSecret,
    code,
    grant_type: "authorization_code",
  });
  const response = await fetch(STRAVA_TOKEN_URL, {
    method: "POST",
    headers: { "Content-Type": "application/x-www-form-urlencoded" },
    body,
  });
  const token = await parseTokenResponse(response, "Strava token exchange failed");
  if (!token.refresh_token || token.expires_at === undefined) {
    throw new Error("Strava token exchange failed: invalid token response");
  }
  const returnedScope =
    token.scope ?? "activity:write,read";
  if (!returnedScope
    .split(/[,\s]+/)
    .some((scope) => scope.trim().toLowerCase() === "activity:write")) {
    throw new Error("Strava authorization requires activity:write scope");
  }
  const externalAthleteId =
    typeof token.athlete?.id === "string"
      ? token.athlete.id
      : typeof token.athlete?.id === "number"
        ? String(token.athlete.id)
        : null;
  return vault.setProviderCredentials(
    "strava",
    {
      access_token: token.access_token,
      refresh_token: token.refresh_token,
    },
    {
      expires_at: token.expires_at,
      scope: returnedScope,
      external_athlete_id: externalAthleteId,
      last_error: null,
    },
  );
}

export const exchange_strava_code = exchangeStravaCode;

export async function refreshStravaAccessToken(
  env: StravaEnv,
  vault: StravaVault,
): Promise<string | null> {
  const connection = await vault.getProviderCredentials("strava");
  if (!connection) return null;
  const credentials = isRecord(connection.credentials)
    ? connection.credentials
    : {};
  const refreshToken =
    readString(credentials, ["refresh_token", "refreshToken"]);
  const clientId = env.STRAVA_CLIENT_ID?.trim();
  const clientSecret = env.STRAVA_CLIENT_SECRET?.trim();
  if (!refreshToken) throw new Error("Strava refresh token missing");
  if (!clientId || !clientSecret) throw new Error("Strava OAuth is not configured");
  const body = new URLSearchParams({
    client_id: clientId,
    client_secret: clientSecret,
    refresh_token: refreshToken,
    grant_type: "refresh_token",
  });
  const response = await fetch(STRAVA_TOKEN_URL, {
    method: "POST",
    headers: { "Content-Type": "application/x-www-form-urlencoded" },
    body,
  });
  const token = await parseTokenResponse(response, "Strava token refresh failed");
  const refreshTokenResult = token.refresh_token ?? refreshToken;
  const expiresAt =
    token.expires_at ??
    Math.floor(Date.now() / 1000) + 21600;
  await vault.setProviderCredentials(
    "strava",
    {
      access_token: token.access_token,
      refresh_token: refreshTokenResult,
    },
    {
      expires_at: expiresAt,
      scope: token.scope ?? readString(connection, ["scope"], ""),
      external_athlete_id: readString(connection, ["external_athlete_id", "externalAthleteId"]) || null,
      sync_cursor: typeof connection.sync_cursor === "string"
        ? connection.sync_cursor
        : null,
      last_error: null,
    },
  );
  return token.access_token;
}

export const refresh_strava_access_token = refreshStravaAccessToken;

export async function getValidStravaAccessToken(
  env: StravaEnv,
  vault: StravaVault,
): Promise<string | null> {
  const connection = await vault.getProviderCredentials("strava");
  if (!connection) return null;
  const credentials = isRecord(connection.credentials)
    ? connection.credentials
    : {};
  const accessToken =
    readString(credentials, ["access_token", "accessToken"]);
  if (!accessToken) return null;
  const expiresAt =
    typeof connection.expires_at === "number"
      ? connection.expires_at
      : 0;
  if (expiresAt > Math.floor(Date.now() / 1000) + 60) {
    return accessToken;
  }
  return refreshStravaAccessToken(env, vault);
}

export const get_valid_strava_access_token = getValidStravaAccessToken;

export interface StravaRideDescriptionInput {
  notes: string;
  duration_s: number;
  work_kj: number;
  avg_power: number | null;
  np_watts: number | null;
  intensity_factor: number | null;
  tss: number;
  avg_hr: number | null;
  compliance_pct: number | null;
  rpe: number | null;
  feel: number | null;
}

export function formatStravaRideDescription(
  ride: StravaRideDescriptionInput,
  workIntervals: object[] = [],
): string {
  const paragraphs: string[] = [];
  if (ride.notes.trim()) paragraphs.push(ride.notes.trim());
  const stats: string[] = [];
  if (ride.np_watts !== null) stats.push(`NP ${ride.np_watts}W`);
  else if (ride.avg_power !== null) stats.push(`Avg ${ride.avg_power}W`);
  if (ride.intensity_factor !== null) stats.push(`IF ${ride.intensity_factor.toFixed(2)}`);
  if (ride.tss > 0) stats.push(`TSS ${Math.round(ride.tss)}`);
  if (ride.work_kj > 0) stats.push(`${Math.round(ride.work_kj)} kJ`);
  if (ride.avg_hr !== null) stats.push(`Avg HR ${ride.avg_hr} bpm`);
  if (ride.compliance_pct !== null) {
    stats.push(`Compliance ${Math.round(ride.compliance_pct)}%`);
  }
  if (stats.length > 0) paragraphs.push(stats.join(" · "));
  const active = workIntervals.filter((interval) =>
    isRecord(interval)
    && typeof interval.actual_duration_s === "number"
    && interval.actual_duration_s > 0
  );
  if (active.length > 0) {
    const totalS = active.reduce(
      (sum, interval) =>
        sum + (isRecord(interval) && typeof interval.actual_duration_s === "number"
          ? interval.actual_duration_s
          : 0),
      0,
    );
    paragraphs.push(`Work intervals: ${active.length} (${Math.round(totalS / 60)}m)`);
  }
  const feel: string[] = [];
  if (ride.rpe !== null) feel.push(`RPE ${ride.rpe}/10`);
  if (ride.feel !== null) feel.push(`Feel ${ride.feel}/5`);
  if (feel.length > 0) paragraphs.push(feel.join(" · "));
  return paragraphs.join("\n\n").slice(0, 1500);
}

export const format_strava_ride_description = formatStravaRideDescription;

function outcome(
  rideUuid: string,
  status: StravaUploadOutcome["status"],
  uploadId: string | null = null,
  activityId: string | null = null,
  error: string | null = null,
): StravaUploadOutcome {
  return {
    ride_uuid: rideUuid,
    status,
    upload_id: uploadId,
    activity_id: activityId,
    error,
  };
}

export async function uploadFitToStrava(
  env: StravaEnv,
  vault: StravaVault,
  rideUuid: string,
): Promise<StravaUploadOutcome | null> {
  const ride = await vault.getRide(rideUuid);
  if (!ride) return null;
  const status = readString(
    ride,
    ["strava_upload_status", "stravaUploadStatus"],
  );
  if (status === "uploaded") {
    return outcome(
      rideUuid,
      "uploaded",
      readString(ride, ["strava_upload_id", "stravaUploadId"]) || null,
      readString(ride, ["strava_activity_id", "stravaActivityId"]) || null,
    );
  }

  const accessToken = await getValidStravaAccessToken(env, vault);
  if (!accessToken) {
    await vault.patchRide(rideUuid, {
      strava_upload_status: "not_connected",
      strava_error: null,
    });
    return outcome(rideUuid, "not_connected");
  }

  const r2Key = readString(ride, ["r2_fit_key", "r2FitKey"]);
  const fitBytes = readNumber(ride, ["fit_bytes", "fitBytes"]);
  if (!r2Key || fitBytes <= 0) {
    const error = "FIT file missing from storage";
    await vault.patchRide(rideUuid, {
      strava_upload_status: "failed",
      strava_error: error,
    });
    return outcome(rideUuid, "failed", null, null, error);
  }
  const object = await env.RIDES_BUCKET.get(r2Key);
  if (!object) {
    const error = "FIT file missing from storage";
    await vault.patchRide(rideUuid, {
      strava_upload_status: "failed",
      strava_error: error,
    });
    return outcome(rideUuid, "failed", null, null, error);
  }
  const bytes = new Uint8Array(await object.arrayBuffer());
  if (bytes.length === 0) {
    const error = "FIT file missing from storage";
    await vault.patchRide(rideUuid, {
      strava_upload_status: "failed",
      strava_error: error,
    });
    return outcome(rideUuid, "failed", null, null, error);
  }

  const form = new FormData();
  form.set("data_type", "fit");
  form.set("external_id", rideUuid);
  form.set("name", readString(ride, ["name"], "PainCave Ride"));
  const description = formatStravaRideDescription({
    notes: readString(ride, ["notes"]),
    duration_s: readNumber(ride, ["duration_s", "durationS"]),
    work_kj: readNumber(ride, ["work_kj", "workKj"]),
    avg_power: typeof ride.avg_power === "number" ? ride.avg_power : null,
    np_watts: typeof ride.np_watts === "number" ? ride.np_watts : null,
    intensity_factor: typeof ride.intensity_factor === "number"
      ? ride.intensity_factor
      : null,
    tss: readNumber(ride, ["tss"]),
    avg_hr: typeof ride.avg_hr === "number" ? ride.avg_hr : null,
    compliance_pct: typeof ride.compliance_pct === "number"
      ? ride.compliance_pct
      : null,
    rpe: typeof ride.rpe === "number" ? ride.rpe : null,
    feel: typeof ride.feel === "number" ? ride.feel : null,
  });
  if (description) form.set("description", description);
  const sport = readString(ride, ["sport"], "cycling");
  if (sport === "cycling") form.set("sport_type", "VirtualRide");
  form.set(
    "file",
    new Blob([bytes], { type: "application/vnd.ant.fit" }),
    `${rideUuid}.fit`,
  );

  let response: Response;
  try {
    response = await fetch(STRAVA_UPLOAD_URL, {
      method: "POST",
      headers: { Authorization: `Bearer ${accessToken}` },
      body: form,
    });
  } catch (error) {
    const message = error instanceof Error ? error.message : "Strava upload failed";
    await vault.patchRide(rideUuid, {
      strava_upload_status: "pending",
      strava_error: message,
    });
    if (vault.scheduleStravaAlarm) await vault.scheduleStravaAlarm(30000);
    return outcome(rideUuid, "pending", null, null, message);
  }

  if (response.status === 401) {
    const refreshed = await refreshStravaAccessToken(env, vault);
    if (!refreshed) {
      const message = "Strava token refresh failed";
      await vault.patchRide(rideUuid, {
        strava_upload_status: "failed",
        strava_error: message,
      });
      return outcome(rideUuid, "failed", null, null, message);
    }
    try {
      response = await fetch(STRAVA_UPLOAD_URL, {
        method: "POST",
        headers: { Authorization: `Bearer ${refreshed}` },
        body: form,
      });
    } catch (error) {
      const message = error instanceof Error ? error.message : "Strava upload failed";
      await vault.patchRide(rideUuid, {
        strava_upload_status: "pending",
        strava_error: message,
      });
      if (vault.scheduleStravaAlarm) await vault.scheduleStravaAlarm(30000);
      return outcome(rideUuid, "pending", null, null, message);
    }
  }

  if (response.status === 201 || response.ok) {
    let uploadId: string | null = null;
    let activityId: string | null = null;
    try {
      const body: unknown = await response.json();
      if (isRecord(body)) {
        if (typeof body.id_str === "string") uploadId = body.id_str;
        if (typeof body.id === "number" || typeof body.id === "string") {
          uploadId = String(body.id);
        }
        if (typeof body.activity_id === "number") activityId = String(body.activity_id);
        if (typeof body.activity_id === "string") activityId = body.activity_id;
      }
    } catch {
      uploadId = null;
    }
    await vault.patchRide(rideUuid, {
      strava_upload_status: "uploaded",
      strava_upload_id: uploadId,
      strava_activity_id: activityId,
      strava_error: null,
    });
    return outcome(rideUuid, "uploaded", uploadId, activityId);
  }

  const message = `Strava upload failed (${response.status})`;
  const retryable = [429, 500, 502, 503, 504].includes(response.status);
  await vault.patchRide(rideUuid, {
    strava_upload_status: retryable ? "pending" : "failed",
    strava_error: message,
  });
  if (retryable && vault.scheduleStravaAlarm) {
    await vault.scheduleStravaAlarm(30000);
  }
  return outcome(
    rideUuid,
    retryable ? "pending" : "failed",
    null,
    null,
    message,
  );
}

export const upload_fit_to_strava = uploadFitToStrava;
