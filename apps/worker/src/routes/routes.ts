import type { Hono } from "hono";

import { verifyMutationCsrf } from "../lib/csrf";
import {
  registerRouteImageryRoutes,
  routeImageryR2Key,
} from "./routeImagery";
import type { WorkerEnv } from "../lib/types";
import {
  AppError,
  isRecord,
  isValidDay,
  jsonResponse,
  readBoolean,
  readNumber,
  readString,
  requireUiUserId,
} from "../services/errors";

interface RoutePoint {
  lat_deg: number;
  lon_deg: number;
  elevation_m: number;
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

function haversineDistance(
  lat1: number,
  lon1: number,
  lat2: number,
  lon2: number,
): number {
  const radians = Math.PI / 180;
  const deltaLat = (lat2 - lat1) * radians;
  const deltaLon = (lon2 - lon1) * radians;
  const a = Math.sin(deltaLat / 2) ** 2
    + Math.cos(lat1 * radians)
      * Math.cos(lat2 * radians)
      * Math.sin(deltaLon / 2) ** 2;
  return 6371000 * 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a));
}

function analyzePoints(
  points: RoutePoint[],
  name: string,
): {
  name: string;
  points: RoutePoint[];
  distance_m: number;
  total_ascent_m: number;
  max_grade_pct: number;
} {
  if (points.length < 2) {
    throw new AppError(400, "Route requires at least 2 points");
  }
  let distance = 0;
  let ascent = 0;
  let maxGrade = 0;
  for (let index = 1; index < points.length; index += 1) {
    const previous = points[index - 1];
    const current = points[index];
    if (!previous || !current) continue;
    const segment = haversineDistance(
      previous.lat_deg,
      previous.lon_deg,
      current.lat_deg,
      current.lon_deg,
    );
    distance += segment;
    const elevationDelta = current.elevation_m - previous.elevation_m;
    if (elevationDelta > 0) ascent += elevationDelta;
    if (segment > 0) {
      maxGrade = Math.max(maxGrade, Math.abs(elevationDelta / segment * 100));
    }
  }
  if (!Number.isFinite(distance) || distance <= 0) {
    throw new AppError(400, "Route distance must be greater than zero");
  }
  return {
    name,
    points,
    distance_m: distance,
    total_ascent_m: ascent,
    max_grade_pct: maxGrade,
  };
}

function parseGpx(gpxXml: string, fallbackName: string): {
  name: string;
  points: RoutePoint[];
  distance_m: number;
  total_ascent_m: number;
  max_grade_pct: number;
} {
  if (gpxXml.length > 5 * 1024 * 1024) {
    throw new AppError(400, "GPX file exceeds 5MB limit");
  }
  const nameMatch = gpxXml.match(/<name[^>]*>([\s\S]*?)<\/name>/i);
  const name = nameMatch?.[1]?.trim() || fallbackName;
  const points: RoutePoint[] = [];
  const pointRegex = /<trkpt\b([^>]*)>([\s\S]*?)<\/trkpt>/gi;
  for (const match of gpxXml.matchAll(pointRegex)) {
    const attributes = match[1] ?? "";
    const latMatch = attributes.match(/\blat="([^"]+)"/i);
    const lonMatch = attributes.match(/\blon="([^"]+)"/i);
    const lat = latMatch?.[1] ? Number.parseFloat(latMatch[1]) : Number.NaN;
    const lon = lonMatch?.[1] ? Number.parseFloat(lonMatch[1]) : Number.NaN;
    const eleMatch = (match[2] ?? "").match(/<ele[^>]*>([^<]+)<\/ele>/i);
    const elevation = eleMatch?.[1] ? Number.parseFloat(eleMatch[1]) : 0;
    if (Number.isFinite(lat) && Number.isFinite(lon) && Number.isFinite(elevation)) {
      points.push({ lat_deg: lat, lon_deg: lon, elevation_m: elevation });
    }
  }
  return analyzePoints(points, name);
}

async function readRoutePayload(
  env: WorkerEnv,
  key: string,
): Promise<{ points: RoutePoint[]; loop_route: boolean }> {
  const object = await env.RIDES_BUCKET.get(key);
  if (!object) throw new AppError(404, "Route geometry missing from storage");
  let payload: unknown;
  try {
    payload = await object.json();
  } catch {
    throw new AppError(500, "Corrupt route geometry in storage");
  }
  if (!isRecord(payload) || !Array.isArray(payload.points)) {
    throw new AppError(500, "Corrupt route geometry in storage: missing points array");
  }
  const points: RoutePoint[] = [];
  for (const value of payload.points) {
    if (!isRecord(value)) continue;
    const lat = typeof value.lat_deg === "number" ? value.lat_deg : null;
    const lon = typeof value.lon_deg === "number" ? value.lon_deg : null;
    const elevation = typeof value.elevation_m === "number"
      ? value.elevation_m
      : 0;
    if (lat !== null && lon !== null) {
      points.push({ lat_deg: lat, lon_deg: lon, elevation_m: elevation });
    }
  }
  return {
    points,
    loop_route: typeof payload.loop_route === "boolean"
      ? payload.loop_route
      : true,
  };
}

async function putRoutePayload(
  env: WorkerEnv,
  key: string,
  points: RoutePoint[],
  loopRoute: boolean,
  userId: string,
  routeId: string,
): Promise<void> {
  const blob = new Blob(
    [JSON.stringify({ points, loop_route: loopRoute })],
    { type: "application/json" },
  );
  await env.RIDES_BUCKET.put(key, blob.stream(), {
    httpMetadata: { contentType: "application/json" },
    customMetadata: { user_id: userId, route_id: routeId },
  });
}

async function getRouteRow(
  stub: { listRoutes(): Promise<Record<string, unknown>[]> },
  id: string,
): Promise<Record<string, unknown> | null> {
  const routes = await stub.listRoutes();
  return routes.find((route) => readString(route, ["id"]) === id) ?? null;
}

function routeSummary(
  row: Record<string, unknown>,
  defaultId: string,
  loopRoute = true,
): Record<string, unknown> {
  const id = readString(row, ["id"]);
  return {
    id,
    name: readString(row, ["name"]),
    source: readString(row, ["source"]),
    is_preset: false,
    distance_m: readNumber(row, ["distance_m", "distanceM"]),
    total_ascent_m: readNumber(row, ["total_ascent_m", "totalAscentM"]),
    total_descent_m: readNumber(row, ["total_descent_m", "totalDescentM"]),
    max_grade_pct: readNumber(row, ["max_grade_pct", "maxGradePct"]),
    loop_route: loopRoute,
    is_default: id === defaultId,
    point_count: readNumber(row, ["point_count", "pointCount"]),
    created_at: readString(row, ["created_at", "createdAt"]) || null,
  };
}

export function registerRouteRoutes(
  app: Hono<{ Bindings: WorkerEnv }>,
  env: WorkerEnv,
): void {
  app.get("/api/routes", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const rows = await stub.listRoutes();
    const profile = await stub.getProfile();
    const defaultId = readString(profile, ["default_route_id", "defaultRouteId"]);
    const routes: Record<string, unknown>[] = [];
    for (const row of rows) {
      const key = readString(row, ["r2_route_key", "r2RouteKey"]);
      let loop = true;
      if (key) {
        try {
          loop = (await readRoutePayload(env, key)).loop_route;
        } catch {
          loop = true;
        }
      }
      routes.push(routeSummary(row, defaultId, loop));
    }
    return jsonResponse(200, { routes });
  });

  app.get("/api/routes/default", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const profile = await stub.getProfile();
    const id = readString(profile, ["default_route_id", "defaultRouteId"]);
    if (!id) throw new AppError(404, "No default route configured");
    const row = await getRouteRow(stub, id);
    if (!row) throw new AppError(404, "Route not found");
    const key = readString(row, ["r2_route_key", "r2RouteKey"]);
    const payload = await readRoutePayload(env, key);
    return jsonResponse(200, {
      route: routeSummary(row, id, payload.loop_route),
      points: payload.points,
    });
  });

  app.post("/api/routes/gpx", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    let gpxXml = "";
    let name: string | null = null;
    const contentType = context.req.header("Content-Type")?.toLowerCase() ?? "";
    if (contentType.includes("multipart/form-data")) {
      let form: FormData;
      try {
        form = await context.req.raw.formData();
      } catch {
        throw new AppError(400, "Invalid multipart GPX upload");
      }
      const nameEntry = form.get("name");
      if (typeof nameEntry === "string") name = nameEntry.trim();
      const fileEntry = form.get("file");
      if (!(fileEntry instanceof Blob)) {
        throw new AppError(400, "Missing multipart file field");
      }
      if (fileEntry.size > 5 * 1024 * 1024) {
        throw new AppError(400, "GPX file exceeds 5MB limit");
      }
      gpxXml = await fileEntry.text();
    } else {
      const body = await readJsonBody(context.req.raw);
      if (typeof body.gpx_xml === "string") gpxXml = body.gpx_xml;
      if (typeof body.name === "string") name = body.name.trim();
      if (!gpxXml) throw new AppError(400, "gpx_xml is required");
    }
    const analyzed = parseGpx(gpxXml, name || "Imported Route");
    const routeName = (name || analyzed.name).trim().slice(0, 140);
    if (!routeName) throw new AppError(400, "Route name is required");
    const id = crypto.randomUUID();
    const key = `users/${userId}/routes/${id}.json`;
    await putRoutePayload(env, key, analyzed.points, true, userId, id);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    try {
      const route = await stub.upsertRoute({
        id,
        name: routeName,
        source: "gpx",
        distance_m: analyzed.distance_m,
        total_ascent_m: analyzed.total_ascent_m,
        max_grade_pct: analyzed.max_grade_pct,
        point_count: analyzed.points.length,
        r2_route_key: key,
      });
      return jsonResponse(201, {
        route: routeSummary(route, ""),
        points: analyzed.points,
      });
    } catch (error) {
      await env.RIDES_BUCKET.delete(key);
      throw error;
    }
  });

  app.post("/api/routes/:id/duplicate", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    let body: Record<string, unknown> = {};
    const rawText = await context.req.raw.clone().text();
    if (rawText.trim()) body = await readJsonBody(context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const row = await getRouteRow(stub, id);
    if (!row) throw new AppError(404, "Route not found");
    const oldKey = readString(row, ["r2_route_key", "r2RouteKey"]);
    const payload = await readRoutePayload(env, oldKey);
    const copyName = typeof body.name === "string" && body.name.trim()
      ? body.name.trim().slice(0, 140)
      : `${readString(row, ["name"]).slice(0, 134)} (Copy)`;
    const copyLoop = typeof body.loop_route === "boolean"
      ? body.loop_route
      : payload.loop_route;
    const analyzed = analyzePoints(payload.points, copyName);
    const newId = crypto.randomUUID();
    const newKey = `users/${userId}/routes/${newId}.json`;
    await putRoutePayload(env, newKey, analyzed.points, copyLoop, userId, newId);
    try {
      const route = await stub.upsertRoute({
        id: newId,
        name: copyName,
        source: readString(row, ["source"], "gpx"),
        distance_m: analyzed.distance_m,
        total_ascent_m: analyzed.total_ascent_m,
        max_grade_pct: analyzed.max_grade_pct,
        point_count: analyzed.points.length,
        r2_route_key: newKey,
      });
      if (readBoolean(body, ["set_default"], false)) {
        await stub.putProfile({ default_route_id: newId });
      }
      const profile = await stub.getProfile();
      const defaultId = readString(profile, ["default_route_id", "defaultRouteId"]);
      return jsonResponse(201, {
        route: routeSummary(route, defaultId, copyLoop),
        points: analyzed.points,
      });
    } catch (error) {
      await env.RIDES_BUCKET.delete(newKey);
      throw error;
    }
  });

  app.post("/api/routes/:id/default", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const row = await getRouteRow(stub, id);
    if (!row) throw new AppError(404, "Route not found");
    await stub.putProfile({ default_route_id: id });
    return jsonResponse(200, { ok: true, default_route_id: id });
  });

  app.patch("/api/routes/:id", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const body = await readJsonBody(context.req.raw);
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const row = await getRouteRow(stub, id);
    if (!row) throw new AppError(404, "Route not found");
    const oldKey = readString(row, ["r2_route_key", "r2RouteKey"]);
    if (!oldKey) throw new AppError(404, "Route geometry missing from storage");
    const oldPayload = await readRoutePayload(env, oldKey);

    const saveAsCopy = readBoolean(body, ["save_as_copy", "saveAsCopy"], false);
    const nextName = typeof body.name === "string" && body.name.trim()
      ? body.name.trim().slice(0, 140)
      : readString(row, ["name"]);
    const nextLoop = typeof body.loop_route === "boolean"
      ? body.loop_route
      : oldPayload.loop_route;
    const wantsTrim = body.trim_start_idx !== undefined
      || body.trim_end_idx !== undefined;
    let analyzed = analyzePoints(oldPayload.points, nextName);

    if (wantsTrim) {
      const start = typeof body.trim_start_idx === "number"
        ? body.trim_start_idx
        : 0;
      const end = typeof body.trim_end_idx === "number"
        ? body.trim_end_idx
        : oldPayload.points.length - 1;
      if (!Number.isInteger(start) || !Number.isInteger(end)
        || start < 0 || end >= oldPayload.points.length
        || start > end) {
        throw new AppError(400, "Invalid route trim indices");
      }
      const trimmed = oldPayload.points.slice(start, end + 1);
      analyzed = analyzePoints(trimmed, nextName);
    }

    if (saveAsCopy) {
      const newId = crypto.randomUUID();
      const newKey = `users/${userId}/routes/${newId}.json`;
      await putRoutePayload(env, newKey, analyzed.points, nextLoop, userId, newId);
      try {
        const route = await stub.upsertRoute({
          id: newId,
          name: nextName,
          source: readString(row, ["source"], "gpx"),
          distance_m: analyzed.distance_m,
          total_ascent_m: analyzed.total_ascent_m,
          max_grade_pct: analyzed.max_grade_pct,
          point_count: analyzed.points.length,
          r2_route_key: newKey,
        });
        if (readBoolean(body, ["set_default"], false)) {
          await stub.putProfile({ default_route_id: newId });
        }
        const profile = await stub.getProfile();
        const defaultId = readString(profile, ["default_route_id", "defaultRouteId"]);
        return jsonResponse(201, {
          route: routeSummary(route, defaultId, nextLoop),
          points: analyzed.points,
        });
      } catch (error) {
        await env.RIDES_BUCKET.delete(newKey);
        throw error;
      }
    }

    let newKey = oldKey;
    if (wantsTrim) {
      newKey = `users/${userId}/routes/${id}-${crypto.randomUUID()}.json`;
      await putRoutePayload(env, newKey, analyzed.points, nextLoop, userId, id);
    } else {
      await putRoutePayload(env, oldKey, analyzed.points, nextLoop, userId, id);
    }
    try {
      await stub.upsertRoute({
        id,
        name: nextName,
        source: readString(row, ["source"], "gpx"),
        distance_m: analyzed.distance_m,
        total_ascent_m: analyzed.total_ascent_m,
        max_grade_pct: analyzed.max_grade_pct,
        point_count: analyzed.points.length,
        r2_route_key: newKey,
      });
    } catch (error) {
      if (newKey === oldKey) {
        await putRoutePayload(
          env,
          oldKey,
          oldPayload.points,
          oldPayload.loop_route,
          userId,
          id,
        );
      } else {
        await env.RIDES_BUCKET.delete(newKey);
        await putRoutePayload(
          env,
          oldKey,
          oldPayload.points,
          oldPayload.loop_route,
          userId,
          id,
        );
      }
      throw error;
    }
    if (wantsTrim && oldKey !== newKey) await env.RIDES_BUCKET.delete(oldKey);
    if (readBoolean(body, ["set_default"], false)) {
      await stub.putProfile({ default_route_id: id });
    }
    const profile = await stub.getProfile();
    const defaultId = readString(profile, ["default_route_id", "defaultRouteId"]);
    return jsonResponse(200, {
      route: routeSummary(
        await stub.listRoutes().then((routes) =>
          routes.find((route) => readString(route, ["id"]) === id) ?? row),
        defaultId,
        nextLoop,
      ),
      points: analyzed.points,
    });
  });

  registerRouteImageryRoutes(app, env);

  app.get("/api/routes/:id", async (context) => {
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const row = await getRouteRow(stub, id);
    if (!row) throw new AppError(404, "Route not found");
    const key = readString(row, ["r2_route_key", "r2RouteKey"]);
    const payload = await readRoutePayload(env, key);
    const profile = await stub.getProfile();
    const defaultId = readString(profile, ["default_route_id", "defaultRouteId"]);
    return jsonResponse(200, {
      route: routeSummary(row, defaultId, payload.loop_route),
      points: payload.points,
    });
  });

  app.delete("/api/routes/:id", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    const userId = await requireUiUserId(env, context.req.raw);
    const id = decodeURIComponent(context.req.param("id"));
    const stub = env.USER_VAULT.get(env.USER_VAULT.idFromName(userId));
    const row = await getRouteRow(stub, id);
    if (!row) throw new AppError(404, "Route not found");
    const key = readString(row, ["r2_route_key", "r2RouteKey"]);
    await stub.deleteRoute(id);
    if (key) await env.RIDES_BUCKET.delete(key);
    await env.RIDES_BUCKET.delete(routeImageryR2Key(userId, id)).catch(() => undefined);
    return jsonResponse(200, { ok: true });
  });

  app.post("/api/routes/from-ride/:uuid", async (context) => {
    const csrf = verifyMutationCsrf(env, context.req.raw);
    if (csrf) return csrf;
    await requireUiUserId(env, context.req.raw);
    throw new AppError(501, "FIT route extraction is not implemented in R2-03");
  });
}
