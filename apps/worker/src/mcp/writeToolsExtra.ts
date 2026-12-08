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
  fallback: number | null = null,
): number | null {
  if (!isRecord(input)) return null;
  for (const key of keys) {
    const value = input[key];
    if (value === null) return null;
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

function vault(env: WorkerEnv, userId: string) {
  return env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
}

export async function moveOrCancel(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const sessionId = readString(args, ["session_id", "sessionId"]);
  const action = readString(args, ["action"]);
  if (!sessionId) throw new Error("session_id is required");
  if (!["move", "skip", "delete"].includes(action)) {
    throw new Error("action must be move, skip, or delete");
  }
  const stub = vault(env, userId);
  const sessions = await stub.listPlannedSessions();
  const existing = sessions.find((session) => session.id === sessionId);
  if (!existing) throw new Error(`Session not found: ${sessionId}`);
  if (action === "delete") {
    await stub.deleteSession(sessionId);
    return { action, session_id: sessionId, scheduled: false };
  }
  if (action === "skip") {
    const session = await stub.patchSession(sessionId, { status: "skipped" });
    return { action, session };
  }
  const newDate = readString(args, ["new_date", "newDate"]);
  if (!/^\d{4}-\d{2}-\d{2}$/u.test(newDate)) {
    throw new Error("new_date must be YYYY-MM-DD");
  }
  const session = await stub.patchSession(sessionId, {
    scheduled_date: newDate,
  });
  return { action, session };
}

export async function upsertTrainingBlock(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const name = readString(args, ["name"]).trim();
  const phase = readString(args, ["phase"]);
  const startDate = readString(args, ["start_date", "startDate"]);
  const weeklyHours = readNumber(args, ["weekly_hours_target", "weeklyHoursTarget"], 0);
  if (!name) throw new Error("Training block name is required");
  if (!["base", "build", "peak", "taper", "recovery"].includes(phase)) {
    throw new Error("Invalid training block phase");
  }
  if (!isValidDay(startDate)) {
    throw new Error("start_date must be YYYY-MM-DD");
  }
  const targetDate = readString(args, ["target_date", "targetDate"]);
  const endDate = readString(args, ["end_date", "endDate"]);
  if (targetDate && !isValidDay(targetDate)) {
    throw new Error("target_date must be YYYY-MM-DD");
  }
  if (endDate && !isValidDay(endDate)) {
    throw new Error("end_date must be YYYY-MM-DD");
  }
  if (!weeklyHours || weeklyHours <= 0 || weeklyHours > 35) {
    throw new Error("weekly_hours_target must be greater than 0 and at most 35");
  }
  const constraints = isRecord(args) && isRecord(args.constraints)
    ? args.constraints
    : {};
  const block = await vault(env, userId).upsertTrainingBlock({
    id: readString(args, ["id"]),
    name,
    sport: readString(args, ["sport"]),
    goal_event: readString(args, ["goal_event", "goalEvent"]),
    target_date: targetDate,
    phase,
    start_date: startDate,
    end_date: endDate,
    weekly_hours_target: weeklyHours,
    constraints,
    active: readBoolean(args, ["active"], true),
  });
  return { block };
}

export async function saveNote(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const category = readString(args, ["category"]);
  const content = readString(args, ["content"]).trim();
  if (!category) throw new Error("category is required");
  if (!["injury", "preference", "response", "equipment", "schedule", "health", "general"].includes(category)) {
    throw new Error("Invalid coaching note category");
  }
  if (!content || content.length > 1000) {
    throw new Error("content must be between 1 and 1000 characters");
  }
  const sport = readString(args, ["sport"]);
  if (sport && !["cycling", "running", "strength", "mobility", "other"].includes(sport)) {
    throw new Error("Invalid coaching note sport");
  }
  const note = await vault(env, userId).upsertCoachingNote({
    category,
    sport,
    content,
  });
  return { note_id: typeof note.id === "string" ? note.id : null, note };
}

export async function updateNote(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const noteId = readString(args, ["note_id", "noteId"]);
  if (!noteId) throw new Error("note_id is required");
  const stub = vault(env, userId);
  const existing = (await stub.listCoachingNotes(false))
    .find((note) => note.id === noteId);
  if (!existing) throw new Error(`Coaching note not found: ${noteId}`);
  const category = readString(args, ["category"], readString(existing, ["category"]));
  if (!["injury", "preference", "response", "equipment", "schedule", "health", "general"].includes(category)) {
    throw new Error("Invalid coaching note category");
  }
  let sport: string | null = typeof existing.sport === "string"
    ? existing.sport
    : null;
  if (isRecord(args) && Object.prototype.hasOwnProperty.call(args, "sport")) {
    sport = typeof args.sport === "string" ? args.sport : null;
  }
  if (sport && !["cycling", "running", "strength", "mobility", "other"].includes(sport)) {
    throw new Error("Invalid coaching note sport");
  }
  const content = readString(args, ["content"], readString(existing, ["content"])).trim();
  if (!content || content.length > 1000) {
    throw new Error("content must be between 1 and 1000 characters");
  }
  const note = await stub.upsertCoachingNote({
    id: noteId,
    category,
    sport,
    content,
  });
  return { note_id: noteId, note };
}

export async function archiveNote(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const noteId = readString(args, ["note_id", "noteId"]);
  if (!noteId) throw new Error("note_id is required");
  await vault(env, userId).archiveCoachingNote(noteId);
  return { note_id: noteId, active: false };
}

export async function updateActivity(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const rideUuid = readString(args, ["activity_uuid", "rideUuid", "ride_uuid"]);
  if (!rideUuid) throw new Error("activity_uuid or ride_uuid is required");
  if (!isRecord(args)) throw new Error("Invalid activity metadata");
  const stub = vault(env, userId);
  const input: Record<string, unknown> = {};
  for (const key of ["name", "notes", "rpe", "feel", "workout_id", "tss_override"]) {
    if (Object.prototype.hasOwnProperty.call(args, key)) input[key] = args[key];
  }
  const activity = await stub.patchRide(rideUuid, input);
  if (!activity) throw new Error(`Activity not found: ${rideUuid}`);
  return { activity };
}

export async function archiveWorkout(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const workoutId = readString(args, ["workout_id", "workoutId"]);
  if (!workoutId) throw new Error("workout_id is required");
  const stub = vault(env, userId);
  if (!await stub.getWorkout(workoutId)) {
    throw new Error(`Workout not found: ${workoutId}`);
  }
  await stub.archiveWorkout(workoutId);
  return { workout_id: workoutId, archived: true };
}

export async function logThreshold(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const effectiveFrom = readString(args, ["effective_from", "effectiveFrom"]);
  if (!effectiveFrom) throw new Error("effective_from is required");
  const threshold = await vault(env, userId).upsertThreshold({
    effective_from: effectiveFrom,
    ftp_watts: readNumber(args, ["ftp_watts", "ftpWatts"]),
    threshold_pace_s_per_km: readNumber(
      args,
      ["threshold_pace_s_per_km", "thresholdPaceSPerKm"],
    ),
    lthr_bpm: readNumber(args, ["lthr_bpm", "lthrBpm"]),
    hrmax_bpm: readNumber(args, ["hrmax_bpm", "hrmaxBpm"]),
    hrrest_bpm: readNumber(args, ["hrrest_bpm", "hrrestBpm"]),
    cp_watts: readNumber(args, ["cp_watts", "cpWatts"]),
    w_prime_j: readNumber(args, ["w_prime_j", "wPrimeJ"]),
    weight_kg: readNumber(args, ["weight_kg", "weightKg"]),
    notes: readString(args, ["notes"]),
  });
  return { threshold };
}
