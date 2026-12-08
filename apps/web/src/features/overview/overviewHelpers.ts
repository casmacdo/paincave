import type {
  ActivityRecord,
  BiometricsDay,
  ComingUpSession,
  PmcSummary,
  ReadinessSummary,
  ThresholdRecord,
} from "./overviewApi";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function optionalNumber(
  record: Record<string, unknown>,
  key: string,
): number | null {
  const value = record[key];
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function optionalString(
  record: Record<string, unknown>,
  key: string,
): string | null {
  const value = record[key];
  return typeof value === "string" ? value : null;
}

function pmcFromRecord(record: Record<string, unknown>): PmcSummary {
  return {
    day: optionalString(record, "day"),
    total_tss: optionalNumber(record, "total_tss"),
    ctl: optionalNumber(record, "ctl"),
    atl: optionalNumber(record, "atl"),
    tsb: optionalNumber(record, "tsb"),
    ramp_rate_7d: optionalNumber(record, "ramp_rate_7d"),
  };
}

function biometricsDayFromRecord(
  record: Record<string, unknown>,
): BiometricsDay | null {
  const day = optionalString(record, "day");
  if (!day) return null;
  return {
    day,
    hrv_rmssd_ms: optionalNumber(record, "hrv_rmssd_ms"),
    resting_hr: optionalNumber(record, "resting_hr"),
    sleep_hours: optionalNumber(record, "sleep_hours"),
    sleep_score: optionalNumber(record, "sleep_score"),
    body_battery_high: optionalNumber(record, "body_battery_high"),
    body_battery_low: optionalNumber(record, "body_battery_low"),
    stress_avg: optionalNumber(record, "stress_avg"),
    notes: optionalString(record, "notes"),
  };
}

function readinessFromRecord(
  record: Record<string, unknown>,
): ReadinessSummary {
  return {
    latest: isRecord(record.latest)
      ? biometricsDayFromRecord(record.latest)
      : null,
    biometrics_days_available: optionalNumber(
      record,
      "biometrics_days_available",
    ),
    hrv_7d_n: optionalNumber(record, "hrv_7d_n"),
    hrv_baseline_n: optionalNumber(record, "hrv_baseline_n"),
    hrv_7d_avg: optionalNumber(record, "hrv_7d_avg"),
    hrv_baseline_avg: optionalNumber(record, "hrv_baseline_avg"),
    hrv_delta_pct: optionalNumber(record, "hrv_delta_pct"),
    resting_hr_7d_n: optionalNumber(record, "resting_hr_7d_n"),
    resting_hr_baseline_n: optionalNumber(record, "resting_hr_baseline_n"),
    resting_hr_rejected_n: optionalNumber(
      record,
      "resting_hr_rejected_n",
    ),
    resting_hr_7d_avg: optionalNumber(record, "resting_hr_7d_avg"),
    resting_hr_baseline_avg: optionalNumber(
      record,
      "resting_hr_baseline_avg",
    ),
    sleep_hours_7d_avg: optionalNumber(record, "sleep_hours_7d_avg"),
    sleep_score_7d_avg: optionalNumber(record, "sleep_score_7d_avg"),
    body_battery_7d_avg: optionalNumber(record, "body_battery_7d_avg"),
    rows_returned: optionalNumber(record, "rows_returned"),
  };
}

function thresholdFromRecord(
  record: Record<string, unknown>,
): ThresholdRecord {
  return {
    id: optionalString(record, "id"),
    ftp_watts: optionalNumber(record, "ftp_watts"),
    threshold_pace_s_per_km: optionalNumber(
      record,
      "threshold_pace_s_per_km",
    ),
    lthr_bpm: optionalNumber(record, "lthr_bpm"),
    hrmax_bpm: optionalNumber(record, "hrmax_bpm"),
    hrrest_bpm: optionalNumber(record, "hrrest_bpm"),
    cp_watts: optionalNumber(record, "cp_watts"),
    w_prime_j: optionalNumber(record, "w_prime_j"),
    effective_from: optionalString(record, "effective_from"),
  };
}

export function normalizePmc(
  value: unknown,
): PmcSummary | null {
  if (!value) return null;
  if (!isRecord(value)) return null;
  if (isRecord(value.current_pmc)) {
    return pmcFromRecord(value.current_pmc);
  }
  return pmcFromRecord(value);
}

export function normalizeReadiness(
  value: unknown,
): ReadinessSummary | null {
  if (!value) return null;
  if (!isRecord(value)) return null;
  if (isRecord(value.summary)) {
    return readinessFromRecord(value.summary);
  }
  return readinessFromRecord(value);
}

export function normalizeBiometricsDays(value: unknown): BiometricsDay[] {
  if (!isRecord(value) || !Array.isArray(value.biometrics)) return [];
  const rows: BiometricsDay[] = [];
  for (const item of value.biometrics) {
    if (isRecord(item)) {
      const parsed = biometricsDayFromRecord(item);
      if (parsed) rows.push(parsed);
    }
  }
  return rows.sort((a, b) => a.day.localeCompare(b.day));
}

export function normalizeThreshold(
  value: unknown,
): ThresholdRecord | null {
  if (!value) return null;
  if (Array.isArray(value)) {
    const first = value[0];
    return isRecord(first) ? thresholdFromRecord(first) : null;
  }
  if (!isRecord(value)) return null;
  if (isRecord(value.latest_thresholds)) {
    return thresholdFromRecord(value.latest_thresholds);
  }
  if (Array.isArray(value.thresholds)) {
    const first = value.thresholds[0];
    if (isRecord(first)) return thresholdFromRecord(first);
    return null;
  }
  return thresholdFromRecord(value);
}

export function comingUpSessions(
  sessions: readonly ComingUpSession[] | null | undefined,
): ComingUpSession[] {
  if (!sessions) return [];
  return [...sessions]
    .filter(
      (session) =>
        session.status !== "completed" &&
        session.status !== "skipped",
    )
    .sort((left, right) =>
      left.scheduled_date.localeCompare(right.scheduled_date),
    );
}

export function filterComingUpSessions(
  sessions: readonly ComingUpSession[] | null | undefined,
): ComingUpSession[] {
  return comingUpSessions(sessions);
}

export function excludeInactiveSessions(
  sessions: readonly ComingUpSession[] | null | undefined,
): ComingUpSession[] {
  return comingUpSessions(sessions);
}

export function isUpcomingSession(
  session: ComingUpSession,
): boolean {
  return session.status !== "completed" && session.status !== "skipped";
}

export const excludeCompletedAndSkipped = comingUpSessions;

export function formatActivityDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || !Number.isFinite(seconds)) {
    return "-";
  }
  const totalMinutes = Math.max(0, Math.round(seconds / 60));
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (hours > 0) return `${hours}:${String(minutes).padStart(2, "0")}`;
  return `${minutes} min`;
}

export function formatActivityDistance(
  distanceM: number | null | undefined,
): number | null {
  if (
    distanceM === null ||
    distanceM === undefined ||
    !Number.isFinite(distanceM)
  ) {
    return null;
  }
  return distanceM / 1000;
}

export function formatPmcValue(value: number | null | undefined): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "-";
  }
  return value.toFixed(1);
}

export function recentActivityName(
  activity: ActivityRecord,
): string | null {
  return activity.name?.trim() || null;
}

