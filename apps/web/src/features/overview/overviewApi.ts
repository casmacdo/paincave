import { apiFetch } from "../../lib/api";
import { localTodayIso } from "../../lib/dates";
import { addIsoDays } from "../calendar/calendarGrid";

export interface PmcSummary {
  day?: string | null;
  total_tss?: number | null;
  ctl?: number | null;
  atl?: number | null;
  tsb?: number | null;
  ramp_rate_7d?: number | null;
}

export interface FitnessOverview {
  current_pmc?: PmcSummary | null;
  daily_pmc?: PmcSummary[];
  weekly_rollups?: unknown[];
  mmp_42d?: unknown[];
  mmp_90d?: unknown[];
  cp_estimate_42d?: unknown;
}

export interface BiometricsDay {
  day: string;
  hrv_rmssd_ms?: number | null;
  resting_hr?: number | null;
  sleep_hours?: number | null;
  sleep_score?: number | null;
  body_battery_high?: number | null;
  body_battery_low?: number | null;
  stress_avg?: number | null;
  notes?: string | null;
}

export interface ReadinessSummary {
  latest?: BiometricsDay | null;
  biometrics_days_available?: number | null;
  hrv_7d_n?: number | null;
  hrv_baseline_n?: number | null;
  hrv_7d_avg?: number | null;
  hrv_baseline_avg?: number | null;
  hrv_delta_pct?: number | null;
  resting_hr_7d_n?: number | null;
  resting_hr_baseline_n?: number | null;
  resting_hr_rejected_n?: number | null;
  resting_hr_7d_avg?: number | null;
  resting_hr_baseline_avg?: number | null;
  sleep_hours_7d_avg?: number | null;
  sleep_score_7d_avg?: number | null;
  body_battery_7d_avg?: number | null;
  rows_returned?: number | null;
}

export interface ReadinessData {
  summary?: ReadinessSummary | null;
  biometrics?: BiometricsDay[];
  days?: number | null;
}

export interface ActivityRecord {
  ride_uuid: string;
  name?: string | null;
  sport?: string | null;
  ride_day?: string | null;
  started_at?: string | null;
  duration_s?: number | null;
  elapsed_s?: number | null;
  distance_m?: number | null;
  tss?: number | null;
  avg_power?: number | null;
  np_watts?: number | null;
  avg_hr?: number | null;
  rpe?: number | null;
  feel?: number | null;
}

export interface ComingUpSession {
  id: string;
  scheduled_date: string;
  workout_id?: string | null;
  workout_name?: string | null;
  workout_sport?: string | null;
  workout_category?: string | null;
  duration_s?: number | null;
  predicted_tss?: number | null;
  status?: string | null;
  coach_rationale?: string | null;
}

export interface ThresholdRecord {
  id?: string | null;
  ftp_watts?: number | null;
  threshold_pace_s_per_km?: number | null;
  lthr_bpm?: number | null;
  hrmax_bpm?: number | null;
  hrrest_bpm?: number | null;
  cp_watts?: number | null;
  w_prime_j?: number | null;
  effective_from?: string | null;
}

export interface ThresholdData {
  latest_thresholds?: ThresholdRecord | null;
  thresholds?: ThresholdRecord[];
  profile?: unknown;
}

export interface FitnessOverviewResponse extends FitnessOverview {}

export async function getFitnessOverview(
  days = 42,
): Promise<FitnessOverview> {
  return apiFetch<FitnessOverview>(
    `/api/fitness/overview?days=${encodeURIComponent(String(days))}`,
  );
}

export async function getReadinessOverview(
  days = 30,
): Promise<ReadinessData> {
  return apiFetch<ReadinessData>(
    `/api/fitness/biometrics?days=${encodeURIComponent(String(days))}`,
  );
}

export async function getRecentActivities(
  limit = 5,
): Promise<ActivityRecord[]> {
  const response = await apiFetch<{ rides: ActivityRecord[] }>(
    `/api/rides?limit=${encodeURIComponent(String(limit))}`,
  );
  return Array.isArray(response.rides) ? response.rides : [];
}

export async function getComingUpSessions(
  start = localTodayIso(),
  end = addIsoDays(localTodayIso(), 7),
): Promise<ComingUpSession[]> {
  const response = await apiFetch<{
    planned_sessions: ComingUpSession[];
  }>(
    `/api/calendar?start=${encodeURIComponent(start)}&end=${encodeURIComponent(end)}`,
  );
  return Array.isArray(response.planned_sessions)
    ? response.planned_sessions
    : [];
}

export async function getThresholdOverview(): Promise<ThresholdData> {
  return apiFetch<ThresholdData>("/api/athlete/profile");
}

export async function getThresholds(): Promise<ThresholdRecord[]> {
  const response = await apiFetch<{ thresholds: ThresholdRecord[] }>(
    "/api/athlete/thresholds",
  );
  return Array.isArray(response.thresholds) ? response.thresholds : [];
}

export const loadFitnessOverview = getFitnessOverview;
export const loadReadinessOverview = getReadinessOverview;
export const loadRecentActivities = getRecentActivities;
export const loadComingUpSessions = getComingUpSessions;
export const loadThresholdOverview = getThresholdOverview;
export const fetchFitnessOverview = getFitnessOverview;
export const fetchReadiness = getReadinessOverview;
export const fetchRecentActivities = getRecentActivities;
export const fetchComingUp = getComingUpSessions;
export const fetchThresholds = getThresholdOverview;

