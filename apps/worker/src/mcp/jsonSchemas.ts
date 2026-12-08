import cyclingWorkoutSchema from "@paincave/contracts/schemas/cycling-workout.schema.json";
import runningWorkoutSchema from "@paincave/contracts/schemas/running-workout.schema.json";
import strengthWorkoutSchema from "@paincave/contracts/schemas/strength-workout.schema.json";

function objectSchema(
  properties: Record<string, object>,
  required: string[] = [],
  additionalProperties = false,
): Record<string, unknown> {
  return {
    type: "object",
    properties,
    required,
    additionalProperties,
  };
}

function integerSchema(
  minimum: number,
  maximum: number,
): Record<string, unknown> {
  return { type: "integer", minimum, maximum };
}

const sportEnum = {
  type: "string",
  enum: ["cycling", "running", "strength", "mobility", "cardio", "other"],
};

export const readToolJsonSchemas: Record<
  string,
  Record<string, unknown>
> = {
  get_health_and_training_brief: objectSchema({
    days: integerSchema(7, 30),
  }),
  get_biometrics_history: objectSchema({
    days: integerSchema(7, 180),
  }),
  get_athlete_context: objectSchema({}),
  get_fitness_overview: objectSchema({
    days: integerSchema(7, 365),
  }),
  list_recent_rides: objectSchema({
    days: integerSchema(1, 365),
    limit: integerSchema(1, 100),
    source: { type: "string" },
    sport: sportEnum,
    include_details: { type: "boolean" },
  }),
  list_activities: objectSchema({
    start_date: { type: "string", format: "date" },
    end_date: { type: "string", format: "date" },
    days: integerSchema(1, 365),
    limit: integerSchema(1, 100),
    sport: sportEnum,
    source: { type: "string" },
    include_details: { type: "boolean" },
  }),
  get_ride_detail: objectSchema({
    ride_uuid: { type: "string" },
  }, ["ride_uuid"]),
  get_activity_detail: objectSchema({
    activity_uuid: { type: "string" },
    ride_uuid: { type: "string" },
  }),
  get_ride_timeseries: objectSchema({
    ride_uuid: { type: "string" },
    bucket_seconds: integerSchema(5, 300),
  }, ["ride_uuid"]),
  get_calendar: objectSchema({
    start_date: { type: "string", format: "date" },
    end_date: { type: "string", format: "date" },
  }, ["start_date", "end_date"]),
  list_workouts: objectSchema({
    sport: { type: "string" },
    category: { type: "string" },
    query: { type: "string" },
    limit: integerSchema(1, 100),
    include_spec: { type: "boolean" },
  }),
  get_workout: objectSchema({
    workout_id: { type: "string" },
  }, ["workout_id"]),
  export_workout: objectSchema({
    workout_id: { type: "string" },
    format: { type: "string", enum: ["zwo", "erg", "mrc", "fit"] },
  }, ["workout_id", "format"]),
  compare_activities: objectSchema({
    activity_uuids: {
      type: "array",
      minItems: 2,
      maxItems: 20,
      items: { type: "string" },
    },
  }, ["activity_uuids"]),
  get_aerobic_trends: objectSchema({
    sport: sportEnum,
    days: integerSchema(7, 365),
    workout_id: { type: "string" },
  }),
  get_training_history_summary: objectSchema({
    years: integerSchema(1, 15),
    sport: { type: "string" },
  }),
};

const workoutSpecJson = {
  oneOf: [
    cyclingWorkoutSchema,
    runningWorkoutSchema,
    strengthWorkoutSchema,
  ],
};

const constraintsJson = {
  type: "object",
  additionalProperties: false,
  properties: {
    mon: { type: "string", enum: ["rest", "train"] },
    tue: { type: "string", enum: ["rest", "train"] },
    wed: { type: "string", enum: ["rest", "train"] },
    thu: { type: "string", enum: ["rest", "train"] },
    fri: { type: "string", enum: ["rest", "train"] },
    sat: { type: "string", enum: ["rest", "train"] },
    sun: { type: "string", enum: ["rest", "train"] },
  },
};

export const writeToolJsonSchemas: Record<
  string,
  Record<string, unknown>
> = {
  create_workout: objectSchema({
    spec: workoutSpecJson,
    dry_run: { type: "boolean" },
  }, ["spec"]),
  update_workout: objectSchema({
    workout_id: { type: "string" },
    spec: workoutSpecJson,
    dry_run: { type: "boolean" },
  }, ["workout_id", "spec"]),
  schedule_workout: objectSchema({
    scheduled_date: { type: "string", format: "date" },
    workout_id: { type: "string" },
    coach_rationale: { type: "string" },
    replace_existing: { type: "boolean" },
    dry_run: { type: "boolean" },
  }, ["scheduled_date", "workout_id"]),
  schedule_batch: objectSchema({
    sessions: {
      type: "array",
      minItems: 1,
      maxItems: 50,
      items: objectSchema({
        scheduled_date: { type: "string", format: "date" },
        workout_id: { type: "string" },
        coach_rationale: { type: "string" },
        replace_existing: { type: "boolean" },
      }, ["scheduled_date", "workout_id"]),
    },
    dry_run: { type: "boolean" },
  }, ["sessions"]),
  move_or_cancel_session: objectSchema({
    session_id: { type: "string" },
    action: { type: "string", enum: ["move", "skip", "delete"] },
    new_date: { type: "string", format: "date" },
    reason: { type: "string" },
  }, ["session_id", "action"]),
  upsert_training_block: objectSchema({
    id: { type: "string" },
    name: { type: "string" },
    sport: { type: "string" },
    goal_event: { type: "string" },
    target_date: { type: "string", format: "date" },
    phase: { type: "string", enum: ["base", "build", "peak", "taper", "recovery"] },
    start_date: { type: "string", format: "date" },
    end_date: { type: "string", format: "date" },
    weekly_hours_target: { type: "number" },
    constraints: constraintsJson,
    active: { type: "boolean" },
  }, ["name", "phase", "start_date", "weekly_hours_target"]),
  save_memory_note: objectSchema({
    category: { type: "string", enum: ["injury", "preference", "response", "equipment", "schedule", "health", "general"] },
    sport: { type: "string", enum: ["cycling", "running", "strength", "mobility", "other"] },
    content: { type: "string", maxLength: 1000 },
  }, ["category", "content"]),
  update_memory_note: objectSchema({
    note_id: { type: "string" },
    category: { type: "string", enum: ["injury", "preference", "response", "equipment", "schedule", "health", "general"] },
    sport: { type: ["string", "null"] },
    content: { type: "string", maxLength: 1000 },
  }, ["note_id"]),
  archive_memory_note: objectSchema({
    note_id: { type: "string" },
  }, ["note_id"]),
  update_activity_metadata: objectSchema({
    activity_uuid: { type: "string" },
    name: { type: "string", maxLength: 200 },
    notes: { type: "string", maxLength: 2000 },
    rpe: { type: ["integer", "null"], minimum: 1, maximum: 10 },
    feel: { type: ["integer", "null"], minimum: 1, maximum: 5 },
    workout_id: { type: ["string", "null"] },
    tss_override: { type: ["number", "null"], minimum: 0, maximum: 1000 },
  }, ["activity_uuid"]),
  archive_workout: objectSchema({
    workout_id: { type: "string" },
  }, ["workout_id"]),
  save_coaching_note: objectSchema({
    category: { type: "string", enum: ["injury", "preference", "response", "equipment", "schedule", "health", "general"] },
    sport: { type: "string", enum: ["cycling", "running", "strength", "mobility", "other"] },
    content: { type: "string", maxLength: 1000 },
  }, ["category", "content"]),
  archive_coaching_note: objectSchema({
    note_id: { type: "string" },
  }, ["note_id"]),
  log_threshold_update: objectSchema({
    effective_from: { type: "string", format: "date" },
    ftp_watts: integerSchema(50, 600),
    threshold_pace_s_per_km: { type: "number", minimum: 120, maximum: 900 },
    lthr_bpm: integerSchema(100, 230),
    hrmax_bpm: integerSchema(120, 240),
    hrrest_bpm: integerSchema(30, 120),
    cp_watts: integerSchema(50, 600),
    w_prime_j: integerSchema(2000, 60000),
    weight_kg: { type: "number", minimum: 35, maximum: 200 },
    notes: { type: "string", maxLength: 500 },
  }, ["effective_from"]),
};
