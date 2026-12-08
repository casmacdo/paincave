import type { Hono } from "hono";
import type { RideUploadSummary } from "@paincave/contracts";

import { verifyMutationCsrf } from "../lib/csrf";
import { withSecurityHeaders } from "../lib/security";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  isRecord,
  isValidDay,
  jsonResponse,
  readNumber,
  readString,
  requireBridgeOrUiUserId,
  requireUiUserId,
} from "../services/errors";
import { recomputePmcFromDay } from "../services/pmc";

interface UploadInput {
  summary: Record<string, unknown>;
  fitBlob: Blob | null;
}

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

function decodeBase64Fit(value: string): ArrayBuffer | null {
  const trimmed = value.trim();
  if (!trimmed) return null;
  try {
    const binary = atob(trimmed);
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index += 1) {
      bytes[index] = binary.charCodeAt(index);
    }
    return bytes.buffer;
  } catch {
    throw new AppError(400, "Invalid fit_base64");
  }
}

async function parseUpload(request: Request): Promise<UploadInput> {
  const contentType = request.headers.get("Content-Type")?.toLowerCase() ?? "";
  if (contentType.includes("multipart/form-data")) {
    let form: FormData;
    try {
      form = await request.formData();
    } catch {
      throw new AppError(400, "Invalid multipart ride upload");
    }
    const summaryEntry = form.get("summary");
    let summaryText = "";
    if (typeof summaryEntry === "string") {
      summaryText = summaryEntry;
    } else if (summaryEntry instanceof Blob) {
      summaryText = await summaryEntry.text();
    }
    if (!summaryText.trim()) {
      throw new AppError(400, "Missing multipart summary field");
    }
    let summary: unknown;
    try {
      summary = JSON.parse(summaryText);
    } catch {
      throw new AppError(400, "Invalid ride summary JSON");
    }
    if (!isRecord(summary)) throw new AppError(400, "Invalid ride summary JSON");

    const fitEntry = form.get("fit");
    const fitBlob = fitEntry instanceof Blob ? fitEntry : null;
    if (fitBlob && fitBlob.size > 24 * 1024 * 1024) {
      throw new AppError(413, "FIT file exceeds 24MB limit");
    }
    return { summary, fitBlob };
  }

  let body: unknown;
  try {
    body = await request.json();
  } catch {
    throw new AppError(400, "Invalid ride payload");
  }
  if (!isRecord(body)) throw new AppError(400, "Invalid ride payload");
  if (isRecord(body.summary)) {
    const fitBase64 = typeof body.fit_base64 === "string"
      ? body.fit_base64
      : null;
    const bytes = fitBase64 ? decodeBase64Fit(fitBase64) : null;
    if (bytes && bytes.byteLength > 24 * 1024 * 1024) {
      throw new AppError(413, "FIT data exceeds 24MB limit");
    }
    const fitBlob = bytes
      ? new Blob([bytes], { type: "application/vnd.ant.fit" })
      : null;
    return { summary: body.summary, fitBlob };
  }
  return { summary: body, fitBlob: null };
}

function validateRideSummary(summary: Record<string, unknown>): RideUploadSummary {
  const rideUuid = readString(summary, ["ride_uuid", "rideUuid"]).trim();
  if (!rideUuid) throw new AppError(400, "ride_uuid is required");
  const name = readString(summary, ["name"]).trim();
  if (!name || name.length > 200) {
    throw new AppError(400, "name must be 1..=200 characters");
  }
  const rideDay = readString(summary, ["ride_day", "rideDay"]);
  if (!isValidDay(rideDay)) {
    throw new AppError(400, "ride_day must be YYYY-MM-DD");
  }
  const source = readString(summary, ["source"], "indoor_bridge");
  if (!["indoor_bridge", "manual_fit", "external_sync"].includes(source)) {
    throw new AppError(400, "Invalid ride source");
  }
  const duration = readNumber(summary, ["duration_s", "durationS"]);
  if (!Number.isFinite(duration) || duration < 0) {
    throw new AppError(400, "duration_s must be a non-negative number");
  }
  const tss = readNumber(summary, ["tss"], 0);
  if (!Number.isFinite(tss) || tss < 0) {
    throw new AppError(400, "tss must be a finite non-negative number");
  }
  const rpe = typeof summary.rpe === "number" ? summary.rpe : null;
  if (rpe !== null && (rpe < 1 || rpe > 10)) {
    throw new AppError(400, "rpe must be between 1 and 10");
  }
  const feel = typeof summary.feel === "number" ? summary.feel : null;
  if (feel !== null && (feel < 1 || feel > 5)) {
    throw new AppError(400, "feel must be between 1 and 5");
  }
  const notes = readString(summary, ["notes"]);
  if (notes.length > 2000) {
    throw new AppError(400, "notes must be at most 2000 characters");
  }
  return summary as RideUploadSummary;
}

export function registerRideRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.post("/api/rides", async (context) => {
    const userId = await requireBridgeOrUiUserId(env, context.req.raw);
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const upload = await parseUpload(context.req.raw);
    const summary = validateRideSummary(upload.summary);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const existing = await stub.getRide(summary.ride_uuid);
    if (existing) {
      return jsonResponse(200, {
        ride_uuid: summary.ride_uuid,
        idempotent: true,
        r2_fit_key: readString(existing, ["r2_fit_key", "r2FitKey"]),
        fit_bytes: readNumber(existing, ["fit_bytes", "fitBytes"], 0),
        strava_upload_status: readString(
          existing,
          ["strava_upload_status", "stravaUploadStatus"],
          "not_connected",
        ),
      });
    }

    const r2Key = upload.fitBlob
      ? `users/${userId}/fits/${summary.ride_uuid}.fit`
      : "";
    if (upload.fitBlob) {
      await env.RIDES_BUCKET.put(r2Key, upload.fitBlob.stream(), {
        httpMetadata: { contentType: "application/vnd.ant.fit" },
        customMetadata: {
          user_id: userId,
          ride_uuid: summary.ride_uuid,
        },
      });
    }

    const thresholds = await stub.listThresholds();
    const effectiveThreshold = thresholds.find((threshold) =>
      readString(threshold, ["effective_from", "effectiveFrom"]) <= summary.ride_day
    );
    const ftpSnapshot = typeof summary.ftp_snapshot === "number"
      ? summary.ftp_snapshot
      : typeof effectiveThreshold?.ftp_watts === "number"
        ? effectiveThreshold.ftp_watts
        : 200;
    const lthrSnapshot = typeof summary.lthr_snapshot === "number"
      ? summary.lthr_snapshot
      : typeof effectiveThreshold?.lthr_bpm === "number"
        ? effectiveThreshold.lthr_bpm
        : null;
    const hrmaxSnapshot = typeof summary.hrmax_snapshot === "number"
      ? summary.hrmax_snapshot
      : typeof effectiveThreshold?.hrmax_bpm === "number"
        ? effectiveThreshold.hrmax_bpm
        : null;
    const weightSnapshot = typeof summary.weight_kg_snapshot === "number"
      ? summary.weight_kg_snapshot
      : typeof effectiveThreshold?.weight_kg === "number"
        ? effectiveThreshold.weight_kg
        : null;

    try {
      await stub.upsertRide({
        ride_uuid: summary.ride_uuid,
        name: summary.name,
        source: summary.source,
        workout_id: summary.workout_id,
        started_at: summary.started_at,
        ride_day: summary.ride_day,
        r2_fit_key: r2Key,
        fit_bytes: upload.fitBlob?.size ?? 0,
        duration_s: summary.duration_s,
        elapsed_s: summary.elapsed_s,
        work_kj: summary.work_kj,
        distance_m: summary.distance_m,
        elevation_gain_m: summary.elevation_gain_m,
        elevation_loss_m: summary.elevation_loss_m,
        avg_power: summary.avg_power,
        np_watts: summary.np_watts,
        intensity_factor: summary.intensity_factor,
        tss: summary.tss,
        avg_hr: summary.avg_hr,
        max_hr: summary.max_hr,
        avg_cadence: summary.avg_cadence,
        power_zones_json: summary.power_zones,
        hr_zones_json: summary.hr_zones,
        quality_flags_json: summary.quality_flags,
        ftp_snapshot: ftpSnapshot,
        lthr_snapshot: lthrSnapshot,
        hrmax_snapshot: hrmaxSnapshot,
        weight_kg_snapshot: weightSnapshot,
        rpe: summary.rpe,
        feel: summary.feel,
        notes: summary.notes,
        sport: "cycling",
        strava_upload_status: "not_connected",
      });
      if (Array.isArray(summary.intervals)) {
        await stub.upsertRideIntervals(summary.ride_uuid, summary.intervals);
      }
      if (Array.isArray(summary.peaks)) {
        await stub.upsertRidePeaks(summary.ride_uuid, summary.peaks);
      }
    } catch (error) {
      await stub.deleteRide(summary.ride_uuid);
      if (r2Key) await env.RIDES_BUCKET.delete(r2Key);
      throw error;
    }

    await recomputePmcFromDay(stub, summary.ride_day);
    return jsonResponse(201, {
      ride_uuid: summary.ride_uuid,
      idempotent: false,
      r2_fit_key: r2Key,
      fit_bytes: upload.fitBlob?.size ?? 0,
      strava_upload_status: "not_connected",
    });
  });

  app.get("/api/rides", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const url = new URL(context.req.url);
    const limit = Math.min(100, Math.max(1,
      Number.parseInt(url.searchParams.get("limit") ?? "25", 10) || 25));
    const offset = Math.min(100000, Math.max(0,
      Number.parseInt(url.searchParams.get("offset") ?? "0", 10) || 0));
    const source = url.searchParams.get("source")?.trim();
    const sport = url.searchParams.get("sport")?.trim();
    const query = url.searchParams.get("q")?.trim().toLowerCase() ?? "";
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const listedRides = await stub.listRides({
      sport: sport && sport !== "all" ? sport : undefined,
    });
    const sourceFiltered = source
      ? listedRides.filter(
          (ride) => readString(ride, ["source"]) === source,
        )
      : listedRides;
    const filteredRides = query
      ? sourceFiltered.filter((ride) => {
        const name = readString(ride, ["name"]).toLowerCase();
        const day = readString(ride, ["ride_day", "rideDay"]).toLowerCase();
        return name.includes(query) || day.includes(query);
        })
      : sourceFiltered;
    return jsonResponse(200, {
      rides: filteredRides.slice(offset, offset + limit),
      total: filteredRides.length,
      limit,
      offset,
    });
  });

  app.get("/api/rides/:uuid", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const uuid = decodeURIComponent(context.req.param("uuid"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const detail = await stub.getRideDetail(uuid);
    if (!detail) throw new AppError(404, "Ride not found");
    return jsonResponse(200, detail);
  });

  app.patch("/api/rides/:uuid", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const uuid = decodeURIComponent(context.req.param("uuid"));
    const body = await readJsonBody(context.req.raw);
    if (body.name !== undefined
      && (typeof body.name !== "string"
        || body.name.trim().length === 0
        || body.name.trim().length > 200)) {
      throw new AppError(400, "name must be 1..=200 characters");
    }
    if (body.rpe !== undefined && body.rpe !== null
      && (typeof body.rpe !== "number" || body.rpe < 1 || body.rpe > 10)) {
      throw new AppError(400, "rpe must be between 1 and 10");
    }
    if (body.feel !== undefined && body.feel !== null
      && (typeof body.feel !== "number" || body.feel < 1 || body.feel > 5)) {
      throw new AppError(400, "feel must be between 1 and 5");
    }
    if (body.notes !== undefined
      && (typeof body.notes !== "string" || body.notes.length > 2000)) {
      throw new AppError(400, "notes must be at most 2000 characters");
    }
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const ride = await stub.patchRide(uuid, body);
    if (!ride) throw new AppError(404, "Ride not found");
    return jsonResponse(200, {
      ride,
      ride_uuid: uuid,
      rpe: ride.rpe ?? null,
      feel: ride.feel ?? null,
      name: readString(ride, ["name"], "Ride"),
      notes: readString(ride, ["notes"]),
    });
  });

  app.get("/api/rides/:uuid/timeseries", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const uuid = decodeURIComponent(context.req.param("uuid"));
    const bucket = Math.min(300, Math.max(1,
      Number.parseInt(new URL(context.req.url).searchParams.get("bucket_seconds") ?? "15", 10)
      || 15));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const detail = await stub.getRideDetail(uuid);
    if (!detail) throw new AppError(404, "Ride not found");
    const fitBytes = readNumber(detail.ride, ["fit_bytes", "fitBytes"], 0);
    const key = readString(detail.ride, ["r2_fit_key", "r2FitKey"]);
    if (fitBytes <= 0 || !key) {
      throw new AppError(404, "FIT data not found for this activity");
    }
    const object = await env.RIDES_BUCKET.get(key);
    if (!object) throw new AppError(404, "FIT data not found for this activity");
    return jsonResponse(200, {
      ride_uuid: uuid,
      name: readString(detail.ride, ["name"], "Ride"),
      bucket_seconds: bucket,
      raw_samples: 0,
      points: [],
    });
  });

  app.get("/api/rides/:uuid/fit", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const uuid = decodeURIComponent(context.req.param("uuid"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const ride = await stub.getRide(uuid);
    if (!ride) throw new AppError(404, "Ride not found");
    const fitBytes = readNumber(ride, ["fit_bytes", "fitBytes"], 0);
    const key = readString(ride, ["r2_fit_key", "r2FitKey"]);
    if (fitBytes <= 0 || !key) throw new AppError(404, "FIT file not found in storage");
    const object = await env.RIDES_BUCKET.get(key);
    if (!object) throw new AppError(404, "FIT file not found in storage");
    const headers = new Headers({
      "Content-Type": "application/vnd.ant.fit",
      "Content-Disposition": `attachment; filename="${uuid}.fit"`,
    });
    return withSecurityHeaders(new Response(object.body, { status: 200, headers }));
  });

  app.delete("/api/rides/:uuid", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const uuid = decodeURIComponent(context.req.param("uuid"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const ride = await stub.getRide(uuid);
    if (!ride) throw new AppError(404, "Ride not found");
    const rideDay = readString(ride, ["ride_day", "rideDay"]);
    const key = readString(ride, ["r2_fit_key", "r2FitKey"]);
    await stub.deleteRide(uuid);
    if (key) await env.RIDES_BUCKET.delete(key);
    await recomputePmcFromDay(stub, rideDay);
    return jsonResponse(200, { ok: true });
  });
}
