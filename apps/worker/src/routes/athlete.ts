import type { Hono } from "hono";

import { verifyMutationCsrf } from "../lib/csrf";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  isRecord,
  isValidDay,
  jsonResponse,
  readBoolean,
  readNullableNumber,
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

function validateThreshold(body: Record<string, unknown>): void {
  if (!isValidDay(readString(body, ["effective_from", "effectiveFrom"]))) {
    throw new AppError(400, "effective_from must be YYYY-MM-DD");
  }
  const metrics = [
    "ftp_watts",
    "threshold_pace_s_per_km",
    "lthr_bpm",
    "hrmax_bpm",
    "hrrest_bpm",
    "cp_watts",
    "w_prime_j",
    "weight_kg",
  ];
  if (!metrics.some((key) =>
    Object.prototype.hasOwnProperty.call(body, key)
    && readNullableNumber(body, [key]) !== null
  )) {
    throw new AppError(400, "At least one threshold metric is required");
  }
  const ftp = readNullableNumber(body, ["ftp_watts", "ftpWatts"]);
  if (ftp !== null && (ftp < 50 || ftp > 600)) {
    throw new AppError(400, "ftp_watts must be between 50 and 600");
  }
  const pace = readNullableNumber(
    body,
    ["threshold_pace_s_per_km", "thresholdPaceSPerKm"],
  );
  if (pace !== null && (pace < 120 || pace > 900)) {
    throw new AppError(400, "threshold_pace_s_per_km must be between 120 and 900");
  }
  const lthr = readNullableNumber(body, ["lthr_bpm", "lthrBpm"]);
  if (lthr !== null && (lthr < 100 || lthr > 230)) {
    throw new AppError(400, "lthr_bpm must be between 100 and 230");
  }
  const hrmax = readNullableNumber(body, ["hrmax_bpm", "hrmaxBpm"]);
  if (hrmax !== null && (hrmax < 120 || hrmax > 240)) {
    throw new AppError(400, "hrmax_bpm must be between 120 and 240");
  }
  const hrrest = readNullableNumber(body, ["hrrest_bpm", "hrrestBpm"]);
  if (hrrest !== null && (hrrest < 30 || hrrest > 120)) {
    throw new AppError(400, "hrrest_bpm must be between 30 and 120");
  }
  const cp = readNullableNumber(body, ["cp_watts", "cpWatts"]);
  if (cp !== null && (cp < 50 || cp > 600)) {
    throw new AppError(400, "cp_watts must be between 50 and 600");
  }
  const wPrime = readNullableNumber(body, ["w_prime_j", "wPrimeJ"]);
  if (wPrime !== null && (wPrime < 2000 || wPrime > 60000)) {
    throw new AppError(400, "w_prime_j must be between 2000 and 60000");
  }
  const weight = readNullableNumber(body, ["weight_kg", "weightKg"]);
  if (weight !== null && (weight < 35 || weight > 200)) {
    throw new AppError(400, "weight_kg must be between 35 and 200");
  }
  const notes = readString(body, ["notes"]);
  if (notes.length > 500) throw new AppError(400, "notes must be at most 500 characters");
}

function validateTrainingBlock(body: Record<string, unknown>): void {
  if (readString(body, ["name"]).trim().length === 0) {
    throw new AppError(400, "Training block name is required");
  }
  if (!["base", "build", "peak", "taper", "recovery"].includes(
    readString(body, ["phase"]),
  )) {
    throw new AppError(400, "Invalid training block phase");
  }
  if (!isValidDay(readString(body, ["start_date", "startDate"]))) {
    throw new AppError(400, "start_date must be YYYY-MM-DD");
  }
  const weekly = readNumber(body, ["weekly_hours_target", "weeklyHoursTarget"]);
  if (weekly <= 0 || weekly > 35) {
    throw new AppError(
      400,
      "weekly_hours_target must be greater than 0 and at most 35",
    );
  }
  if (body.end_date !== undefined
    && body.end_date !== null
    && typeof body.end_date === "string"
    && !isValidDay(body.end_date)) {
    throw new AppError(400, "end_date must be YYYY-MM-DD");
  }
  if (body.constraints !== undefined && body.constraints !== null) {
    if (!isRecord(body.constraints)) {
      throw new AppError(400, "constraints must be an object");
    }
    const allowed = new Set([
      "mon", "tue", "wed", "thu", "fri", "sat", "sun",
      "mon_max_min", "tue_max_min", "wed_max_min",
      "thu_max_min", "fri_max_min", "sat_max_min", "sun_max_min",
    ]);
    for (const [key, value] of Object.entries(body.constraints)) {
      if (!allowed.has(key)) {
        throw new AppError(400, `unknown training block constraint field '${key}'`);
      }
      if (key.endsWith("_max_min")) {
        if (typeof value !== "number" || !Number.isInteger(value)
          || value < 0 || value > 1440) {
          throw new AppError(400, `constraint '${key}' must be within 0..=1440`);
        }
      } else if (value !== "rest" && value !== "train") {
        throw new AppError(400, `constraint '${key}' must be 'rest' or 'train'`);
      }
    }
  }
}

export function registerAthleteRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.get("/api/athlete/profile", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const profile = await stub.getProfile();
    const thresholds = await stub.listThresholds();
    return jsonResponse(200, {
      profile,
      latest_thresholds: thresholds[0] ?? null,
    });
  });

  app.put("/api/athlete/profile", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    if (body.display_name !== undefined
      && (typeof body.display_name !== "string"
        || body.display_name.trim().length === 0
        || body.display_name.trim().length > 120)) {
      throw new AppError(400, "display_name must be 1..=120 characters");
    }
    if (body.timezone !== undefined
      && (typeof body.timezone !== "string"
        || body.timezone.trim().length === 0)) {
      throw new AppError(400, "timezone is required");
    }
    if (body.units !== undefined
      && body.units !== "metric"
      && body.units !== "imperial") {
      throw new AppError(400, "units must be metric or imperial");
    }
    if (body.primary_sports !== undefined
      && (!Array.isArray(body.primary_sports)
        || body.primary_sports.some((sport) => typeof sport !== "string"))) {
      throw new AppError(400, "primary_sports must be an array of strings");
    }
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const profile = await stub.putProfile(body);
    return jsonResponse(200, { profile });
  });

  app.get("/api/athlete/thresholds", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    return jsonResponse(200, { thresholds: await stub.listThresholds() });
  });

  app.post("/api/athlete/thresholds", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    validateThreshold(body);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const threshold = await stub.upsertThreshold(body);
    return jsonResponse(201, { threshold });
  });

  app.delete("/api/athlete/thresholds/:id", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const thresholds = await stub.listThresholds();
    const exists = thresholds.some((threshold) =>
      readString(threshold, ["id"]) === id);
    if (!exists) throw new AppError(404, "Threshold not found");
    await stub.deleteThreshold(id);
    return jsonResponse(200, { ok: true });
  });

  app.get("/api/athlete/blocks", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    return jsonResponse(200, { blocks: await stub.listTrainingBlocks() });
  });

  app.post("/api/athlete/blocks", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    validateTrainingBlock(body);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const block = await stub.upsertTrainingBlock(body);
    return jsonResponse(201, { block, warnings: [] });
  });

  app.put("/api/athlete/blocks/:id", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    validateTrainingBlock(body);
    body.id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const block = await stub.upsertTrainingBlock(body);
    return jsonResponse(200, { block, warnings: [] });
  });

  app.get("/api/athlete/notes", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    return jsonResponse(200, {
      notes: await stub.listCoachingNotes(true),
    });
  });

  app.post("/api/athlete/notes", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    const category = readString(body, ["category"]);
    if (!["injury", "preference", "response", "equipment", "schedule", "health", "general"]
      .includes(category)) {
      throw new AppError(400, "Invalid coaching note category");
    }
    const content = readString(body, ["content"]).trim();
    if (content.length === 0 || content.length > 1000) {
      throw new AppError(400, "content must be between 1 and 1000 characters");
    }
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const note = await stub.upsertCoachingNote(body);
    return jsonResponse(201, { note });
  });

  app.delete("/api/athlete/notes/:id", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    await stub.archiveCoachingNote(id);
    return jsonResponse(200, { ok: true });
  });
}
