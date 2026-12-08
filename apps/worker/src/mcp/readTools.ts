import type { AnyWorkoutSpec } from "@paincave/contracts";

import type { WorkerEnv } from "../lib/types";
import {
  aerobicTrends,
  compareActivities,
  exportWorkout,
  getHealthBrief,
  getWorkout,
  listWorkouts,
  rideTimeseries,
  trainingHistorySummary,
} from "./readToolsExtra";

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readString(
  input: object,
  keys: readonly string[],
  fallback = "",
): string {
  if (!isRecord(input)) return fallback;
  for (const key of keys) {
    if (typeof input[key] === "string") return input[key];
  }
  return fallback;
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

function readBoolean(
  input: object,
  keys: readonly string[],
  fallback = false,
): boolean {
  if (!isRecord(input)) return fallback;
  for (const key of keys) {
    if (typeof input[key] === "boolean") return input[key];
  }
  return fallback;
}

function isValidDay(value: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/u.test(value)) return false;
  const date = new Date(`${value}T00:00:00Z`);
  return !Number.isNaN(date.valueOf()) && date.toISOString().slice(0, 10) === value;
}

function shiftIsoDay(value: string, delta: number): string | null {
  if (!isValidDay(value)) return null;
  const date = new Date(`${value}T00:00:00Z`);
  date.setUTCDate(date.getUTCDate() + delta);
  return date.toISOString().slice(0, 10);
}

function vault(env: WorkerEnv, userId: string) {
  return env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
}

async function athleteContext(env: WorkerEnv, userId: string): Promise<Record<string, unknown>> {
  const stub = vault(env, userId);
  const profile = await stub.getProfile();
  const thresholds = await stub.listThresholds();
  const blocks = (await stub.listTrainingBlocks())
    .filter((block) => block.active === true);
  const notes = (await stub.listCoachingNotes(true));
  return {
    profile,
    latest_thresholds: thresholds[0] ?? null,
    athlete_thresholds: thresholds,
    active_training_blocks: blocks,
    active_memory_notes: notes,
  };
}

async function biometricsHistory(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const stub = vault(env, userId);
  const days = Math.min(180, Math.max(7,
    readNumber(args, ["days"], 60)));
  const today = new Date().toISOString().slice(0, 10);
  const start = shiftIsoDay(today, -(days - 1)) ?? today;
  const rows = await stub.listDailyBiometrics(start, today);
  type BiometricsKey = "hrv_rmssd_ms" | "resting_hr_bpm" | "sleep_score";
  const average = (key: BiometricsKey): number | null => {
    const values = rows
      .map((row) => typeof row[key] === "number" ? row[key] : null)
      .filter((value): value is number => value !== null);
    return values.length > 0
      ? values.reduce((sum, value) => sum + value, 0) / values.length
      : null;
  };
  const recentRows = rows.slice(0, 7);
  const recentAverage = (key: BiometricsKey, set: Record<string, unknown>[]) => {
    const values = set
      .map((row) => typeof row[key] === "number" ? row[key] : null)
      .filter((value): value is number => value !== null);
    return values.length > 0
      ? values.reduce((sum, value) => sum + value, 0) / values.length
      : null;
  };
  return {
    days,
    daily_biometrics: rows,
    baseline: {
      hrv_rmssd_ms_7d: recentAverage("hrv_rmssd_ms", recentRows),
      hrv_rmssd_ms_60d: average("hrv_rmssd_ms"),
      resting_hr_bpm_7d: recentAverage("resting_hr_bpm", recentRows),
      resting_hr_bpm_60d: average("resting_hr_bpm"),
      sleep_score_7d: recentAverage("sleep_score", recentRows),
    },
  };
}

async function fitnessOverview(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const stub = vault(env, userId);
  const days = Math.min(365, Math.max(7,
    readNumber(args, ["days"], 42)));
  const pmc = await stub.listPmc();
  const recentPmc = pmc.slice(-days);
  const rides = await stub.listRides({});
  const recentRides = rides.slice(0, days);
  const current = recentPmc.at(-1) ?? null;
  const totalTss = recentRides.reduce((sum, ride) =>
    sum + (typeof ride.tss === "number" ? ride.tss : 0), 0);
  const mmp: Record<number, number> = {};
  for (const ride of recentRides) {
    const rideUuid = readString(ride, ["ride_uuid", "rideUuid"]);
    if (!rideUuid) continue;
    const detail = await stub.getRideDetail(rideUuid);
    for (const peak of detail?.peaks ?? []) {
      if (typeof peak.duration_s === "number"
        && typeof peak.watts === "number") {
        mmp[peak.duration_s] = Math.max(
          mmp[peak.duration_s] ?? 0,
          peak.watts,
        );
      }
    }
  }
  return {
    days,
    current,
    daily_pmc: recentPmc,
    weekly_tss: [{ days, total_tss: totalTss }],
    mmp_42d: mmp,
    mmp_90d: mmp,
    cp_watts: null,
    w_prime_j: null,
  };
}

async function listActivities(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const stub = vault(env, userId);
  const days = Math.min(365, Math.max(1, readNumber(args, ["days"], 28)));
  const limit = Math.min(100, Math.max(1, readNumber(args, ["limit"], 25)));
  const sport = readString(args, ["sport"], "");
  const source = readString(args, ["source"], "");
  const includeDetails = readBoolean(args, ["include_details", "includeDetails"], false);
  const today = new Date().toISOString().slice(0, 10);
  const start = readString(args, ["start_date", "startDate"], "");
  const end = readString(args, ["end_date", "endDate"], "");
  const startDay = start && isValidDay(start)
    ? start
    : (shiftIsoDay(today, -(days - 1)) ?? today);
  const endDay = end && isValidDay(end) ? end : today;
  const rides = (await stub.listRides(sport ? { sport } : {})).filter((ride) => {
    const rideDay = readString(ride, ["ride_day", "rideDay"]);
    const rideSource = readString(ride, ["source"]);
    return rideDay >= startDay
      && rideDay <= endDay
      && (!source || source === rideSource);
  }).slice(0, limit);
  return {
    activities: rides.map((ride) => includeDetails ? ride : compactRide(ride)),
  };
}

function compactRide(ride: Record<string, unknown>): Record<string, unknown> {
  const keys = [
    "ride_uuid",
    "started_at",
    "ride_day",
    "name",
    "source",
    "sport",
    "duration_s",
    "np_watts",
    "intensity_factor",
    "tss",
    "avg_hr",
    "efficiency_factor",
    "pw_hr_decoupling",
    "time_gt_90_hrmax_s",
    "compliance_pct",
  ];
  const compact: Record<string, unknown> = {};
  for (const key of keys) {
    if (Object.prototype.hasOwnProperty.call(ride, key)) {
      compact[key] = ride[key];
    }
  }
  return compact;
}

async function activityDetail(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const rideUuid = readString(args, ["activity_uuid", "ride_uuid"], "");
  if (!rideUuid) throw new Error("ride_uuid or activity_uuid is required");
  const stub = vault(env, userId);
  const detail = await stub.getRideDetail(rideUuid);
  if (!detail) throw new Error(`Activity not found: ${rideUuid}`);
  const workoutId = readString(detail.ride, ["workout_id", "workoutId"]);
  const workout = workoutId ? await stub.getWorkout(workoutId) : null;
  return {
    ...detail.ride,
    ride_uuid: rideUuid,
    intervals: detail.intervals,
    peaks: detail.peaks,
    laps: detail.laps,
    workout,
  };
}

async function calendar(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const start = readString(args, ["start_date", "startDate"], "");
  const end = readString(args, ["end_date", "endDate"], "");
  if (!isValidDay(start) || !isValidDay(end)) {
    throw new Error("start_date and end_date must be valid YYYY-MM-DD");
  }
  if (start > end) throw new Error("start_date must be on or before end_date");
  const lastAllowed = shiftIsoDay(start, 365);
  if (!lastAllowed || end > lastAllowed) {
    throw new Error("Date range too large: calendar spans at most 366 days");
  }
  const stub = vault(env, userId);
  const planned = await stub.listPlannedSessions(start, end);
  const rides = (await stub.listRides({}))
    .filter((ride) => {
      const day = readString(ride, ["ride_day", "rideDay"]);
      return day >= start && day <= end;
    });
  const projectedPmc = await stub.listPmc(start, end);
  return {
    planned_sessions: planned,
    completed_rides: rides,
    projected_pmc: projectedPmc,
  };
}

export async function dispatchReadTool(
  env: WorkerEnv,
  userId: string,
  name: string,
  args: object,
): Promise<Record<string, unknown> | null> {
  switch (name) {
    case "get_health_and_training_brief":
      return getHealthBrief(env, userId, args);
    case "get_biometrics_history":
      return biometricsHistory(env, userId, args);
    case "get_athlete_context":
      return athleteContext(env, userId);
    case "get_fitness_overview":
      return fitnessOverview(env, userId, args);
    case "list_recent_rides":
    case "list_activities":
      return listActivities(env, userId, args);
    case "get_ride_detail":
    case "get_activity_detail":
      return activityDetail(env, userId, args);
    case "get_ride_timeseries":
      return rideTimeseries(env, userId, args);
    case "get_calendar":
      return calendar(env, userId, args);
    case "list_workouts":
      return listWorkouts(env, userId, args);
    case "get_workout":
      return getWorkout(env, userId, args);
    case "export_workout":
      return exportWorkout(env, userId, args);
    case "compare_activities":
      return compareActivities(env, userId, args);
    case "get_aerobic_trends":
      return aerobicTrends(env, userId, args);
    case "get_training_history_summary":
      return trainingHistorySummary(env, userId, args);
    default:
      return null;
  }
}
