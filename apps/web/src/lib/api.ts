import type {
  PowerZoneSeconds,
  RideUploadSummary,
  WorkoutSport,
} from "@paincave/contracts";

export type GoalEvent = string | null;
export type HttpMethod = "GET" | "POST" | "PATCH" | "PUT" | "DELETE";

export interface AuthUserSummary {
  id: string;
  name: string;
  email: string;
  image?: string | null;
}

export interface AuthProvidersInfo {
  google: boolean;
}

export interface AuthState {
  authenticated: boolean;
  configured: boolean;
  auth_mode?: string | null;
  user?: AuthUserSummary | null;
  has_owner?: boolean | null;
  owner_email_restricted?: boolean | null;
  allow_registration?: boolean | null;
  local_preview?: boolean | null;
  providers?: AuthProvidersInfo | null;
}

export interface VersionResponse {
  build_sha: string;
  app_env: string;
}

export interface TrainingBlockRecord {
  id: string;
  name: string;
  phase: string;
  sport?: string | null;
  start_date: string;
  end_date?: string | null;
  weekly_hours_target: number;
  goal_event: GoalEvent;
  target_date?: string | null;
  constraints?: string | null;
  active: boolean;
}

export interface UpsertTrainingBlockPayload {
  id?: string;
  name: string;
  phase: string;
  sport?: string | null;
  start_date: string;
  end_date?: string | null;
  weekly_hours_target: number;
  goal_event?: GoalEvent;
  target_date?: string | null;
  constraints?: unknown;
  active?: boolean;
}

export interface RidePatchPayload {
  name?: string;
  rpe?: number | null;
  feel?: number | null;
  notes?: string;
  upload_strava?: boolean;
}

export interface RidePatchResponse {
  ride_uuid: string;
  rpe: number | null;
  feel: number | null;
  name: string;
  notes: string;
}

export interface RateLimitedResponse<T = unknown> {
  data?: T;
  rate_limited: true;
  retry_after_s?: number | null;
}

export const ZERO_POWER_ZONE_SECONDS: PowerZoneSeconds = {
  z1: 0,
  z2: 0,
  z3: 0,
  z4: 0,
  z5: 0,
  z6: 0,
  z7: 0,
};

export const POWER_ZONE_SECONDS_DEFAULTS: PowerZoneSeconds =
  ZERO_POWER_ZONE_SECONDS;
export const powerZoneSecondsDefaults: PowerZoneSeconds =
  ZERO_POWER_ZONE_SECONDS;

export function normalizePowerZoneSeconds(
  value?: Partial<PowerZoneSeconds> | null,
): PowerZoneSeconds {
  if (!value) {
    return { ...ZERO_POWER_ZONE_SECONDS };
  }
  return {
    z1: value.z1 ?? 0,
    z2: value.z2 ?? 0,
    z3: value.z3 ?? 0,
    z4: value.z4 ?? 0,
    z5: value.z5 ?? 0,
    z6: value.z6 ?? 0,
    z7: value.z7 ?? 0,
  };
}

export const defaultPowerZoneSeconds = normalizePowerZoneSeconds;
export const getPowerZoneSecondsDefaults = normalizePowerZoneSeconds;
export const withPowerZoneSecondsDefaults = normalizePowerZoneSeconds;

export interface ApiFetchOptions extends Omit<RequestInit, "body" | "method"> {
  method?: HttpMethod;
  body?: unknown;
}

export type FetchImplementation = (
  input: RequestInfo | URL,
  init?: RequestInit,
) => Promise<Response>;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function readErrorMessage(
  body: unknown,
  statusText: string,
  status: number,
): string {
  if (isRecord(body)) {
    const message = body.message;
    if (typeof message === "string" && message.trim().length > 0) {
      return message;
    }
    const error = body.error;
    if (typeof error === "string" && error.trim().length > 0) {
      return error;
    }
  }
  if (typeof body === "string" && body.trim().length > 0) {
    return body;
  }
  if (statusText.trim().length > 0) {
    return `${statusText} (${status})`;
  }
  return `Request failed (${status})`;
}

function readRetryAfter(body: unknown, headers: Headers): number | null {
  const header = headers.get("retry-after");
  if (header) {
    const seconds = Number.parseInt(header, 10);
    if (Number.isFinite(seconds)) {
      return seconds;
    }
  }
  if (isRecord(body) && typeof body.retry_after_s === "number") {
    return body.retry_after_s;
  }
  return null;
}

export class ApiError extends Error {
  readonly status: number;
  readonly statusText: string;
  readonly body: unknown;
  readonly rate_limited: boolean;
  readonly rateLimited: boolean;
  readonly retry_after_s: number | null;
  readonly retryAfter: number | null;

  constructor(
    status: number,
    statusText: string,
    body: unknown,
    message: string,
  ) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.statusText = statusText;
    this.body = body;
    this.rate_limited = status === 429;
    this.rateLimited = status === 429;
    this.retry_after_s =
      status === 429 && isRecord(body) && typeof body.retry_after_s === "number"
        ? body.retry_after_s
        : null;
    this.retryAfter = this.retry_after_s;
  }
}

export class RateLimitedError extends ApiError {
  constructor(statusText: string, body: unknown, retryAfter: number | null) {
    super(
      429,
      statusText,
      body,
      readErrorMessage(body, statusText, 429),
    );
    this.name = "RateLimitedError";
    Object.defineProperty(this, "retry_after_s", {
      configurable: false,
      enumerable: true,
      value: retryAfter,
      writable: false,
    });
    Object.defineProperty(this, "retryAfter", {
      configurable: false,
      enumerable: true,
      value: retryAfter,
      writable: false,
    });
  }
}

export { ApiError as ApiClientError };

export function isRateLimitedError(error: unknown): error is RateLimitedError {
  return (
    error instanceof RateLimitedError ||
    (error instanceof ApiError && error.status === 429)
  );
}

export async function apiFetch<T>(
  path: string,
  options: ApiFetchOptions = {},
  fetchImplementation: FetchImplementation = globalThis.fetch,
): Promise<T> {
  const method = options.method ?? "GET";
  const headers = new Headers(options.headers);
  let body: BodyInit | undefined;
  if (options.body !== undefined) {
    body = JSON.stringify(options.body);
    if (!headers.has("Content-Type")) {
      headers.set("Content-Type", "application/json");
    }
  }

  const response = await fetchImplementation(path, {
    ...options,
    method,
    headers,
    body,
  });

  const text = await response.text();
  let parsed: unknown = undefined;
  if (text.trim().length > 0) {
    try {
      parsed = JSON.parse(text) as unknown;
    } catch {
      parsed = text;
    }
  }

  if (!response.ok) {
    if (response.status === 429) {
      throw new RateLimitedError(
        response.statusText,
        parsed,
        readRetryAfter(parsed, response.headers),
      );
    }
    throw new ApiError(
      response.status,
      response.statusText,
      parsed,
      readErrorMessage(parsed, response.statusText, response.status),
    );
  }

  return parsed as T;
}

export const fetchApi = apiFetch;
export const apiRequest = apiFetch;

export function apiGet<T>(
  path: string,
  fetchImplementation?: FetchImplementation,
): Promise<T> {
  return apiFetch<T>(path, { method: "GET" }, fetchImplementation);
}

export function apiPost<T>(
  path: string,
  body?: unknown,
  fetchImplementation?: FetchImplementation,
): Promise<T> {
  return apiFetch<T>(path, { method: "POST", body }, fetchImplementation);
}

export function apiPut<T>(
  path: string,
  body?: unknown,
  fetchImplementation?: FetchImplementation,
): Promise<T> {
  return apiFetch<T>(path, { method: "PUT", body }, fetchImplementation);
}

export function apiPatch<T>(
  path: string,
  body?: unknown,
  fetchImplementation?: FetchImplementation,
): Promise<T> {
  return apiFetch<T>(path, { method: "PATCH", body }, fetchImplementation);
}

export function apiDelete<T>(
  path: string,
  fetchImplementation?: FetchImplementation,
): Promise<T> {
  return apiFetch<T>(path, { method: "DELETE" }, fetchImplementation);
}

export function buildPatchRideBody(
  payload: RidePatchPayload,
): Record<string, string | number | boolean | null> {
  const body: Record<string, string | number | boolean | null> = {};
  if (payload.name !== undefined) body.name = payload.name;
  if (payload.rpe !== undefined) body.rpe = payload.rpe;
  if (payload.feel !== undefined) body.feel = payload.feel;
  if (payload.notes !== undefined) body.notes = payload.notes;
  if (payload.upload_strava !== undefined) {
    body.upload_strava = payload.upload_strava;
  }
  return body;
}

export function patchRide(
  rideUuid: string,
  payload: RidePatchPayload,
): Promise<RidePatchResponse> {
  return apiPatch<RidePatchResponse>(
    `/api/rides/${encodeURIComponent(rideUuid)}`,
    buildPatchRideBody(payload),
  );
}

export const patchRideMetadata = patchRide;
export const updateRideMetadata = patchRide;
export const updateRide = patchRide;

export function getAuthState(): Promise<AuthState> {
  return apiGet<AuthState>("/api/auth/me");
}

export function getSession(): Promise<AuthState | null> {
  return apiGet<AuthState | null>("/api/auth/get-session");
}

export function startGoogleSignIn(callbackUrl: string): Promise<{ url: string }> {
  return apiPost<{ url: string }>("/api/auth/sign-in/social", {
    provider: "google",
    callbackURL: callbackUrl,
    errorCallbackURL: callbackUrl,
  });
}

export function startLocalPreviewLogin(): Promise<{
  ok: boolean;
  authenticated: boolean;
  user: AuthUserSummary;
}> {
  return apiPost("/api/auth/local-preview");
}

export function logout(): Promise<{ ok: boolean }> {
  return apiPost<{ ok: boolean }>("/api/auth/logout");
}

export function getVersion(): Promise<VersionResponse> {
  return apiGet<VersionResponse>("/api/version");
}

export interface ApiClient {
  getAuthState: typeof getAuthState;
  getSession: typeof getSession;
  startGoogleSignIn: typeof startGoogleSignIn;
  startLocalPreviewLogin: typeof startLocalPreviewLogin;
  logout: typeof logout;
  getVersion: typeof getVersion;
  patchRide: typeof patchRide;
  updateRide: typeof updateRide;
  normalizePowerZoneSeconds: typeof normalizePowerZoneSeconds;
  powerZoneSecondsDefaults: PowerZoneSeconds;
  goal_event: "goal_event";
  rate_limited: "rate_limited";
}

export const apiClient: ApiClient = {
  getAuthState,
  getSession,
  startGoogleSignIn,
  startLocalPreviewLogin,
  logout,
  getVersion,
  patchRide,
  updateRide,
  normalizePowerZoneSeconds,
  powerZoneSecondsDefaults,
  goal_event: "goal_event",
  rate_limited: "rate_limited",
};

export type { PowerZoneSeconds, RideUploadSummary, WorkoutSport };
