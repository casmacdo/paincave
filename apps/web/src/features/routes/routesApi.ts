import type { RouteImageryManifest } from "@paincave/contracts";

import { apiFetch } from "../../lib/api";

export interface RouteRecord {
  id: string;
  name: string;
  source: string;
  is_preset: boolean;
  distance_m: number;
  total_ascent_m?: number;
  total_descent_m?: number;
  max_grade_pct?: number;
  loop_route: boolean;
  is_default: boolean;
  point_count: number;
  created_at?: string | null;
}

export interface RoutePoint {
  lat_deg: number;
  lon_deg: number;
  elevation_m: number;
}

export interface RouteDetail {
  route: RouteRecord;
  points: RoutePoint[];
}

export interface RouteUpdatePayload {
  name?: string;
  loop_route?: boolean;
  trim_start_idx?: number;
  trim_end_idx?: number;
  save_as_copy?: boolean;
  set_default?: boolean;
}

interface RouteListResponse {
  routes?: RouteRecord[];
}

export async function listRoutes(): Promise<RouteRecord[]> {
  const response = await apiFetch<RouteListResponse>("/api/routes");
  return Array.isArray(response.routes) ? response.routes : [];
}

export async function getRouteDetail(id: string): Promise<RouteDetail> {
  return apiFetch<RouteDetail>(
    `/api/routes/${encodeURIComponent(id)}`,
  );
}

export async function importGpxRoute(
  file: File,
  name?: string,
): Promise<RouteDetail> {
  if (!file.name.toLowerCase().endsWith(".gpx")) {
    throw new Error("routes.errors.unsupported_file");
  }
  const body = new FormData();
  body.set("file", file, file.name);
  if (name?.trim()) body.set("name", name.trim());

  const response = await fetch("/api/routes/gpx", {
    method: "POST",
    headers: {
      "X-Requested-With": "XMLHttpRequest",
    },
    body,
  });
  const text = await response.text();
  let parsed: unknown = null;
  if (text.trim()) {
    try {
      parsed = JSON.parse(text) as unknown;
    } catch {
      parsed = null;
    }
  }
  if (!response.ok) {
    throw new Error(
      parsed &&
        typeof parsed === "object" &&
        "message" in parsed &&
        typeof parsed.message === "string"
        ? parsed.message
        : "routes.errors.import_failed",
    );
  }
  return parsed as RouteDetail;
}

export async function updateRoute(
  id: string,
  payload: RouteUpdatePayload,
): Promise<RouteDetail> {
  return apiFetch<RouteDetail>(
    `/api/routes/${encodeURIComponent(id)}`,
    { method: "PATCH", body: payload },
  );
}

export async function duplicateRoute(
  id: string,
  name?: string,
): Promise<RouteDetail> {
  return apiFetch<RouteDetail>(
    `/api/routes/${encodeURIComponent(id)}/duplicate`,
    {
      method: "POST",
      body: name ? { name } : {},
    },
  );
}

export async function setDefaultRoute(id: string): Promise<{ ok: boolean }> {
  return apiFetch<{ ok: boolean }>(
    `/api/routes/${encodeURIComponent(id)}/default`,
    { method: "POST" },
  );
}

export async function deleteRoute(id: string): Promise<void> {
  await apiFetch<{ ok: boolean }>(
    `/api/routes/${encodeURIComponent(id)}`,
    { method: "DELETE" },
  );
}

export async function getRouteImagery(
  id: string,
): Promise<RouteImageryManifest | null> {
  try {
    const response = await apiFetch<
      RouteImageryManifest | { manifest?: RouteImageryManifest | null }
    >(`/api/routes/${encodeURIComponent(id)}/imagery`);
    if (response && typeof response === "object" && "manifest" in response) {
      return response.manifest ?? null;
    }
    return response as RouteImageryManifest;
  } catch {
    return null;
  }
}
