import type { Hono } from "hono";

import { verifyMutationCsrf } from "../lib/csrf";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  isRecord,
  isValidDay,
  jsonResponse,
  readBoolean,
  readNumber,
  readString,
  requireImporterOrUiUserId,
  todayIsoUtc,
} from "../services/errors";
import { recomputePmcFromDay } from "../services/pmc";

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

function decodeBase64(value: string): ArrayBuffer {
  try {
    const binary = atob(value.trim());
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index += 1) {
      bytes[index] = binary.charCodeAt(index);
    }
    return bytes.buffer;
  } catch {
    throw new AppError(400, "fit_base64 is not valid base64");
  }
}

function validateSummary(summary: Record<string, unknown>, index: number): void {
  const rideUuid = readString(summary, ["ride_uuid", "rideUuid"]);
  if (!rideUuid) {
    throw new AppError(400, `activities[${index}]: ride_uuid is required`);
  }
  if (!isValidDay(readString(summary, ["ride_day", "rideDay"]))) {
    throw new AppError(400, `activities[${index}]: ride_day must be YYYY-MM-DD`);
  }
  const tss = readNumber(summary, ["tss"], 0);
  if (!Number.isFinite(tss) || tss < 0) {
    throw new AppError(400, `activities[${index}]: tss must be finite and non-negative`);
  }
  if (!Array.isArray(summary.intervals)
    || !Array.isArray(summary.peaks)
    || typeof summary.name !== "string") {
    throw new AppError(
      400,
      `activities[${index}]: name, intervals, and peaks are required`,
    );
  }
}

export function registerImportRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.post("/api/import/batch", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireImporterOrUiUserId(env, context.req.raw);
    const body = await readJsonBody(context.req.raw);
    const activities = Array.isArray(body.activities) ? body.activities : [];
    const biometrics = Array.isArray(body.biometrics) ? body.biometrics : [];
    if (activities.length > 50) {
      throw new AppError(400, "Maximum 50 activities per import batch");
    }
    if (biometrics.length > 120) {
      throw new AppError(400, "Maximum 120 biometric rows per import batch");
    }

    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    let imported = 0;
    let skipped = 0;
    let totalFitBytes = 0;
    const failed: Array<Record<string, unknown>> = [];

    for (let index = 0; index < activities.length; index += 1) {
      const activity = activities[index];
      if (!isRecord(activity)) {
        failed.push({ index, external_id: "", error: "Invalid activity" });
        continue;
      }
      const externalId = readString(activity, ["external_id", "externalId"]);
      if (!externalId) {
        failed.push({
          index,
          external_id: "",
          error: "external_id is required",
        });
        continue;
      }
      const summary = isRecord(activity.summary) ? activity.summary : null;
      if (!summary) {
        failed.push({
          index,
          external_id: externalId,
          error: "summary is required",
        });
        continue;
      }
      try {
        validateSummary(summary, index);
      } catch (error) {
        failed.push({
          index,
          external_id: externalId,
          error: error instanceof AppError ? error.publicMessage : "Invalid activity",
        });
        continue;
      }

      const rideUuid = readString(summary, ["ride_uuid", "rideUuid"]);
      const laps = Array.isArray(activity.laps) ? activity.laps : [];
      if (laps.length > 500) {
        failed.push({
          index,
          external_id: externalId,
          error: "laps exceeds maximum 500",
        });
        continue;
      }
      let fitBytes: ArrayBuffer | null = null;
      if (typeof activity.fit_base64 === "string" && activity.fit_base64.trim()) {
        fitBytes = decodeBase64(activity.fit_base64);
        totalFitBytes += fitBytes.byteLength;
        if (totalFitBytes > 24 * 1024 * 1024) {
          failed.push({
            index,
            external_id: externalId,
            error: "decoded FIT data exceeds 24MB per-batch limit",
          });
          continue;
        }
      }

      const existing = await stub.getRide(rideUuid);
      if (existing) {
        skipped += 1;
        continue;
      }

      const key = fitBytes
        ? `users/${userId}/fits/${rideUuid}.fit`
        : "";
      if (fitBytes) {
        const blob = new Blob([fitBytes], {
          type: "application/vnd.ant.fit",
        });
        await env.RIDES_BUCKET.put(key, blob.stream(), {
          httpMetadata: { contentType: "application/vnd.ant.fit" },
          customMetadata: { user_id: userId, ride_uuid: rideUuid },
        });
      }

      try {
        await stub.upsertRide({
          ...summary,
          ride_uuid: rideUuid,
          r2_fit_key: key,
          fit_bytes: fitBytes?.byteLength ?? 0,
          source: "external_sync",
          sport: readString(activity, ["sport"], "cycling"),
          sub_sport: readString(activity, ["sub_sport", "subSport"]) || null,
          external_provider: readString(
            activity,
            ["external_provider", "externalProvider"],
            "garmin_personal",
          ),
          external_id: externalId,
          distance_m: readNumber(activity, ["distance_m", "distanceM"], 0) || null,
          elevation_gain_m: readNumber(
            activity,
            ["elevation_gain_m", "elevationGainM"],
            0,
          ) || null,
          elevation_loss_m: readNumber(
            activity,
            ["elevation_loss_m", "elevationLossM"],
            0,
          ) || null,
        });
        if (Array.isArray(summary.intervals)) {
          await stub.upsertRideIntervals(rideUuid, summary.intervals);
        }
        if (Array.isArray(summary.peaks)) {
          await stub.upsertRidePeaks(rideUuid, summary.peaks);
        }
        if (laps.length > 0) {
          await stub.upsertActivityLaps(rideUuid, laps);
        }
        imported += 1;
      } catch (error) {
        await stub.deleteRide(rideUuid);
        if (key) await env.RIDES_BUCKET.delete(key);
        failed.push({
          index,
          external_id: externalId,
          error: error instanceof AppError ? error.publicMessage : "Failed to import activity",
        });
      }
    }

    let biometricsUpserted = 0;
    for (let index = 0; index < biometrics.length; index += 1) {
      const row = biometrics[index];
      if (!isRecord(row)) {
        failed.push({
          index: activities.length + index,
          external_id: "biometrics",
          error: "Invalid biometric row",
        });
        continue;
      }
      const day = readString(row, ["day"], todayIsoUtc());
      if (!isValidDay(day)) {
        failed.push({
          index: activities.length + index,
          external_id: "biometrics",
          error: "day must use YYYY-MM-DD",
        });
        continue;
      }
      await stub.upsertDailyBiometrics(row);
      biometricsUpserted += 1;
    }

    const earliest = await stub.listRides({})
      .then((rides) =>
        rides
          .map((ride) => readString(ride, ["ride_day", "rideDay"]))
          .filter(isValidDay)
          .sort()[0] ?? todayIsoUtc());
    await recomputePmcFromDay(stub, earliest);

    return jsonResponse(failed.length > 0 ? 207 : 200, {
      ok: failed.length === 0,
      imported,
      skipped,
      biometrics_upserted: biometricsUpserted,
      failed,
    });
  });

  app.post("/api/import/rebuild-pmc", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireImporterOrUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const rides = await stub.listRides({});
    const earliest = rides
      .map((ride) => readString(ride, ["ride_day", "rideDay"]))
      .filter(isValidDay)
      .sort()[0] ?? todayIsoUtc();
    const points = await recomputePmcFromDay(stub, earliest);
    return jsonResponse(200, {
      ok: true,
      days_computed: points.length,
      earliest_day: earliest,
    });
  });
}
