import type { WorkerEnv } from "../lib/types";
import type { AnyWorkoutSpec } from "@paincave/contracts";
import {
  archiveNote,
  archiveWorkout,
  logThreshold,
  moveOrCancel,
  saveNote,
  updateActivity,
  updateNote,
  upsertTrainingBlock,
} from "./writeToolsExtra";

interface WorkoutValidation {
  durationS: number;
  sport: string;
  category: string;
  predictedNp: number | null;
  predictedIf: number | null;
  predictedTss: number;
  ftp: number;
}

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

function vault(env: WorkerEnv, userId: string) {
  return env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
}

function cyclingDurationAndLoad(
  spec: Record<string, unknown>,
  ftp: number,
): { durationS: number; predictedTss: number; predictedNp: number; predictedIf: number } {
  let duration = 0;
  let wattSeconds = 0;
  const visit = (step: unknown): void => {
    if (!isRecord(step)) return;
    if (step.type === "repeat") {
      const count = typeof step.count === "number" ? Math.max(1, Math.floor(step.count)) : 1;
      if (count < 2 || count > 50) {
        throw new Error("Repeat counts must be between 2 and 50");
      }
      const nested = Array.isArray(step.steps) ? step.steps : [];
      for (let repeat = 0; repeat < count; repeat += 1) {
        nested.forEach((nestedStep) => {
          if (isRecord(nestedStep) && nestedStep.type === "repeat") {
            throw new Error("Nested repeat steps are not allowed");
          }
          visit(nestedStep);
        });
      }
      return;
    }
    if (step.type === "slope"
      && typeof step.grade_pct === "number"
      && (step.grade_pct < -10 || step.grade_pct > 20)) {
      throw new Error("Slope grade must be between -10.0 and 20.0 percent");
    }
    const seconds = typeof step.duration_s === "number"
      ? Math.max(0, step.duration_s)
      : 0;
    duration += seconds;
    let watts = ftp;
    if (typeof step.target_watts === "number") watts = step.target_watts;
    if (typeof step.target_ftp === "number") watts = step.target_ftp * ftp;
    if (typeof step.start_watts === "number" && typeof step.end_watts === "number") {
      watts = (step.start_watts + step.end_watts) / 2;
    }
    if (typeof step.start_ftp === "number" && typeof step.end_ftp === "number") {
      watts = ((step.start_ftp + step.end_ftp) / 2) * ftp;
    }
    const ratio = ftp > 0 ? watts / ftp : 0;
    if (ratio < 0.25 || ratio > 2.5) {
      throw new Error("Cycling targets must be within 0.25 to 2.50 FTP");
    }
    if (seconds > 120 && ratio > 1.5) {
      throw new Error("Sustained cycling blocks over 120s cannot exceed 1.50 FTP");
    }
    if (seconds > 1200 && ratio > 1.1) {
      throw new Error("Sustained cycling blocks over 1200s cannot exceed 1.10 FTP");
    }
    wattSeconds += watts * seconds;
  };
  if (Array.isArray(spec.steps)) spec.steps.forEach(visit);
  const avgWatts = duration > 0 ? wattSeconds / duration : 0;
  const intensity = ftp > 0 ? avgWatts / ftp : 0;
  const tss = duration > 0
    ? (duration / 3600) * intensity * intensity * 100
    : 0;
  return {
    durationS: duration,
    predictedTss: Math.round((tss + Number.EPSILON) * 10) / 10,
    predictedNp: Math.round(avgWatts),
    predictedIf: Math.round((intensity + Number.EPSILON) * 100) / 100,
  };
}

function runningDuration(spec: Record<string, unknown>): number {
  let duration = 0;
  const visit = (step: unknown): void => {
    if (!isRecord(step)) return;
    if (step.type === "repeat") {
      const count = typeof step.count === "number" ? step.count : 1;
      const nested = Array.isArray(step.steps) ? step.steps : [];
      for (let repeat = 0; repeat < count; repeat += 1) nested.forEach(visit);
      return;
    }
    if (typeof step.duration_s === "number") duration += step.duration_s;
  };
  if (Array.isArray(spec.steps)) spec.steps.forEach(visit);
  return duration;
}

function strengthDuration(spec: Record<string, unknown>): number {
  if (typeof spec.estimated_duration_min === "number") {
    return spec.estimated_duration_min * 60;
  }
  let duration = 0;
  if (!Array.isArray(spec.blocks)) return 0;
  for (const block of spec.blocks) {
    if (!isRecord(block) || !Array.isArray(block.exercises)) continue;
    for (const exercise of block.exercises) {
      if (!isRecord(exercise)) continue;
      const sets = typeof exercise.sets === "number" ? exercise.sets : 1;
      duration += sets * 60;
      if (typeof exercise.rest_s === "number") {
        duration += Math.max(0, exercise.rest_s) * (sets - 1);
      }
    }
  }
  return duration;
}

async function validateWorkout(
  env: WorkerEnv,
  userId: string,
  specValue: unknown,
): Promise<WorkoutValidation> {
  if (!isRecord(specValue)) throw new Error("spec must be an object");
  if (specValue.schema_version !== 1) throw new Error("schema_version must be 1");
  const name = typeof specValue.name === "string" ? specValue.name.trim() : "";
  if (!name || name.length > 120) throw new Error("Workout name must be 1..=120 characters");
  const sport = typeof specValue.sport === "string" ? specValue.sport : "";
  const category = typeof specValue.category === "string" ? specValue.category : "custom";
  const stub = vault(env, userId);
  const thresholds = await stub.listThresholds();
  const ftp = typeof thresholds[0]?.ftp_watts === "number"
    ? thresholds[0].ftp_watts
    : 200;
  let duration = 0;
  let predictedTss = 0;
  let predictedNp: number | null = null;
  let predictedIf: number | null = null;
  if (sport === "cycling") {
    if (!Array.isArray(specValue.steps)) throw new Error("Cycling workout steps are required");
    const load = cyclingDurationAndLoad(specValue, ftp);
    duration = load.durationS;
    predictedTss = load.predictedTss;
    predictedNp = load.predictedNp;
    predictedIf = load.predictedIf;
  } else if (sport === "running") {
    if (!Array.isArray(specValue.steps)) throw new Error("Running workout steps are required");
    duration = runningDuration(specValue);
  } else if (sport === "strength") {
    if (!Array.isArray(specValue.blocks)) throw new Error("Strength workout blocks are required");
    duration = strengthDuration(specValue);
  } else {
    throw new Error("Invalid workout sport");
  }
  if (duration < 300 || duration > 21600) {
    throw new Error("Workout duration must be between 300s and 21600s");
  }
  return {
    durationS: duration,
    sport,
    category,
    predictedNp,
    predictedIf,
    predictedTss,
    ftp,
  };
}

export async function dispatchWriteTool(
  env: WorkerEnv,
  userId: string,
  name: string,
  args: object,
): Promise<Record<string, unknown> | null> {
  const stub = vault(env, userId);
  switch (name) {
    case "create_workout":
      return createWorkout(env, userId, args);
    case "update_workout":
      return updateWorkout(env, userId, args);
    case "schedule_workout":
      return scheduleWorkout(env, userId, args);
    case "schedule_batch": {
      const batchResult: unknown = await stub.scheduleBatch(args);
      return isRecord(batchResult) ? { ...batchResult } : {};
    }
    case "move_or_cancel_session":
      return moveOrCancel(env, userId, args);
    case "upsert_training_block":
      return upsertTrainingBlock(env, userId, args);
    case "save_memory_note":
    case "save_coaching_note":
      return saveNote(env, userId, args);
    case "update_memory_note":
      return updateNote(env, userId, args);
    case "archive_memory_note":
    case "archive_coaching_note":
      return archiveNote(env, userId, args);
    case "update_activity_metadata":
      return updateActivity(env, userId, args);
    case "archive_workout":
      return archiveWorkout(env, userId, args);
    case "log_threshold_update":
      return logThreshold(env, userId, args);
    default:
      return null;
  }
}

async function createWorkout(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  if (!isRecord(args) || !isRecord(args.spec)) {
    throw new Error("spec must be an object");
  }
  const spec = args.spec as AnyWorkoutSpec;
  const validated = await validateWorkout(env, userId, spec);
  const dryRun = readBoolean(args, ["dry_run", "dryRun"], false);
  if (dryRun) {
    return {
      dry_run: true,
      valid: true,
      sport: validated.sport,
      predicted: {
        duration_s: validated.durationS,
        np_watts: validated.predictedNp,
        if: validated.predictedIf,
        tss: validated.predictedTss,
      },
      warnings: [],
    };
  }
  const workout = await vault(env, userId).upsertWorkout({
    name: readString(spec, ["name"]).trim(),
    description: readString(spec, ["description"]),
    category: validated.category,
    sport: validated.sport,
    spec,
    duration_s: validated.durationS,
    predicted_np: validated.predictedNp,
    predicted_if: validated.predictedIf,
    predicted_tss: validated.predictedTss,
    zone_distribution: {},
    version: 1,
    created_by: "llm",
  });
  return {
    dry_run: false,
    workout_id: typeof workout.id === "string" ? workout.id : null,
    sport: validated.sport,
    workout,
    predicted: {
      duration_s: validated.durationS,
      np_watts: validated.predictedNp,
      if: validated.predictedIf,
      tss: validated.predictedTss,
    },
    warnings: [],
  };
}

async function updateWorkout(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  if (!isRecord(args) || !isRecord(args.spec)) {
    throw new Error("spec must be an object");
  }
  const spec = args.spec as AnyWorkoutSpec;
  const workoutId = readString(args, ["workout_id", "workoutId"]);
  if (!workoutId) throw new Error("workout_id is required");
  const stub = vault(env, userId);
  const existing = await stub.getWorkout(workoutId);
  if (!existing) throw new Error(`Workout not found: ${workoutId}`);
  const validated = await validateWorkout(env, userId, spec);
  const dryRun = readBoolean(args, ["dry_run", "dryRun"], false);
  if (dryRun) {
    return {
      dry_run: true,
      workout_id: workoutId,
      sport: validated.sport,
      predicted: {
        duration_s: validated.durationS,
        np_watts: validated.predictedNp,
        if: validated.predictedIf,
        tss: validated.predictedTss,
      },
      warnings: [],
    };
  }
  const version = typeof existing.version === "number"
    ? existing.version + 1
    : 2;
  const workout = await stub.upsertWorkout({
    id: workoutId,
    name: readString(spec, ["name"]).trim(),
    description: readString(spec, ["description"]),
    category: validated.category,
    sport: validated.sport,
    spec,
    duration_s: validated.durationS,
    predicted_np: validated.predictedNp,
    predicted_if: validated.predictedIf,
    predicted_tss: validated.predictedTss,
    zone_distribution: {},
    version,
    created_by: "llm",
  });
  return {
    dry_run: false,
    workout_id: workoutId,
    sport: validated.sport,
    workout,
    predicted: {
      duration_s: validated.durationS,
      np_watts: validated.predictedNp,
      if: validated.predictedIf,
      tss: validated.predictedTss,
    },
    warnings: [],
  };
}

async function scheduleWorkout(
  env: WorkerEnv,
  userId: string,
  args: object,
): Promise<Record<string, unknown>> {
  const scheduledDate = readString(args, ["scheduled_date", "scheduledDate"]);
  const workoutId = readString(args, ["workout_id", "workoutId"]);
  if (!isValidDay(scheduledDate)) throw new Error("scheduled_date must be YYYY-MM-DD");
  if (!workoutId) throw new Error("workout_id is required");
  const stub = vault(env, userId);
  const workout = await stub.getWorkout(workoutId);
  if (!workout) throw new Error(`Workout not found: ${workoutId}`);
  const replace = readBoolean(args, ["replace_existing", "replaceExisting"], false);
  const dryRun = readBoolean(args, ["dry_run", "dryRun"], false);
  if (!replace) {
    const existing = await stub.listPlannedSessions(scheduledDate, scheduledDate);
    if (existing.some((session) => session.status === "planned")) {
      throw new Error("A planned session already exists on this date; pass replace_existing=true");
    }
  }
  if (dryRun) {
    return {
      dry_run: true,
      scheduled: false,
      would_schedule: true,
      scheduled_date: scheduledDate,
      workout_id: workoutId,
      replace_existing: replace,
      warnings: [],
    };
  }
  if (replace) {
    const existing = await stub.listPlannedSessions(scheduledDate, scheduledDate);
    for (const session of existing) {
      if (session.status === "planned" && typeof session.id === "string") {
        await stub.deleteSession(session.id);
      }
    }
  }
  const session = await stub.scheduleSession({
    scheduled_date: scheduledDate,
    workout_id: workoutId,
    status: "planned",
    coach_rationale: readString(args, ["coach_rationale", "coachRationale"]),
    completed_ride_uuid: null,
  });
  return {
    dry_run: false,
    scheduled: true,
    session_id: typeof session.id === "string" ? session.id : null,
    scheduled_date: scheduledDate,
    workout_id: workoutId,
    warnings: [],
  };
}
