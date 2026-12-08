import { z } from "zod/v3";

export const emptyObjectSchema = z.object({}).strict();

const cyclingSteady = z.object({
  type: z.literal("steady"),
  duration_s: z.number().int().min(5).max(14400),
  target_ftp: z.number().positive().optional(),
  target_watts: z.number().int().min(1).max(2500).optional(),
  cadence_rpm: z.number().int().min(40).max(140).optional(),
  label: z.string().max(80).optional(),
  text_cue: z.string().max(200).optional(),
}).strict();

const cyclingRamp = z.object({
  type: z.literal("ramp"),
  duration_s: z.number().int().min(10).max(7200),
  start_ftp: z.number().positive().optional(),
  end_ftp: z.number().positive().optional(),
  start_watts: z.number().int().min(1).max(2500).optional(),
  end_watts: z.number().int().min(1).max(2500).optional(),
  cadence_rpm: z.number().int().min(40).max(140).optional(),
  label: z.string().max(80).optional(),
  text_cue: z.string().max(200).optional(),
}).strict();

const cyclingSlope = z.object({
  type: z.literal("slope"),
  duration_s: z.number().int().min(5).max(14400),
  grade_pct: z.number().min(-10).max(20),
  cadence_rpm: z.number().int().min(40).max(140).optional(),
  label: z.string().max(80).optional(),
  text_cue: z.string().max(200).optional(),
}).strict();

const cyclingFreeRide = z.object({
  type: z.literal("free_ride"),
  duration_s: z.number().int().min(5).max(14400),
  resistance_pct: z.number().int().min(0).max(100).optional(),
  cadence_rpm: z.number().int().min(40).max(140).optional(),
  label: z.string().max(80).optional(),
  text_cue: z.string().max(200).optional(),
}).strict();

const cyclingAtomic = z.union([
  cyclingSteady,
  cyclingRamp,
  cyclingSlope,
  cyclingFreeRide,
]);

const cyclingRepeat = z.object({
  type: z.literal("repeat"),
  count: z.number().int().min(2).max(50),
  steps: z.array(cyclingAtomic).min(1).max(20),
  label: z.string().max(80).optional(),
}).strict();

const cyclingStep = z.union([cyclingRepeat, cyclingAtomic]);

const cyclingWorkout = z.object({
  schema_version: z.literal(1),
  sport: z.literal("cycling"),
  name: z.string().min(1).max(120),
  description: z.string().max(1000).optional(),
  category: z.enum([
    "recovery",
    "endurance",
    "tempo",
    "sweet_spot",
    "threshold",
    "vo2max",
    "anaerobic",
    "sprint",
    "test",
    "custom",
  ]),
  steps: z.array(cyclingStep).min(1).max(100),
}).strict();

const runningAtomic = z.object({
  type: z.enum([
    "warmup",
    "steady",
    "interval",
    "recovery",
    "cooldown",
  ]),
  duration_s: z.number().int().min(10).max(21600).optional(),
  distance_m: z.number().int().min(50).max(100000).optional(),
  pace_zone: z.enum([
    "recovery",
    "easy",
    "marathon",
    "threshold",
    "interval",
    "repetition",
  ]).optional(),
  pace_range_s_per_km: z.tuple([
    z.number().min(120).max(900),
    z.number().min(120).max(900),
  ]).optional(),
  hr_zone: z.enum(["Z1", "Z2", "Z3", "Z4", "Z5"]).optional(),
  hr_range_bpm: z.tuple([
    z.number().int().min(60).max(230),
    z.number().int().min(60).max(230),
  ]).optional(),
  rpe: z.number().int().min(1).max(10).optional(),
  open_target: z.boolean().optional(),
  label: z.string().max(80).optional(),
  text_cue: z.string().max(200).optional(),
}).strict();

const runningRepeat = z.object({
  type: z.literal("repeat"),
  count: z.number().int().min(2).max(50),
  steps: z.array(runningAtomic).min(1).max(12),
  label: z.string().max(80).optional(),
}).strict();

const runningWorkout = z.object({
  schema_version: z.literal(1),
  sport: z.literal("running"),
  name: z.string().min(1).max(120),
  description: z.string().max(1000).optional(),
  category: z.enum([
    "recovery",
    "easy",
    "long_run",
    "tempo",
    "threshold",
    "intervals",
    "hills",
    "strides",
    "race",
    "custom",
  ]),
  steps: z.array(z.union([runningRepeat, runningAtomic])).min(1).max(100),
}).strict();

const strengthExercise = z.object({
  name: z.string().min(1).max(120),
  movement_pattern: z.enum([
    "squat",
    "hinge",
    "lunge",
    "push",
    "pull",
    "core",
    "plyo",
    "carry",
    "full_body",
    "mobility",
  ]).optional(),
  sets: z.number().int().min(1).max(20),
  reps: z.union([
    z.number().int().min(1).max(200),
    z.string().min(1).max(40),
  ]),
  target_rpe_or_rir: z.string().max(40).optional(),
  load_notes: z.string().max(120).optional(),
  rest_s: z.number().int().min(0).max(600).optional(),
  tempo: z.string().max(24).optional(),
  notes: z.string().max(240).optional(),
}).strict();

const strengthWorkout = z.object({
  schema_version: z.literal(1),
  sport: z.literal("strength"),
  name: z.string().min(1).max(120),
  description: z.string().max(1000).optional(),
  category: z.enum([
    "full_body",
    "lower_body",
    "upper_body",
    "core_stability",
    "power_plyo",
    "mobility_prehab",
    "custom",
  ]),
  estimated_duration_min: z.number().int().min(10).max(180).optional(),
  blocks: z.array(z.object({
    label: z.string().min(1).max(80),
    block_type: z.enum([
      "warmup",
      "main",
      "superset",
      "circuit",
      "accessory",
      "mobility",
    ]).optional(),
    exercises: z.array(strengthExercise).min(1).max(20),
  }).strict()).min(1).max(12),
}).strict();

export const workoutSpecSchema = z.union([
  cyclingWorkout,
  runningWorkout,
  strengthWorkout,
]);

export const constraintsSchema = z.object({
  mon: z.enum(["rest", "train"]).optional(),
  tue: z.enum(["rest", "train"]).optional(),
  wed: z.enum(["rest", "train"]).optional(),
  thu: z.enum(["rest", "train"]).optional(),
  fri: z.enum(["rest", "train"]).optional(),
  sat: z.enum(["rest", "train"]).optional(),
  sun: z.enum(["rest", "train"]).optional(),
  mon_max_min: z.number().int().min(0).max(1440).optional(),
  tue_max_min: z.number().int().min(0).max(1440).optional(),
  wed_max_min: z.number().int().min(0).max(1440).optional(),
  thu_max_min: z.number().int().min(0).max(1440).optional(),
  fri_max_min: z.number().int().min(0).max(1440).optional(),
  sat_max_min: z.number().int().min(0).max(1440).optional(),
  sun_max_min: z.number().int().min(0).max(1440).optional(),
}).strict();
