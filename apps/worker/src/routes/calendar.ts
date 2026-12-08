import type { Hono } from "hono";

import { verifyMutationCsrf } from "../lib/csrf";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  isRecord,
  isValidDay,
  jsonResponse,
  readBoolean,
  readString,
  requireUiUserId,
  shiftIsoDay,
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

function formatSession(
  session: Record<string, unknown>,
  workout: Record<string, unknown> | null,
): Record<string, unknown> {
  return {
    ...session,
    workout_name: workout ? readString(workout, ["name"]) : null,
    workout_sport: workout ? readString(workout, ["sport"], "cycling") : null,
    workout_category: workout ? readString(workout, ["category"], "custom") : null,
    workout_duration_s: workout
      ? (typeof workout.duration_s === "number" ? workout.duration_s : null)
      : null,
    workout_predicted_tss: workout
      ? (typeof workout.predicted_tss === "number" ? workout.predicted_tss : null)
      : null,
  };
}

export function registerCalendarRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.get("/api/calendar", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const url = new URL(context.req.url);
    const start = url.searchParams.get("start") ?? "";
    const end = url.searchParams.get("end") ?? "";
    if (!isValidDay(start) || !isValidDay(end)) {
      throw new AppError(
        400,
        "start and end query parameters must be valid YYYY-MM-DD",
      );
    }
    if (start > end) throw new AppError(400, "start_date must be on or before end_date");
    const lastAllowed = shiftIsoDay(start, 365);
    if (!lastAllowed || end > lastAllowed) {
      throw new AppError(400, "Date range too large: calendar spans at most 366 days");
    }

    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const planned = await stub.listPlannedSessions(start, end);
    const rides = (await stub.listRides({}))
      .filter((ride) => {
        const day = readString(ride, ["ride_day", "rideDay"]);
        return day >= start && day <= end;
      });

    const plannedFormatted: Record<string, unknown>[] = [];
    for (const session of planned) {
      const workoutId = readString(session, ["workout_id", "workoutId"]);
      const workout = workoutId ? await stub.getWorkout(workoutId) : null;
      plannedFormatted.push(formatSession(session, workout));
    }

    return jsonResponse(200, {
      planned_sessions: plannedFormatted,
      completed_rides: rides,
    });
  });

  app.post("/api/calendar/sessions", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    const scheduledDate = readString(body, ["scheduled_date", "scheduledDate"]);
    if (!isValidDay(scheduledDate)) {
      throw new AppError(400, "scheduled_date must be YYYY-MM-DD");
    }
    const workoutId = readString(body, ["workout_id", "workoutId"]);
    if (!workoutId) throw new AppError(400, "workout_id is required");
    const rationale = readString(body, ["coach_rationale", "coachRationale"]);
    if (rationale.length > 1000) {
      throw new AppError(400, "coach_rationale must be at most 1000 characters");
    }
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const workout = await stub.getWorkout(workoutId);
    if (!workout) throw new AppError(404, "Workout not found");

    const replace = readBoolean(body, ["replace_existing", "replaceExisting"], false);
    if (!replace) {
      const existing = await stub.listPlannedSessions(scheduledDate, scheduledDate);
      const conflict = existing.some((session) =>
        readString(session, ["status"], "planned") === "planned");
      if (conflict) {
        throw new AppError(
          409,
          "A planned session already exists on this date; pass replace_existing=true to overwrite",
        );
      }
    } else {
      const existing = await stub.listPlannedSessions(scheduledDate, scheduledDate);
      for (const session of existing) {
        if (readString(session, ["status"], "planned") === "planned") {
          const id = readString(session, ["id"]);
          if (id) await stub.deleteSession(id);
        }
      }
    }

    const session = await stub.scheduleSession({
      id: crypto.randomUUID(),
      scheduled_date: scheduledDate,
      workout_id: workoutId,
      status: "planned",
      coach_rationale: rationale,
      completed_ride_uuid: null,
    });
    return jsonResponse(201, {
      session: formatSession(session, workout),
      warnings: [],
    });
  });

  app.patch("/api/calendar/sessions/:id", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const body = await readJsonBody(context.req.raw);
    if (body.scheduled_date !== undefined) {
      if (typeof body.scheduled_date !== "string"
        || !isValidDay(body.scheduled_date)) {
        throw new AppError(400, "scheduled_date must be YYYY-MM-DD");
      }
    }
    if (body.status !== undefined
      && body.status !== "planned"
      && body.status !== "completed"
      && body.status !== "skipped") {
      throw new AppError(400, "status must be planned, completed, or skipped");
    }
    if (body.coach_rationale !== undefined) {
      if (typeof body.coach_rationale !== "string"
        || body.coach_rationale.length > 1000) {
        throw new AppError(400, "coach_rationale must be at most 1000 characters");
      }
    }
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const sessions = await stub.listPlannedSessions();
    const exists = sessions.some((session) => readString(session, ["id"]) === id);
    if (!exists) throw new AppError(404, "Planned session not found");
    const session = await stub.patchSession(id, body);
    const workoutId = readString(session, ["workout_id", "workoutId"]);
    const workout = workoutId ? await stub.getWorkout(workoutId) : null;
    return jsonResponse(200, {
      session: formatSession(session, workout),
      warnings: [],
    });
  });

  app.delete("/api/calendar/sessions/:id", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const sessions = await stub.listPlannedSessions();
    const existing = sessions.some((session) => readString(session, ["id"]) === id);
    if (!existing) throw new AppError(404, "Planned session not found");
    await stub.deleteSession(id);
    return jsonResponse(200, { ok: true });
  });
}
