import type {
  CriticalPowerEstimate,
  MmpPoint,
} from "@paincave/contracts";
import type {
  VaultJsonObject,
  VaultRideDetail,
} from "../do/userVault";

import {
  fixed,
  isRecord,
  readNumber,
  readString,
  shiftIsoDay,
  todayIsoUtc,
} from "./errors";

interface PmcVault {
  listRides(options?: object): Promise<VaultJsonObject[]>;
  listPmc(startDay?: string, endDay?: string): Promise<VaultJsonObject[]>;
  upsertPmc(input: object): Promise<VaultJsonObject>;
  getRideDetail(rideUuid: string): Promise<VaultRideDetail | null>;
  listDailyBiometrics(
    startDay?: string,
    endDay?: string,
  ): Promise<VaultJsonObject[]>;
}

interface PmcPoint {
  day: string;
  total_tss: number;
  ctl: number;
  atl: number;
  tsb: number;
  ramp_rate_7d: number;
}

const PMC_MAX_DAYS = 14610;

function enumerateDays(startDay: string, endDay: string): string[] {
  const result: string[] = [];
  let cursor = startDay;
  let guard = 0;
  while (cursor <= endDay && guard < PMC_MAX_DAYS) {
    result.push(cursor);
    const next = shiftIsoDay(cursor, 1);
    if (!next) break;
    cursor = next;
    guard += 1;
  }
  return result;
}

function numberValue(row: VaultJsonObject, key: string): number {
  const value = row[key];
  return typeof value === "number" && Number.isFinite(value) ? value : 0;
}

export async function recomputePmcFromDay(
  vault: PmcVault,
  fromDay: string,
): Promise<PmcPoint[]> {
  const today = todayIsoUtc();
  const rides = await vault.listRides({});
  let endDay = today;
  let latestRideDay: string | null = null;
  const tssByDay = new Map<string, number>();

  for (const ride of rides) {
    const day = readString(ride, ["ride_day", "rideDay"]);
    if (!/^\d{4}-\d{2}-\d{2}$/.test(day)) continue;
    const tss = readNumber(ride, ["tss"], 0);
    tssByDay.set(day, (tssByDay.get(day) ?? 0) + Math.max(0, tss));
    if (latestRideDay === null || day > latestRideDay) latestRideDay = day;
  }

  if (latestRideDay !== null && latestRideDay > today) {
    const latestDate = new Date(`${latestRideDay}T00:00:00Z`);
    const futureLimit = new Date(`${today}T00:00:00Z`);
    futureLimit.setUTCDate(futureLimit.getUTCDate() + 365);
    if (!Number.isNaN(latestDate.valueOf())
      && latestDate.valueOf() <= futureLimit.valueOf()) {
      endDay = latestRideDay;
    }
  }

  let startDay = isValidFromDay(fromDay) ? fromDay : today;
  const earliestAllowed = shiftIsoDay(endDay, -(PMC_MAX_DAYS - 1));
  if (earliestAllowed && startDay < earliestAllowed) {
    startDay = earliestAllowed;
  }
  if (startDay > endDay) startDay = endDay;

  const pmcRows = await vault.listPmc();
  let initialCtl = 0;
  let initialAtl = 0;
  let priorHistory: number[] = [];
  for (const row of pmcRows) {
    const day = readString(row, ["day"]);
    if (day < startDay) {
      initialCtl = numberValue(row, "ctl");
      initialAtl = numberValue(row, "atl");
    }
  }
  priorHistory = pmcRows
    .filter((row) => readString(row, ["day"]) < startDay)
    .sort((left, right) =>
      readString(left, ["day"]).localeCompare(readString(right, ["day"])))
    .slice(-7)
    .map((row) => numberValue(row, "ctl"));
  if (priorHistory.length < 7) {
    priorHistory = [
      ...Array<number>(7 - priorHistory.length).fill(0),
      ...priorHistory,
    ];
  }

  let ctl = initialCtl;
  let atl = initialAtl;
  const ctlHistory = [...priorHistory];
  const points: PmcPoint[] = [];

  for (const day of enumerateDays(startDay, endDay)) {
    const tss = fixed(tssByDay.get(day) ?? 0, 1);
    const tsb = ctl - atl;
    ctl += (tss - ctl) / 42;
    atl += (tss - atl) / 7;
    ctlHistory.push(ctl);
    if (ctlHistory.length > 8) ctlHistory.shift();
    const prev7Ctl = ctlHistory.length >= 8
      ? (ctlHistory[0] ?? initialCtl)
      : initialCtl;
    const ramp = ctl - prev7Ctl;
    const point: PmcPoint = {
      day,
      total_tss: tss,
      ctl: fixed(ctl, 2),
      atl: fixed(atl, 2),
      tsb: fixed(tsb, 2),
      ramp_rate_7d: fixed(ramp, 2),
    };
    points.push(point);
    await vault.upsertPmc(point);
  }

  return points;
}

function isValidFromDay(value: string): boolean {
  return /^\d{4}-\d{2}-\d{2}$/.test(value);
}

function isoWeekStart(day: string): string {
  const date = new Date(`${day}T00:00:00Z`);
  if (Number.isNaN(date.valueOf())) return day;
  const weekday = date.getUTCDay();
  const delta = weekday === 0 ? -6 : 1 - weekday;
  date.setUTCDate(date.getUTCDate() + delta);
  return date.toISOString().slice(0, 10);
}

function mean(values: number[], digits: number): number | null {
  if (values.length === 0) return null;
  const total = values.reduce((sum, value) => sum + value, 0);
  return fixed(total / values.length, digits);
}

export async function getFitnessOverview(
  vault: PmcVault,
  requestedDays: number,
): Promise<Record<string, unknown>> {
  const days = Math.min(365, Math.max(7, requestedDays));
  const today = todayIsoUtc();
  const since = shiftIsoDay(today, -(days - 1)) ?? today;
  const pmcRows = await vault.listPmc();
  const inRange = pmcRows
    .filter((row) => {
      const day = readString(row, ["day"]);
      return day >= since && day <= today;
    })
    .sort((left, right) =>
      readString(left, ["day"]).localeCompare(readString(right, ["day"])));

  const dailyPmc = inRange.map((row) => ({
    day: readString(row, ["day"]),
    total_tss: numberValue(row, "total_tss"),
    ctl: numberValue(row, "ctl"),
    atl: numberValue(row, "atl"),
    tsb: numberValue(row, "tsb"),
    ramp_rate_7d: numberValue(row, "ramp_rate_7d"),
  }));

  const latestInRange = dailyPmc.at(-1) ?? null;
  let currentPmc = latestInRange;
  if (!currentPmc) {
    const latest = pmcRows
      .filter((row) => readString(row, ["day"]) <= today)
      .sort((left, right) =>
        readString(left, ["day"]).localeCompare(readString(right, ["day"])))
      .at(-1);
    currentPmc = latest
      ? {
          day: readString(latest, ["day"]),
          total_tss: numberValue(latest, "total_tss"),
          ctl: numberValue(latest, "ctl"),
          atl: numberValue(latest, "atl"),
          tsb: numberValue(latest, "tsb"),
          ramp_rate_7d: numberValue(latest, "ramp_rate_7d"),
        }
      : {
          day: today,
          total_tss: 0,
          ctl: 0,
          atl: 0,
          tsb: 0,
          ramp_rate_7d: 0,
        };
  }

  const rides = await vault.listRides({});
  const ridesInRange = rides.filter((ride) => {
    const day = readString(ride, ["ride_day", "rideDay"]);
    return day >= since && day <= today;
  });

  const weekMap = new Map<string, {
    rides: number;
    duration_s: number;
    tss: number;
    work_kj: number;
    distance_m: number;
  }>();
  for (const ride of ridesInRange) {
    const day = readString(ride, ["ride_day", "rideDay"]);
    const week = isoWeekStart(day);
    const entry = weekMap.get(week) ?? {
      rides: 0,
      duration_s: 0,
      tss: 0,
      work_kj: 0,
      distance_m: 0,
    };
    entry.rides += 1;
    entry.duration_s += readNumber(ride, ["duration_s", "durationS"], 0);
    entry.tss += readNumber(ride, ["tss"], 0);
    entry.work_kj += readNumber(ride, ["work_kj", "workKj"], 0);
    entry.distance_m += readNumber(ride, ["distance_m", "distanceM"], 0);
    weekMap.set(week, entry);
  }

  const weeklyRollups = Array.from(weekMap.entries())
    .sort(([left], [right]) => right.localeCompare(left))
    .map(([weekStart, entry]) => ({
      week_start: weekStart,
      rides: entry.rides,
      duration_s: entry.duration_s,
      hours: fixed(entry.duration_s / 3600, 2),
      tss: fixed(entry.tss, 1),
      work_kj: fixed(entry.work_kj, 1),
      distance_m: fixed(entry.distance_m, 1),
    }));

  const day42 = shiftIsoDay(today, -41) ?? today;
  const day90 = shiftIsoDay(today, -89) ?? today;
  const mmp42 = await buildMmpCurve(vault, rides, day42, today);
  const mmp90 = await buildMmpCurve(vault, rides, day90, today);

  return {
    current_pmc: currentPmc,
    daily_pmc: dailyPmc,
    weekly_rollups: weeklyRollups,
    mmp_42d: mmp42,
    mmp_90d: mmp90,
    cp_estimate_42d: estimateCriticalPower(mmp42),
  };
}

const MMP_DURATIONS = [
  5, 15, 30, 60, 120, 300, 480, 720, 1200, 1800, 3600,
] as const;

async function buildMmpCurve(
  vault: PmcVault,
  rides: VaultJsonObject[],
  startDay: string,
  endDay: string,
): Promise<MmpPoint[]> {
  const maxima = new Map<number, MmpPoint>();
  for (const ride of rides) {
    const day = readString(ride, ["ride_day", "rideDay"]);
    if (day < startDay || day > endDay) continue;
    const rideUuid = readString(ride, ["ride_uuid", "rideUuid"]);
    if (!rideUuid) continue;
    const detail = await vault.getRideDetail(rideUuid);
    if (!detail) continue;
    for (const peak of detail.peaks) {
      const duration = readNumber(peak, ["duration_s", "durationS"], 0);
      const watts = readNumber(peak, ["watts"], 0);
      if (!MMP_DURATIONS.includes(duration as (typeof MMP_DURATIONS)[number])) continue;
      const wPerKgValue = readNumber(peak, ["w_per_kg", "wPerKg"], 0);
      const wPerKg = wPerKgValue > 0 ? wPerKgValue : null;
      const existing = maxima.get(duration);
      if (!existing || watts > existing.watts) {
        maxima.set(duration, { duration_s: duration, watts, w_per_kg: wPerKg });
      }
    }
  }
  return MMP_DURATIONS
    .filter((duration) => maxima.has(duration))
    .map((duration) => maxima.get(duration))
    .filter((point): point is MmpPoint => point !== undefined);
}

function estimateCriticalPower(
  peaks: MmpPoint[],
): CriticalPowerEstimate | null {
  const deduped = new Map<number, number>();
  for (const peak of peaks) {
    if (peak.duration_s < 120 || peak.duration_s > 1200 || peak.watts <= 0) continue;
    const existing = deduped.get(peak.duration_s);
    deduped.set(peak.duration_s, existing === undefined
      ? peak.watts
      : Math.max(existing, peak.watts));
  }
  if (deduped.size < 3) return null;

  const points = Array.from(deduped.entries())
    .sort(([left], [right]) => left - right)
    .map(([duration, watts]) => [duration, watts * duration] as const);
  const n = points.length;
  const sumX = points.reduce((sum, [x]) => sum + x, 0);
  const sumY = points.reduce((sum, [, y]) => sum + y, 0);
  const meanX = sumX / n;
  const meanY = sumY / n;
  let ssXx = 0;
  let ssXy = 0;
  let ssYy = 0;
  for (const [x, y] of points) {
    const dx = x - meanX;
    const dy = y - meanY;
    ssXx += dx * dx;
    ssXy += dx * dy;
    ssYy += dy * dy;
  }
  if (ssXx <= 0 || ssYy <= 0) return null;
  const cp = ssXy / ssXx;
  const wPrime = meanY - cp * meanX;
  const rSquared = Math.max(0, Math.min(1, (ssXy * ssXy) / (ssXx * ssYy)));
  if (cp <= 50 || wPrime < 2000 || rSquared < 0.95) return null;
  const mmp20 = deduped.get(1200);
  const eftp = mmp20
    ? fixed(mmp20 * 0.95, 0)
    : fixed(cp, 0);
  return {
    cp_watts: fixed(cp, 0),
    w_prime_j: fixed(wPrime, 0),
    r_squared: fixed(rSquared, 4),
    eftp_watts: eftp,
  };
}

function hasBiometricValue(row: VaultJsonObject): boolean {
  return [
    "hrv_rmssd_ms",
    "resting_hr_bpm",
    "sleep_duration_s",
    "sleep_deep_s",
    "sleep_rem_s",
    "sleep_light_s",
    "sleep_awake_s",
    "sleep_score",
    "body_battery_high",
    "body_battery_low",
    "body_battery_charged",
    "stress_avg",
    "steps",
    "spo2_avg",
    "weight_kg",
    "cycle_phase",
  ].some((key) => row[key] !== null && row[key] !== undefined);
}

function formatBiometric(row: VaultJsonObject): Record<string, unknown> {
  const restingHr = readNumber(row, ["resting_hr_bpm", "restingHrBpm"], 0);
  const rejected = restingHr !== 0 && (restingHr < 35 || restingHr > 110);
  return {
    day: readString(row, ["day"]),
    hrv_rmssd_ms: readNumber(row, ["hrv_rmssd_ms", "hrvRmssdMs"], 0) || null,
    hrv_status: readString(row, ["hrv_status", "hrvStatus"]) || null,
    resting_hr_bpm: !rejected && restingHr > 0 ? restingHr : null,
    resting_hr_rejected: rejected,
    sleep_duration_s: readNumber(row, ["sleep_duration_s"], 0) || null,
    sleep_deep_s: readNumber(row, ["sleep_deep_s"], 0) || null,
    sleep_rem_s: readNumber(row, ["sleep_rem_s"], 0) || null,
    sleep_light_s: readNumber(row, ["sleep_light_s"], 0) || null,
    sleep_awake_s: readNumber(row, ["sleep_awake_s"], 0) || null,
    sleep_score: readNumber(row, ["sleep_score"], 0) || null,
    body_battery_high: readNumber(row, ["body_battery_high"], 0) || null,
    body_battery_low: readNumber(row, ["body_battery_low"], 0) || null,
    body_battery_charged: readNumber(row, ["body_battery_charged"], 0) || null,
    stress_avg: readNumber(row, ["stress_avg"], 0) || null,
    steps: readNumber(row, ["steps"], 0) || null,
    spo2_avg: readNumber(row, ["spo2_avg"], 0) || null,
    weight_kg: readNumber(row, ["weight_kg"], 0) || null,
    cycle_phase: readString(row, ["cycle_phase"]) || null,
    source: readString(row, ["source"], "garmin_personal"),
  };
}

export async function getBiometricsHistory(
  vault: PmcVault,
  requestedDays: number,
): Promise<Record<string, unknown>> {
  const days = Math.min(365, Math.max(7, requestedDays));
  const today = todayIsoUtc();
  const since = shiftIsoDay(today, -(days - 1)) ?? today;
  const since60 = shiftIsoDay(today, -59) ?? today;
  const rawRows = await vault.listDailyBiometrics(since60, today);
  const validRows = rawRows
    .filter((row) => {
      const day = readString(row, ["day"]);
      return day >= since60 && day <= today && hasBiometricValue(row);
    })
    .sort((left, right) =>
      readString(right, ["day"]).localeCompare(readString(left, ["day"])));

  const recentSince = shiftIsoDay(today, -6) ?? today;
  const recent = validRows.filter((row) =>
    readString(row, ["day"]) >= recentSince);
  const prior = validRows.filter((row) =>
    readString(row, ["day"]) < recentSince);
  const baseline = prior.length > 0 ? prior : validRows;

  const hrvRecent = recent
    .map((row) => readNumber(row, ["hrv_rmssd_ms", "hrvRmssdMs"], 0))
    .filter((value) => value > 0);
  const hrvBaseline = baseline
    .map((row) => readNumber(row, ["hrv_rmssd_ms", "hrvRmssdMs"], 0))
    .filter((value) => value > 0);
  const hrv7d = mean(hrvRecent, 1);
  const hrvBaselineAvg = mean(hrvBaseline, 1);
  const hrvDelta = hrv7d !== null
    && hrvBaselineAvg !== null
    && hrvBaselineAvg > 0
    ? fixed(((hrv7d - hrvBaselineAvg) / hrvBaselineAvg) * 100, 1)
    : null;

  const restingRecent = recent
    .map((row) => readNumber(row, ["resting_hr_bpm", "restingHrBpm"], 0))
    .filter((value) => value >= 35 && value <= 110);
  const restingBaseline = baseline
    .map((row) => readNumber(row, ["resting_hr_bpm", "restingHrBpm"], 0))
    .filter((value) => value >= 35 && value <= 110);
  const restingRejected = validRows
    .map((row) => readNumber(row, ["resting_hr_bpm", "restingHrBpm"], 0))
    .filter((value) => value !== 0 && (value < 35 || value > 110)).length;

  const sleepHours = recent
    .map((row) => readNumber(row, ["sleep_duration_s"], 0))
    .filter((value) => value > 0)
    .map((value) => value / 3600);
  const sleepScores = recent
    .map((row) => readNumber(row, ["sleep_score"], 0))
    .filter((value) => value > 0);
  const bodyBattery = recent
    .map((row) => readNumber(row, ["body_battery_high"], 0))
    .filter((value) => value > 0);

  const biometrics = validRows
    .filter((row) => readString(row, ["day"]) >= since)
    .map(formatBiometric);

  return {
    days,
    summary: {
      latest: validRows.length > 0 ? formatBiometric(validRows[0]!) : null,
      biometrics_days_available: validRows.length,
      baseline_window_days: 60,
      hrv_7d_n: hrvRecent.length,
      hrv_baseline_n: hrvBaseline.length,
      hrv_7d_avg: hrv7d,
      hrv_baseline_avg: hrvBaselineAvg,
      hrv_delta_pct: hrvDelta,
      resting_hr_7d_n: restingRecent.length,
      resting_hr_baseline_n: restingBaseline.length,
      resting_hr_rejected_n: restingRejected,
      resting_hr_7d_avg: mean(restingRecent, 1),
      resting_hr_baseline_avg: mean(restingBaseline, 1),
      sleep_hours_7d_avg: mean(sleepHours, 2),
      sleep_score_7d_avg: mean(sleepScores, 1),
      body_battery_7d_avg: mean(bodyBattery, 1),
      rows_returned: biometrics.length,
    },
    biometrics,
  };
}
