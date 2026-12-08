import type {
  RouteImageryManifest,
  RoutePayload,
} from "@paincave/contracts";

import { apiFetch } from "../../../lib/api";

interface RouteListRecord {
  id: string;
  name: string;
}

interface RouteListResponse {
  routes?: RouteListRecord[];
}

export async function loadRouteImageryManifest(
  route: RoutePayload | null,
): Promise<RouteImageryManifest | null> {
  if (!route) return null;
  const response = await apiFetch<RouteListResponse>("/api/routes");
  const routeName = route.name.trim();
  const record = response.routes?.find(
    (candidate) => candidate.name.trim() === routeName,
  );
  if (!record) return null;
  return apiFetch<RouteImageryManifest>(
    `/api/routes/${encodeURIComponent(record.id)}/imagery`,
  );
}
