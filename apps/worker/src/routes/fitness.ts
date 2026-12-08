import type { Hono } from "hono";

import { verifyMutationCsrf } from "../lib/csrf";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  isRecord,
  isValidDay,
  jsonResponse,
  readNumber,
  readString,
  requireUiUserId,
  todayIsoUtc,
} from "../services/errors";
import {
  getBiometricsHistory,
  getFitnessOverview,
} from "../services/pmc";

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

export function registerFitnessRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.get("/api/fitness/overview", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const url = new URL(context.req.url);
    const parsed = Number.parseInt(url.searchParams.get("days") ?? "42", 10);
    const days = Number.isFinite(parsed) ? parsed : 42;
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const overview = await getFitnessOverview(stub, days);
    return jsonResponse(200, overview);
  });

  app.get("/api/fitness/biometrics", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const url = new URL(context.req.url);
    const parsed = Number.parseInt(url.searchParams.get("days") ?? "30", 10);
    const days = Number.isFinite(parsed) ? parsed : 30;
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const history = await getBiometricsHistory(stub, days);
    return jsonResponse(200, history);
  });

  app.post("/api/fitness/biometrics/polar", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    const hrv = readNumber(body, ["hrv_rmssd_ms", "hrvRmssdMs"]);
    if (!Number.isFinite(hrv) || hrv < 10 || hrv > 300) {
      throw new AppError(400, "hrv_rmssd_ms must be finite and within 10..=300");
    }
    const duration = readNumber(body, ["duration_s", "durationS"]);
    const rrCount = readNumber(body, ["rr_count", "rrCount"]);
    if (duration < 60 || duration > 900 || rrCount < 120) {
      throw new AppError(
        400,
        "duration_s must be within 60..=900 and rr_count must be at least 120",
      );
    }
    const averageHr = typeof body.average_hr_bpm === "number"
      ? body.average_hr_bpm
      : null;
    if (averageHr !== null && (averageHr < 35 || averageHr > 110)) {
      throw new AppError(400, "average_hr_bpm must be within 35..=110");
    }
    const suppliedDay = typeof body.day === "string" ? body.day : todayIsoUtc();
    if (!isValidDay(suppliedDay)) throw new AppError(400, "day must use YYYY-MM-DD");

    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const existing = await stub.listDailyBiometrics(suppliedDay, suppliedDay);
    const existingSource = existing.length > 0
      ? readString(existing[0] ?? {}, ["source"], "")
      : "";
    if (existingSource === "polar_h10") {
      const existingRow = existing[0];
      if (existingRow) {
        const polarRaw = isRecord(existingRow.raw)
          ? existingRow.raw
          : isRecord(existingRow.raw_json)
            ? existingRow.raw_json
            : {};
        const raw = {
          ...polarRaw,
          sensor: "polar_h10",
          duration_s: Math.floor(duration),
          rr_count: Math.floor(rrCount),
          average_hr_bpm: averageHr,
        };
        await stub.upsertDailyBiometrics({
          day: suppliedDay,
          hrv_rmssd_ms: hrv,
          hrv_status: "polar_resting",
          resting_hr_bpm: averageHr,
          raw,
          source: "polar_h10",
        });
        return jsonResponse(200, { ok: true, upserted: 1 });
      }
    }

    await stub.upsertDailyBiometrics({
      day: suppliedDay,
      hrv_rmssd_ms: hrv,
      hrv_status: "polar_resting",
      resting_hr_bpm: averageHr,
      raw: {
        sensor: "polar_h10",
        duration_s: Math.floor(duration),
        rr_count: Math.floor(rrCount),
        average_hr_bpm: averageHr,
      },
      source: "polar_h10",
    });
    return jsonResponse(200, { ok: true, upserted: 1 });
  });
}
