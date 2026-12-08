import { apiFetch, isRateLimitedError } from "../../lib/api";

export interface AthleteProfile {
  user_id: string;
  display_name: string;
  timezone: string;
  units: "metric" | "imperial";
  primary_sports: string[];
  features?: Record<string, unknown>;
}

export interface AthleteThreshold {
  id: string;
  effective_from: string;
  ftp_watts?: number | null;
  threshold_pace_s_per_km?: number | null;
  lthr_bpm?: number | null;
  hrmax_bpm?: number | null;
  hrrest_bpm?: number | null;
  cp_watts?: number | null;
  w_prime_j?: number | null;
  weight_kg?: number | null;
  notes?: string | null;
}

export interface TrainingBlock {
  id: string;
  name: string;
  sport?: string | null;
  goal_event?: string | null;
  target_date?: string | null;
  phase: "base" | "build" | "peak" | "taper" | "recovery";
  start_date: string;
  end_date?: string | null;
  weekly_hours_target: number;
  constraints?: Record<string, unknown>;
  active: boolean;
}

export interface CoachingNote {
  id: string;
  category: string;
  sport?: string | null;
  content: string;
  active: boolean;
}

export interface DeviceToken {
  token_hash: string;
  label: string;
  scope: "bridge" | "importer" | "mcp";
  last_used_at?: string | null;
  created_at?: string | null;
}

export interface GarminStatus {
  connected: boolean;
  last_sync_at?: string | null;
  last_error?: string | null;
  token_expires_at?: number | null;
}

export interface GarminSyncResult {
  ok: boolean;
  has_more: boolean;
  remaining_activities: number;
  activities_found: number;
  activities_imported: number;
  activities_skipped: number;
  biometrics_upserted: number;
  rate_limited: boolean;
  error?: string | null;
}

export interface StravaStatus {
  configured: boolean;
  connected: boolean;
  athlete_external_id?: string | null;
  scope?: string | null;
  expires_at?: number | null;
}

export interface ProfilePayload {
  display_name: string;
  timezone: string;
  units: "metric" | "imperial";
  primary_sports: string[];
  features?: Record<string, unknown>;
}

export async function getProfile(): Promise<AthleteProfile> {
  const response = await apiFetch<{ profile: AthleteProfile }>(
    "/api/athlete/profile",
  );
  return response.profile;
}

export async function saveProfile(payload: ProfilePayload): Promise<AthleteProfile> {
  const response = await apiFetch<{ profile: AthleteProfile }>(
    "/api/athlete/profile",
    { method: "PUT", body: payload },
  );
  return response.profile;
}

export async function listThresholds(): Promise<AthleteThreshold[]> {
  const response = await apiFetch<{ thresholds?: AthleteThreshold[] }>(
    "/api/athlete/thresholds",
  );
  return Array.isArray(response.thresholds) ? response.thresholds : [];
}

export async function createThreshold(
  payload: Partial<AthleteThreshold>,
): Promise<AthleteThreshold> {
  const response = await apiFetch<{ threshold: AthleteThreshold }>(
    "/api/athlete/thresholds",
    { method: "POST", body: payload },
  );
  return response.threshold;
}

export async function deleteThreshold(id: string): Promise<void> {
  await apiFetch<{ ok: boolean }>(
    `/api/athlete/thresholds/${encodeURIComponent(id)}`,
    { method: "DELETE" },
  );
}

export async function listTrainingBlocks(): Promise<TrainingBlock[]> {
  const response = await apiFetch<{ blocks?: TrainingBlock[] }>(
    "/api/athlete/blocks",
  );
  return Array.isArray(response.blocks) ? response.blocks : [];
}

export async function createTrainingBlock(
  payload: Omit<TrainingBlock, "id">,
): Promise<TrainingBlock> {
  const response = await apiFetch<{ block: TrainingBlock }>(
    "/api/athlete/blocks",
    { method: "POST", body: payload },
  );
  return response.block;
}

export async function updateTrainingBlock(
  id: string,
  payload: Omit<TrainingBlock, "id">,
): Promise<TrainingBlock> {
  const response = await apiFetch<{ block: TrainingBlock }>(
    `/api/athlete/blocks/${encodeURIComponent(id)}`,
    { method: "PUT", body: payload },
  );
  return response.block;
}

export async function getGarminStatus(): Promise<GarminStatus> {
  return apiFetch<GarminStatus>("/api/garmin/status");
}

export async function connectGarmin(apiKey: string): Promise<GarminStatus> {
  const response = await apiFetch<{ status: GarminStatus }>(
    "/api/garmin/connect",
    { method: "POST", body: { api_key: apiKey } },
  );
  return response.status;
}

export async function disconnectGarmin(): Promise<void> {
  await apiFetch<{ ok: boolean }>(
    "/api/garmin/disconnect",
    { method: "DELETE" },
  );
}

export async function syncGarminPage(options?: {
  days?: number;
  max_activities?: number;
  include_biometrics?: boolean;
}): Promise<GarminSyncResult> {
  return apiFetch<GarminSyncResult>("/api/garmin/sync", {
    method: "POST",
    body: {
      days: options?.days ?? 30,
      max_activities: options?.max_activities ?? 20,
      include_biometrics: options?.include_biometrics ?? true,
    },
  });
}

export async function rebuildPmc(): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>("/api/import/rebuild-pmc", {
    method: "POST",
  });
}

export function garminRetryDelayMs(
  error: unknown,
  retryCount: number,
): number {
  if (isRateLimitedError(error)) {
    const retryAfter = error.retryAfter;
    if (retryAfter !== null) return Math.max(1, retryAfter) * 1000;
  }
  return Math.min(60_000, 5_000 * 2 ** retryCount);
}

export async function getStravaStatus(): Promise<StravaStatus> {
  return apiFetch<StravaStatus>("/api/strava/status");
}

export async function disconnectStrava(): Promise<void> {
  await apiFetch<{ ok: boolean }>(
    "/api/strava/disconnect",
    { method: "DELETE" },
  );
}

export async function listTokens(): Promise<DeviceToken[]> {
  const response = await apiFetch<{ tokens?: DeviceToken[] }>(
    "/api/auth/tokens",
  );
  return Array.isArray(response.tokens) ? response.tokens : [];
}

export async function createToken(
  label: string,
  scope: "bridge" | "importer" | "mcp",
): Promise<{ token: string; token_hash: string; label: string; scope: string }> {
  return apiFetch(
    "/api/auth/tokens",
    { method: "POST", body: { label, scope } },
  );
}

export async function deleteToken(tokenHash: string): Promise<void> {
  await apiFetch<{ ok: boolean }>(
    `/api/auth/tokens/${encodeURIComponent(tokenHash)}`,
    { method: "DELETE" },
  );
}

export async function listNotes(): Promise<CoachingNote[]> {
  const response = await apiFetch<{ notes?: CoachingNote[] }>(
    "/api/athlete/notes",
  );
  return Array.isArray(response.notes) ? response.notes : [];
}

export async function createNote(
  category: string,
  content: string,
  sport?: string,
): Promise<CoachingNote> {
  const response = await apiFetch<{ note: CoachingNote }>(
    "/api/athlete/notes",
    {
      method: "POST",
      body: { category, content, sport: sport || null },
    },
  );
  return response.note;
}

export async function archiveNote(id: string): Promise<void> {
  await apiFetch<{ ok: boolean }>(
    `/api/athlete/notes/${encodeURIComponent(id)}`,
    { method: "DELETE" },
  );
}
