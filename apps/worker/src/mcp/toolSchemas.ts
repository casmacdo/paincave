import { z } from "zod/v3";

import {
  emptyObjectSchema,
  constraintsSchema,
  workoutSpecSchema,
} from "./schemas";

export const readToolSchemas = {
  get_health_and_training_brief: z.object({
    days: z.number().int().min(7).max(30).optional(),
  }).strict(),
  get_biometrics_history: z.object({
    days: z.number().int().min(7).max(180).optional(),
  }).strict(),
  get_athlete_context: emptyObjectSchema,
  get_fitness_overview: z.object({
    days: z.number().int().min(7).max(365).optional(),
  }).strict(),
  list_recent_rides: z.object({
    days: z.number().int().min(1).max(365).optional(),
    limit: z.number().int().min(1).max(100).optional(),
    source: z.string().optional(),
    sport: z.enum([
      "cycling",
      "running",
      "strength",
      "mobility",
      "cardio",
      "other",
    ]).optional(),
    include_details: z.boolean().optional(),
  }).strict(),
  list_activities: z.object({
    start_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u).optional(),
    end_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u).optional(),
    days: z.number().int().min(1).max(365).optional(),
    limit: z.number().int().min(1).max(100).optional(),
    sport: z.enum([
      "cycling",
      "running",
      "strength",
      "mobility",
      "cardio",
      "other",
    ]).optional(),
    source: z.string().optional(),
    include_details: z.boolean().optional(),
  }).strict(),
  get_ride_detail: z.object({
    ride_uuid: z.string().min(1),
  }).strict(),
  get_activity_detail: z.object({
    activity_uuid: z.string().min(1).optional(),
    ride_uuid: z.string().min(1).optional(),
  }).strict(),
  get_ride_timeseries: z.object({
    ride_uuid: z.string().min(1),
    bucket_seconds: z.number().int().min(5).max(300).optional(),
  }).strict(),
  get_calendar: z.object({
    start_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u),
    end_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u),
  }).strict(),
  list_workouts: z.object({
    sport: z.string().optional(),
    category: z.string().optional(),
    query: z.string().optional(),
    limit: z.number().int().min(1).max(100).optional(),
    include_spec: z.boolean().optional(),
  }).strict(),
  get_workout: z.object({
    workout_id: z.string().min(1),
  }).strict(),
  export_workout: z.object({
    workout_id: z.string().min(1),
    format: z.enum(["zwo", "erg", "mrc", "fit"]),
  }).strict(),
  compare_activities: z.object({
    activity_uuids: z.array(z.string().min(1)).min(2).max(20),
  }).strict(),
  get_aerobic_trends: z.object({
    sport: z.enum([
      "cycling",
      "running",
      "strength",
      "mobility",
      "cardio",
      "other",
    ]).optional(),
    days: z.number().int().min(7).max(365).optional(),
    workout_id: z.string().optional(),
  }).strict(),
  get_training_history_summary: z.object({
    years: z.number().int().min(1).max(15).optional(),
    sport: z.string().optional(),
  }).strict(),
} as const;

export const writeToolSchemas = {
  create_workout: z.object({
    spec: workoutSpecSchema,
    dry_run: z.boolean().optional(),
  }).strict(),
  update_workout: z.object({
    workout_id: z.string().min(1),
    spec: workoutSpecSchema,
    dry_run: z.boolean().optional(),
  }).strict(),
  schedule_workout: z.object({
    scheduled_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u),
    workout_id: z.string().min(1),
    coach_rationale: z.string().optional(),
    replace_existing: z.boolean().optional(),
    dry_run: z.boolean().optional(),
  }).strict(),
  schedule_batch: z.object({
    sessions: z.array(z.object({
      scheduled_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u),
      workout_id: z.string().min(1),
      coach_rationale: z.string().max(1000).optional(),
      replace_existing: z.boolean().optional(),
    }).strict()).min(1).max(50),
    dry_run: z.boolean().optional(),
  }).strict(),
  move_or_cancel_session: z.object({
    session_id: z.string().min(1),
    action: z.enum(["move", "skip", "delete"]),
    new_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u).optional(),
    reason: z.string().optional(),
  }).strict(),
  upsert_training_block: z.object({
    id: z.string().optional(),
    name: z.string().min(1),
    sport: z.string().optional(),
    goal_event: z.string().optional(),
    target_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u).optional(),
    phase: z.enum(["base", "build", "peak", "taper", "recovery"]),
    start_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u),
    end_date: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u).optional(),
    weekly_hours_target: z.number().min(0).max(35),
    constraints: constraintsSchema.optional(),
    active: z.boolean().optional(),
  }).strict(),
  save_memory_note: z.object({
    category: z.enum([
      "injury",
      "preference",
      "response",
      "equipment",
      "schedule",
      "health",
      "general",
    ]),
    sport: z.enum([
      "cycling",
      "running",
      "strength",
      "mobility",
      "other",
    ]).optional(),
    content: z.string().min(1).max(1000),
  }).strict(),
  update_memory_note: z.object({
    note_id: z.string().min(1),
    category: z.enum([
      "injury",
      "preference",
      "response",
      "equipment",
      "schedule",
      "health",
      "general",
    ]).optional(),
    sport: z.union([
      z.enum([
        "cycling",
        "running",
        "strength",
        "mobility",
        "other",
      ]),
      z.null(),
    ]).optional(),
    content: z.string().min(1).max(1000).optional(),
  }).strict(),
  archive_memory_note: z.object({
    note_id: z.string().min(1),
  }).strict(),
  update_activity_metadata: z.object({
    activity_uuid: z.string().min(1),
    name: z.string().max(200).optional(),
    notes: z.string().max(2000).optional(),
    rpe: z.union([
      z.number().int().min(1).max(10),
      z.null(),
    ]).optional(),
    feel: z.union([
      z.number().int().min(1).max(5),
      z.null(),
    ]).optional(),
    workout_id: z.union([z.string(), z.null()]).optional(),
    tss_override: z.union([
      z.number().min(0).max(1000),
      z.null(),
    ]).optional(),
  }).strict(),
  archive_workout: z.object({
    workout_id: z.string().min(1),
  }).strict(),
  save_coaching_note: z.object({
    category: z.enum([
      "injury",
      "preference",
      "response",
      "equipment",
      "schedule",
      "health",
      "general",
    ]),
    sport: z.enum([
      "cycling",
      "running",
      "strength",
      "mobility",
      "other",
    ]).optional(),
    content: z.string().min(1).max(1000),
  }).strict(),
  archive_coaching_note: z.object({
    note_id: z.string().min(1),
  }).strict(),
  log_threshold_update: z.object({
    effective_from: z.string().regex(/^\d{4}-\d{2}-\d{2}$/u),
    ftp_watts: z.number().int().min(50).max(600).optional(),
    threshold_pace_s_per_km: z.number().min(120).max(900).optional(),
    lthr_bpm: z.number().int().min(100).max(230).optional(),
    hrmax_bpm: z.number().int().min(120).max(240).optional(),
    hrrest_bpm: z.number().int().min(30).max(120).optional(),
    cp_watts: z.number().int().min(50).max(600).optional(),
    w_prime_j: z.number().int().min(2000).max(60000).optional(),
    weight_kg: z.number().min(35).max(200).optional(),
    notes: z.string().max(500).optional(),
  }).strict(),
} as const;
