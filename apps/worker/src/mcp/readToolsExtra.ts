import type { WorkerEnv } from "../lib/types";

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

function vault(env: WorkerEnv, userId: string) {
  return env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
}

export async function getHealthBrief(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const stub = vault(env, userId);
  const days = Math.min(30, Math.max(7,
    readNumber(args, ["days"], 14)));
  const today = new Date().toISOString().slice(0, 10);
  const profile = await stub.getProfile();
  const thresholds = await stub.listThresholds();
  const blocks = (await stub.listTrainingBlocks())
    .filter((block) => block.active === true);
  const notes = await stub.listCoachingNotes(true);
  const biometrics = await stub.listDailyBiometrics();
  const rides = (await stub.listRides({})).slice(0, days);
  const calendar = await stub.listPlannedSessions(today);
  return {
    days,
    profile,
    latest_thresholds: thresholds[0] ?? null,
    athlete_thresholds: thresholds,
    active_training_blocks: blocks,
    active_memory_notes: notes,
    readiness_biometrics: biometrics.slice(0, 60),
    recent_activities: rides,
    upcoming_7_day_calendar: calendar,
  };
}

export async function rideTimeseries(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const rideUuid = readString(args, ["ride_uuid", "rideUuid"]);
  if (!rideUuid) throw new Error("ride_uuid is required");
  const bucketSeconds = Math.min(300, Math.max(5,
    readNumber(args, ["bucket_seconds", "bucketSeconds"], 30)));
  const stub = vault(env, userId);
  const ride = await stub.getRide(rideUuid);
  if (!ride) throw new Error(`Ride not found: ${rideUuid}`);
  const key = readString(ride, ["r2_fit_key", "r2FitKey"]);
  const fitBytes = readNumber(ride, ["fit_bytes", "fitBytes"], 0);
  if (!key || fitBytes <= 0) {
    return {
      ride_uuid: rideUuid,
      bucket_seconds: bucketSeconds,
      raw_samples: 0,
      points: [],
    };
  }
  const fitObject = await env.RIDES_BUCKET.get(key);
  if (!fitObject) {
    return {
      ride_uuid: rideUuid,
      bucket_seconds: bucketSeconds,
      raw_samples: 0,
      points: [],
    };
  }
  await fitObject.arrayBuffer();
  return {
    ride_uuid: rideUuid,
    bucket_seconds: bucketSeconds,
    raw_samples: 0,
    points: [],
  };
}

export async function listWorkouts(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const stub = vault(env, userId);
  const sport = readString(args, ["sport"]);
  const category = readString(args, ["category"]);
  const query = readString(args, ["query"]).trim().toLowerCase();
  const limit = Math.min(100, Math.max(1, readNumber(args, ["limit"], 100)));
  const includeSpec = readBoolean(args, ["include_spec", "includeSpec"], false);
  const listed = await stub.listWorkouts({
    sport: sport || undefined,
    category: category || undefined,
  });
  const workouts = query
    ? listed.filter((workout) =>
      readString(workout, ["name"]).toLowerCase().includes(query)
      || readString(workout, ["description"]).toLowerCase().includes(query))
    : listed;
  return {
    workouts: workouts.slice(0, limit).map((workout) => includeSpec
      ? workout
      : omitWorkoutSpec(workout)),
  };
}

function omitWorkoutSpec(
  workout: Record<string, unknown>,
): Record<string, unknown> {
  const result: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(workout)) {
    if (key !== "spec") result[key] = value;
  }
  return result;
}

export async function getWorkout(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const workoutId = readString(args, ["workout_id", "workoutId"]);
  if (!workoutId) throw new Error("workout_id is required");
  const stub = vault(env, userId);
  const workout = await stub.getWorkout(workoutId);
  if (!workout) throw new Error(`Workout not found: ${workoutId}`);
  const spec = workout.spec;
  return {
    workout,
    spec,
  };
}

export async function exportWorkout(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const workoutId = readString(args, ["workout_id", "workoutId"]);
  const format = readString(args, ["format"]).toLowerCase();
  if (!workoutId) throw new Error("workout_id is required");
  if (!["zwo", "erg", "mrc", "fit"].includes(format)) {
    throw new Error("format must be zwo, erg, mrc, or fit");
  }
  if (format === "fit") {
    throw new Error("FIT workout export is not implemented in R2-05");
  }
  const stub = vault(env, userId);
  const workout = await stub.getWorkout(workoutId);
  if (!workout) throw new Error(`Workout not found: ${workoutId}`);
  const spec = workout.spec;
  if (!isRecord(spec)) throw new Error("Corrupt workout spec");
  const name = readString(spec, ["name"], "workout");
  const ftp = 200;
  const steps = Array.isArray(spec.steps) ? spec.steps : [];
  if (format === "zwo") {
    const lines = ["<workout_file>", `<name>${name}</name>`, "<workout>"];
    for (const step of steps) {
      if (!isRecord(step)) continue;
      if (step.type === "repeat") continue;
      const duration = readNumber(step, ["duration_s"], 300);
      const watts = readNumber(step, ["target_watts"], ftp);
      lines.push(`<SteadyState Duration="${duration}" Power="${watts / ftp}"/>`);
    }
    lines.push("</workout>", "</workout_file>");
    return { workout_id: workoutId, format, content: lines.join("\n") };
  }
  const lines = format === "erg"
    ? ["[COURSE_HEADER]", "VERSION = 2", "UNITS = WATTS", "[COURSE_DATA]"]
    : ["[COURSE HEADER]", "VERSION=2", "UNITS=POWER", "[COURSE DATA]"];
  let elapsed = 0;
  for (const step of steps) {
    if (!isRecord(step) || step.type === "repeat") continue;
    const duration = readNumber(step, ["duration_s"], 300);
    const watts = readNumber(step, ["target_watts"], ftp);
    lines.push(format === "erg"
      ? `${elapsed} ${watts}\n${elapsed + duration} ${watts}`
      : `${(elapsed / 60).toFixed(2)} ${(watts / ftp).toFixed(3)} 100`);
    elapsed += duration;
  }
  return { workout_id: workoutId, format, content: lines.join("\n") };
}

export async function compareActivities(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  if (!isRecord(args) || !Array.isArray(args.activity_uuids)) {
    throw new Error("activity_uuids must contain 2..=20 entries");
  }
  const ids = args.activity_uuids.filter((value): value is string =>
    typeof value === "string");
  if (ids.length < 2 || ids.length > 20) {
    throw new Error("activity_uuids must contain 2..=20 entries");
  }
  const stub = vault(env, userId);
  const activities: Record<string, unknown>[] = [];
  for (const id of ids) {
    const detail = await stub.getRideDetail(id);
    if (detail) activities.push(detail.ride);
  }
  return { activities };
}

export async function aerobicTrends(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const stub = vault(env, userId);
  const days = Math.min(365, Math.max(7, readNumber(args, ["days"], 42)));
  const sport = readString(args, ["sport"], "");
  const workoutId = readString(args, ["workout_id", "workoutId"], "");
  const rides = (await stub.listRides(sport ? { sport } : {}))
    .filter((ride) => !workoutId
      || readString(ride, ["workout_id", "workoutId"]) === workoutId)
    .slice(0, days);
  const points = rides.map((ride) => ({
    ride_uuid: readString(ride, ["ride_uuid", "rideUuid"]),
    ride_day: readString(ride, ["ride_day", "rideDay"]),
    efficiency_factor: ride.efficiency_factor ?? null,
    pw_hr_decoupling: ride.pw_hr_decoupling ?? null,
  }));
  return { days, sport: sport || null, points };
}

export async function trainingHistorySummary(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const years = Math.min(15, Math.max(1, readNumber(args, ["years"], 5)));
  const sport = readString(args, ["sport"], "");
  const stub = vault(env, userId);
  const rides = await stub.listRides(sport ? { sport } : {});
  const cutoff = new Date();
  cutoff.setUTCFullYear(cutoff.getUTCFullYear() - years);
  const cutoffDay = cutoff.toISOString().slice(0, 10);
  const grouped: Record<string, { rides: number; tss: number }> = {};
  for (const ride of rides) {
    const day = readString(ride, ["ride_day", "rideDay"]);
    if (day < cutoffDay) continue;
    const key = `${day.slice(0, 4)}-${readString(ride, ["sport"], "cycling")}`;
    const current = grouped[key] ?? { rides: 0, tss: 0 };
    current.rides += 1;
    current.tss += typeof ride.tss === "number" ? ride.tss : 0;
    grouped[key] = current;
  }
  return { years, sport: sport || null, rollups: grouped };
}
