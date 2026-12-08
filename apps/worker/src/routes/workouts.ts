import type { Hono } from "hono";
import type { AnyWorkoutSpec } from "@paincave/contracts";

import { verifyMutationCsrf } from "../lib/csrf";
import { withSecurityHeaders } from "../lib/security";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  isRecord,
  jsonResponse,
  readNumber,
  readString,
  requireUiUserId,
} from "../services/errors";

async function readJsonBody(request: Request): Promise<Record<string, unknown>> {
  let body: unknown;
  try {
    body = await request.json();
  } catch {
    throw new AppError(400, "Invalid JSON body");
  }
  if (!isRecord(body)) throw new AppError(400, "Invalid JSON body");
  return body;
}

function extractSpec(body: Record<string, unknown>): Record<string, unknown> {
  const nested = body.spec;
  return isRecord(nested) ? nested : body;
}

function cyclingDurationAndLoad(spec: Record<string, unknown>, ftp: number): {
  duration_s: number;
  avg_watts: number;
  predicted_tss: number;
  predicted_np: number;
  predicted_if: number;
} {
  let duration = 0;
  let wattSeconds = 0;
  const steps = Array.isArray(spec.steps) ? spec.steps : [];

  const visit = (step: unknown): void => {
    if (!isRecord(step)) return;
    if (step.type === "repeat") {
      const count = typeof step.count === "number"
        ? Math.max(1, Math.floor(step.count))
        : 1;
      const nested = Array.isArray(step.steps) ? step.steps : [];
      for (let repeat = 0; repeat < count; repeat += 1) {
        nested.forEach(visit);
      }
      return;
    }
    const seconds = typeof step.duration_s === "number"
      ? Math.max(0, step.duration_s)
      : 0;
    duration += seconds;
    let watts = 0;
    if (typeof step.target_watts === "number") {
      watts = step.target_watts;
    } else if (typeof step.target_ftp === "number") {
      watts = step.target_ftp * ftp;
    } else if (typeof step.start_watts === "number"
      && typeof step.end_watts === "number") {
      watts = (step.start_watts + step.end_watts) / 2;
    } else if (typeof step.start_ftp === "number"
      && typeof step.end_ftp === "number") {
      watts = ((step.start_ftp + step.end_ftp) / 2) * ftp;
    }
    wattSeconds += watts * seconds;
  };
  steps.forEach(visit);
  const avgWatts = duration > 0 ? wattSeconds / duration : 0;
  const intensity = ftp > 0 ? avgWatts / ftp : 0;
  const tss = duration > 0
    ? (duration / 3600) * intensity * intensity * 100
    : 0;
  return {
    duration_s: duration,
    avg_watts: avgWatts,
    predicted_tss: Math.round((tss + Number.EPSILON) * 10) / 10,
    predicted_np: Math.round(avgWatts),
    predicted_if: Math.round((intensity + Number.EPSILON) * 100) / 100,
  };
}

function runningDuration(spec: Record<string, unknown>): number {
  let duration = 0;
  const visit = (step: unknown): void => {
    if (!isRecord(step)) return;
    if (step.type === "repeat") {
      const count = typeof step.count === "number"
        ? Math.max(1, Math.floor(step.count))
        : 1;
      const nested = Array.isArray(step.steps) ? step.steps : [];
      for (let repeat = 0; repeat < count; repeat += 1) nested.forEach(visit);
      return;
    }
    if (typeof step.duration_s === "number") {
      duration += step.duration_s;
      return;
    }
    if (typeof step.distance_m === "number") {
      let pace = 300;
      if (Array.isArray(step.pace_range_s_per_km)
        && step.pace_range_s_per_km.length === 2
        && typeof step.pace_range_s_per_km[0] === "number"
        && typeof step.pace_range_s_per_km[1] === "number") {
        pace = (step.pace_range_s_per_km[0] + step.pace_range_s_per_km[1]) / 2;
      }
      duration += (step.distance_m / 1000) * pace;
    }
  };
  if (Array.isArray(spec.steps)) spec.steps.forEach(visit);
  return duration;
}

function strengthDuration(spec: Record<string, unknown>): number {
  if (typeof spec.estimated_duration_min === "number") {
    return spec.estimated_duration_min * 60;
  }
  let duration = 0;
  if (Array.isArray(spec.blocks)) {
    for (const block of spec.blocks) {
      if (!isRecord(block) || !Array.isArray(block.exercises)) continue;
      for (const exercise of block.exercises) {
        if (!isRecord(exercise)) continue;
        const sets = typeof exercise.sets === "number"
          ? Math.max(1, Math.floor(exercise.sets))
          : 1;
        duration += sets * 60;
        if (typeof exercise.rest_s === "number") {
          duration += Math.max(0, exercise.rest_s) * (sets - 1);
        }
      }
    }
  }
  return duration;
}

function validateWorkoutSpec(spec: Record<string, unknown>): {
  duration_s: number;
  sport: string;
  category: string;
  predicted_np: number;
  predicted_if: number;
  predicted_tss: number;
  ftp: number;
} {
  if (spec.schema_version !== 1) {
    throw new AppError(400, "schema_version must be 1");
  }
  const name = readString(spec, ["name"]).trim();
  if (name.length === 0 || name.length > 120) {
    throw new AppError(400, "Workout name must be 1..=120 characters");
  }
  const sport = readString(spec, ["sport"], "cycling");
  const category = readString(spec, ["category"], "custom");
  let duration = 0;
  let predictedTss = 0;
  let predictedNp = 0;
  let predictedIf = 0;

  if (sport === "cycling") {
    const ftp = 200;
    const result = cyclingDurationAndLoad(spec, ftp);
    duration = result.duration_s;
    predictedTss = result.predicted_tss;
    predictedNp = result.predicted_np;
    predictedIf = result.predicted_if;
    if (!Array.isArray(spec.steps)) {
      throw new AppError(400, "Cycling workout steps are required");
    }
  } else if (sport === "running") {
    duration = runningDuration(spec);
    if (!Array.isArray(spec.steps)) {
      throw new AppError(400, "Running workout steps are required");
    }
  } else if (sport === "strength") {
    duration = strengthDuration(spec);
    if (!Array.isArray(spec.blocks)) {
      throw new AppError(400, "Strength workout blocks are required");
    }
  } else {
    throw new AppError(400, "Invalid workout sport");
  }

  if (duration < 300 || duration > 21600) {
    throw new AppError(400, "Workout duration must be between 300s and 21600s");
  }
  return {
    duration_s: duration,
    sport,
    category,
    predicted_np: predictedNp,
    predicted_if: predictedIf,
    predicted_tss: predictedTss,
    ftp: 200,
  };
}

function sanitizeFilename(name: string): string {
  const cleaned = name.replace(/[^A-Za-z0-9_-]+/g, "_").replace(/^_+|_+$/g, "");
  return cleaned || "workout";
}

function toZwo(spec: Record<string, unknown>, ftp: number): string {
  const name = readString(spec, ["name"], "Workout");
  const lines = [
    "<workout_file>",
    `<name>${name.replace(/[<>&]/g, "_")}</name>`,
    "<workout>",
  ];
  const steps = Array.isArray(spec.steps) ? spec.steps : [];
  for (const step of steps) {
    if (!isRecord(step)) continue;
    if (step.type === "repeat") {
      const count = typeof step.count === "number" ? step.count : 1;
      const nested = Array.isArray(step.steps) ? step.steps : [];
      for (let repeat = 0; repeat < count; repeat += 1) {
        nested.forEach((nestedStep) => lines.push(...zwoStep(nestedStep, ftp)));
      }
    } else {
      lines.push(...zwoStep(step, ftp));
    }
  }
  lines.push("</workout>", "</workout_file>");
  return lines.join("\n");
}

function zwoStep(step: unknown, ftp: number): string[] {
  if (!isRecord(step)) return [];
  const duration = typeof step.duration_s === "number" ? step.duration_s : 300;
  let watts = typeof step.target_watts === "number"
    ? step.target_watts
    : typeof step.target_ftp === "number"
      ? step.target_ftp * ftp
      : ftp;
  watts = Math.max(1, watts);
  return [
    `<SteadyState Duration="${duration}" Power="${Math.max(0, watts / ftp)}"/>`,
  ];
}

function toErg(spec: Record<string, unknown>, ftp: number): string {
  const lines = ["[COURSE_HEADER]", "VERSION = 2", "UNITS = WATTS", "[COURSE_DATA]"];
  const steps = Array.isArray(spec.steps) ? spec.steps : [];
  let elapsed = 0;
  const add = (step: unknown): void => {
    if (!isRecord(step)) return;
    if (step.type === "repeat") {
      const count = typeof step.count === "number" ? step.count : 1;
      const nested = Array.isArray(step.steps) ? step.steps : [];
      for (let repeat = 0; repeat < count; repeat += 1) nested.forEach(add);
      return;
    }
    const duration = typeof step.duration_s === "number" ? step.duration_s : 300;
    const watts = typeof step.target_watts === "number"
      ? step.target_watts
      : typeof step.target_ftp === "number"
        ? step.target_ftp * ftp
        : ftp;
    lines.push(`${elapsed} ${Math.max(1, watts)}`);
    elapsed += duration;
    lines.push(`${elapsed} ${Math.max(1, watts)}`);
  };
  steps.forEach(add);
  return lines.join("\n");
}

function toMrc(spec: Record<string, unknown>, ftp: number): string {
  const lines = ["[COURSE HEADER]", "VERSION=2", "UNITS=POWER", "[COURSE DATA]"];
  const steps = Array.isArray(spec.steps) ? spec.steps : [];
  let elapsedMinutes = 0;
  const add = (step: unknown): void => {
    if (!isRecord(step)) return;
    if (step.type === "repeat") {
      const count = typeof step.count === "number" ? step.count : 1;
      const nested = Array.isArray(step.steps) ? step.steps : [];
      for (let repeat = 0; repeat < count; repeat += 1) nested.forEach(add);
      return;
    }
    const duration = typeof step.duration_s === "number" ? step.duration_s : 300;
    const watts = typeof step.target_watts === "number"
      ? step.target_watts
      : typeof step.target_ftp === "number"
        ? step.target_ftp * ftp
        : ftp;
    lines.push(`${elapsedMinutes.toFixed(2)} ${(watts / ftp).toFixed(3)} 100`);
    elapsedMinutes += duration / 60;
  };
  steps.forEach(add);
  return lines.join("\n");
}

export function registerWorkoutRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.get("/api/workouts", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const url = new URL(context.req.url);
    const sport = url.searchParams.get("sport")?.trim();
    const category = url.searchParams.get("category")?.trim();
    const query = url.searchParams.get("q")?.trim().toLowerCase() ?? "";
    const limit = Math.min(200, Math.max(1,
      Number.parseInt(url.searchParams.get("limit") ?? "200", 10) || 200));
    const offset = Math.max(0,
      Number.parseInt(url.searchParams.get("offset") ?? "0", 10) || 0);
    const workouts = await stub.listWorkouts({
      sport: sport && sport !== "all" ? sport : undefined,
      category: category || undefined,
    });
    const filteredWorkouts = query
      ? workouts.filter((workout) => {
        const name = readString(workout, ["name"]).toLowerCase();
        const description = readString(workout, ["description"]).toLowerCase();
        return name.includes(query) || description.includes(query);
        })
      : workouts;
    return jsonResponse(200, {
      workouts: filteredWorkouts.slice(offset, offset + limit),
      total: filteredWorkouts.length,
    });
  });

  app.post("/api/workouts", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    const spec = extractSpec(body);
    const validated = validateWorkoutSpec(spec);
    const thresholdList = await env.USER_VAULT
      .get(env.USER_VAULT.idFromName(userId))
      .listThresholds();
    const ftp = typeof thresholdList[0]?.ftp_watts === "number"
      ? thresholdList[0].ftp_watts
      : 200;
    const load = validated.sport === "cycling"
      ? cyclingDurationAndLoad(spec, ftp)
      : null;
    const name = readString(spec, ["name"]).trim();
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const workout = await stub.upsertWorkout({
      name,
      description: readString(spec, ["description"]),
      category: validated.category,
      sport: validated.sport,
      spec,
      duration_s: load?.duration_s ?? validated.duration_s,
      predicted_np: load?.predicted_np ?? null,
      predicted_if: load?.predicted_if ?? null,
      predicted_tss: load?.predicted_tss ?? 0,
      zone_distribution: {},
      version: 1,
      created_by: "user",
    });
    return jsonResponse(201, {
      workout,
      predicted: {
        duration_s: load?.duration_s ?? validated.duration_s,
        np_watts: load?.predicted_np ?? null,
        intensity_factor: load?.predicted_if ?? null,
        tss: load?.predicted_tss ?? 0,
        zone_distribution: {},
      },
      warnings: [],
    });
  });

  app.get("/api/workouts/:id/flattened", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const workout = await stub.getWorkout(id);
    if (!workout) throw new AppError(404, "Workout not found");
    const specValue = workout.spec;
    if (!isRecord(specValue)) throw new AppError(500, "Corrupt workout spec");
    const thresholds = await stub.listThresholds();
    const ftp = typeof thresholds[0]?.ftp_watts === "number"
      ? thresholds[0].ftp_watts
      : 250;
    const steps: Array<{
      step_index: number;
      label: string;
      start_offset_s: number;
      duration_s: number;
      mode: "erg" | "slope" | "resistance";
      watts_start: number | null;
      watts_end: number | null;
      grade_pct: number | null;
      resistance_pct: number | null;
      cadence_rpm: number | null;
      text_cue: string | null;
      is_work_interval: boolean;
    }> = [];
    let offset = 0;
    const flat = (step: unknown): void => {
      if (!isRecord(step)) return;
      if (step.type === "repeat") {
        const count = typeof step.count === "number" ? Math.max(1, Math.floor(step.count)) : 1;
        const nested = Array.isArray(step.steps) ? step.steps : [];
        for (let repeat = 0; repeat < count; repeat += 1) nested.forEach(flat);
        return;
      }
      const duration = typeof step.duration_s === "number" && step.duration_s > 0
        ? Math.round(step.duration_s)
        : 0;
      if (duration <= 0) return;
      const stepIndex = steps.length;
      const label = typeof step.label === "string" && step.label.trim().length > 0
        ? step.label.trim()
        : `Step ${stepIndex + 1}`;
      const cadenceRpm = typeof step.cadence_rpm === "number"
        ? Math.round(step.cadence_rpm)
        : null;
      const textCue = typeof step.text_cue === "string" && step.text_cue.trim().length > 0
        ? step.text_cue.trim()
        : null;

      if (step.type === "ramp") {
        const startWatts = typeof step.start_watts === "number"
          ? Math.round(step.start_watts)
          : Math.round((typeof step.start_ftp === "number" ? step.start_ftp : 0.5) * ftp);
        const endWatts = typeof step.end_watts === "number"
          ? Math.round(step.end_watts)
          : Math.round((typeof step.end_ftp === "number" ? step.end_ftp : 0.75) * ftp);
        steps.push({
          step_index: stepIndex,
          label,
          start_offset_s: offset,
          duration_s: duration,
          mode: "erg",
          watts_start: startWatts,
          watts_end: endWatts,
          grade_pct: null,
          resistance_pct: null,
          cadence_rpm: cadenceRpm,
          text_cue: textCue,
          is_work_interval: Math.max(startWatts, endWatts) >= Math.round(0.8 * ftp),
        });
      } else if (step.type === "slope") {
        const gradePct = typeof step.grade_pct === "number" ? step.grade_pct : 0;
        steps.push({
          step_index: stepIndex,
          label,
          start_offset_s: offset,
          duration_s: duration,
          mode: "slope",
          watts_start: null,
          watts_end: null,
          grade_pct: gradePct,
          resistance_pct: null,
          cadence_rpm: cadenceRpm,
          text_cue: textCue,
          is_work_interval: gradePct >= 4,
        });
      } else if (step.type === "free_ride") {
        const resistancePct = typeof step.resistance_pct === "number"
          ? Math.round(step.resistance_pct)
          : 20;
        steps.push({
          step_index: stepIndex,
          label,
          start_offset_s: offset,
          duration_s: duration,
          mode: "resistance",
          watts_start: null,
          watts_end: null,
          grade_pct: null,
          resistance_pct: resistancePct,
          cadence_rpm: cadenceRpm,
          text_cue: textCue,
          is_work_interval: false,
        });
      } else {
        const targetWatts = typeof step.target_watts === "number"
          ? Math.round(step.target_watts)
          : Math.round((typeof step.target_ftp === "number" ? step.target_ftp : 0.65) * ftp);
        steps.push({
          step_index: stepIndex,
          label,
          start_offset_s: offset,
          duration_s: duration,
          mode: "erg",
          watts_start: targetWatts,
          watts_end: targetWatts,
          grade_pct: null,
          resistance_pct: null,
          cadence_rpm: cadenceRpm,
          text_cue: textCue,
          is_work_interval: targetWatts >= Math.round(0.8 * ftp),
        });
      }
      offset += duration;
    };
    if (Array.isArray(specValue.steps)) specValue.steps.forEach(flat);
    return jsonResponse(200, {
      workout_id: id,
      name: readString(specValue, ["name"]),
      sport: readString(specValue, ["sport"], "cycling"),
      ftp_watts: ftp,
      total_duration_s: offset,
      steps,
    });
  });

  app.get("/api/workouts/:id/export", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const format = new URL(context.req.url).searchParams.get("format") ?? "fit";
    return exportWorkout(context.req.raw, env, userId, id, format);
  });

  app.get("/api/workouts/:id/export.zwo", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    return exportWorkout(context.req.raw, env, userId, id, "zwo");
  });

  app.get("/api/workouts/:id/export.erg", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    return exportWorkout(context.req.raw, env, userId, id, "erg");
  });

  app.get("/api/workouts/:id/export.mrc", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    return exportWorkout(context.req.raw, env, userId, id, "mrc");
  });

  app.get("/api/workouts/:id/export.fit", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    return exportWorkout(context.req.raw, env, userId, id, "fit");
  });

  app.get("/api/workouts/:id/export.:format", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const format = context.req.param("format") ?? "fit";
    return exportWorkout(context.req.raw, env, userId, id, format);
  });

  app.get("/api/workouts/:id", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const workout = await stub.getWorkout(id);
    if (!workout) throw new AppError(404, "Workout not found");
    return jsonResponse(200, { workout });
  });

  app.put("/api/workouts/:id", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const body = await readJsonBody(context.req.raw);
    const spec = extractSpec(body);
    const validated = validateWorkoutSpec(spec);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const existing = await stub.getWorkout(id);
    if (!existing) throw new AppError(404, "Workout not found");
    const thresholds = await stub.listThresholds();
    const ftp = typeof thresholds[0]?.ftp_watts === "number"
      ? thresholds[0].ftp_watts
      : 200;
    const load = validated.sport === "cycling"
      ? cyclingDurationAndLoad(spec, ftp)
      : null;
    const version = readNumber(existing, ["version"], 1) + 1;
    const workout = await stub.upsertWorkout({
      id,
      name: readString(spec, ["name"]).trim(),
      description: readString(spec, ["description"]),
      category: validated.category,
      sport: validated.sport,
      spec,
      duration_s: load?.duration_s ?? validated.duration_s,
      predicted_np: load?.predicted_np ?? null,
      predicted_if: load?.predicted_if ?? null,
      predicted_tss: load?.predicted_tss ?? 0,
      zone_distribution: {},
      version,
      created_by: "user",
    });
    return jsonResponse(200, {
      workout,
      predicted: {
        duration_s: load?.duration_s ?? validated.duration_s,
        np_watts: load?.predicted_np ?? null,
        intensity_factor: load?.predicted_if ?? null,
        tss: load?.predicted_tss ?? 0,
        zone_distribution: {},
      },
      warnings: [],
    });
  });

  app.delete("/api/workouts/:id", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const existing = await stub.getWorkout(id);
    if (!existing) throw new AppError(404, "Workout not found");
    await stub.archiveWorkout(id);
    return jsonResponse(200, { ok: true });
  });
}

async function exportWorkout(
  request: Request,
  env: WorkerEnv,
  userId: string,
  id: string,
  format: string,
): Promise<Response> {
  const fmt = format.toLowerCase();
  if (!["fit", "zwo", "erg", "mrc"].includes(fmt)) {
    throw new AppError(400, "Export format must be fit, zwo, erg, or mrc");
  }
  const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
  const workout = await stub.getWorkout(id);
  if (!workout) throw new AppError(404, "Workout not found");
  if (fmt === "fit") {
    throw new AppError(501, "FIT workout export is not implemented in R2-03");
  }
  const specValue = workout.spec;
  if (!isRecord(specValue)) throw new AppError(500, "Corrupt workout spec");
  const thresholds = await stub.listThresholds();
  const ftp = typeof thresholds[0]?.ftp_watts === "number"
    ? thresholds[0].ftp_watts
    : 200;
  const name = sanitizeFilename(readString(specValue, ["name"], "workout"));
  let content = "";
  let contentType = "text/plain; charset=utf-8";
  let extension = fmt;
  if (fmt === "zwo") {
    content = toZwo(specValue, ftp);
    contentType = "application/xml; charset=utf-8";
  } else if (fmt === "erg") {
    content = toErg(specValue, ftp);
  } else {
    content = toMrc(specValue, ftp);
  }
  const headers = new Headers({
    "Content-Type": contentType,
    "Content-Disposition": `attachment; filename="${name}.${extension}"`,
  });
  return withSecurityHeaders(new Response(content, { status: 200, headers }));
}
