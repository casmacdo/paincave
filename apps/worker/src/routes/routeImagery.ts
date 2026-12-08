import type { Hono } from "hono";

import { verifyMutationCsrf } from "../lib/csrf";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  isRecord,
  jsonResponse,
  readString,
  requireUiUserId,
} from "../services/errors";

const MAX_MANIFEST_BYTES = 2 * 1024 * 1024;

export function routeImageryR2Key(userId: string, routeId: string): string {
  return `users/${userId}/routes/${routeId}-imagery.json`;
}

interface ValidatedFrame {
  distance_m: number;
  image_id: string;
  thumb_url: string;
  image_url: string;
  compass_deg: number;
  is_pano: boolean;
}

interface ValidatedManifest {
  provider: string;
  coverage_pct: number;
  frames: ValidatedFrame[];
}

function validateManifest(input: unknown): ValidatedManifest {
  if (!isRecord(input)) {
    throw new AppError(400, "Imagery manifest must be a JSON object");
  }
  const provider = typeof input.provider === "string" ? input.provider.trim() : "";
  if (!provider) {
    throw new AppError(400, "provider is required");
  }
  const coverage = input.coverage_pct;
  if (typeof coverage !== "number" || !Number.isFinite(coverage) || coverage < 0 || coverage > 100) {
    throw new AppError(400, "coverage_pct must be between 0 and 100");
  }
  if (!Array.isArray(input.frames)) {
    throw new AppError(400, "frames must be an array");
  }
  const frames: ValidatedFrame[] = [];
  for (const item of input.frames) {
    if (!isRecord(item)) {
      throw new AppError(400, "Every imagery frame must be an object");
    }
    const distanceM = item.distance_m;
    const compassDeg = item.compass_deg;
    const imageId = typeof item.image_id === "string" ? item.image_id.trim() : "";
    const thumbUrl = typeof item.thumb_url === "string" ? item.thumb_url.trim() : "";
    const imageUrl = typeof item.image_url === "string" ? item.image_url.trim() : "";
    const isPano = typeof item.is_pano === "boolean" ? item.is_pano : false;
    if (
      typeof distanceM !== "number" ||
      !Number.isFinite(distanceM) ||
      distanceM < 0 ||
      typeof compassDeg !== "number" ||
      !Number.isFinite(compassDeg) ||
      !imageId ||
      !imageUrl
    ) {
      throw new AppError(400, "Invalid imagery frame fields");
    }
    frames.push({
      distance_m: distanceM,
      image_id: imageId,
      thumb_url: thumbUrl || imageUrl,
      image_url: imageUrl,
      compass_deg: compassDeg,
      is_pano: isPano,
    });
  }
  return {
    provider,
    coverage_pct: coverage,
    frames,
  };
}

export function registerRouteImageryRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.get("/api/routes/:id/imagery", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const routes = await stub.listRoutes();
    const exists = routes.some((row) => readString(row, ["id"]) === id);
    if (!exists) throw new AppError(404, "Route not found");

    const object = await env.RIDES_BUCKET.get(routeImageryR2Key(userId, id));
    if (!object) throw new AppError(404, "Route imagery manifest not found");
    const parsed: unknown = JSON.parse(await object.text());
    return jsonResponse(200, parsed);
  });

  app.put("/api/routes/:id/imagery", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const routes = await stub.listRoutes();
    const exists = routes.some((row) => readString(row, ["id"]) === id);
    if (!exists) throw new AppError(404, "Route not found");

    const rawText = await context.req.text();
    if (rawText.length > MAX_MANIFEST_BYTES) {
      throw new AppError(413, "Imagery manifest exceeds 2 MB limit");
    }
    let parsed: unknown;
    try {
      parsed = JSON.parse(rawText);
    } catch {
      throw new AppError(400, "Invalid JSON payload");
    }
    const manifestInput = isRecord(parsed) && isRecord(parsed.manifest)
      ? parsed.manifest
      : parsed;
    const manifest = validateManifest(manifestInput);
    const key = routeImageryR2Key(userId, id);
    await env.RIDES_BUCKET.put(key, JSON.stringify(manifest), {
      httpMetadata: { contentType: "application/json; charset=utf-8" },
    });
    return jsonResponse(200, {
      ok: true,
      key,
      coverage_pct: manifest.coverage_pct,
      frame_count: manifest.frames.length,
    });
  });
}
