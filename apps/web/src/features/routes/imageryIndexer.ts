import type {
  RouteImageryManifest,
  RouteImageryProvider,
} from "@paincave/contracts";

export type {
  RouteImageryFrame,
  RouteImageryManifest,
  RouteImageryProvider,
} from "@paincave/contracts";

export interface RouteImageryPoint {
  lat_deg: number;
  lon_deg: number;
  elevation_m?: number;
}

export interface SampledRouteWaypoint extends RouteImageryPoint {
  distance_m: number;
  bearing_deg: number;
}

export interface ImageryCandidate {
  image_id: string;
  lat_deg: number;
  lon_deg: number;
  thumb_url: string;
  image_url: string;
  compass_deg: number;
  is_pano: boolean;
  provider: "mapillary" | "panoramax";
  sequence_id?: string;
}

export type ImageryFetch = (
  input: RequestInfo | URL,
  init?: RequestInit,
) => Promise<Response>;

export type ImageryManifestCache = (
  manifest: RouteImageryManifest,
  r2Key: string,
) => void | Promise<void>;

export interface RouteImageryIndexOptions {
  provider?: "mapillary" | "panoramax" | "both";
  accessToken?: string;
  fetchImplementation?: ImageryFetch;
  fetch?: ImageryFetch;
  timeoutMs?: number;
  routeId?: string;
  userId?: string;
  cacheManifest?: ImageryManifestCache;
  storeManifest?: ImageryManifestCache;
  manifestStore?: ImageryManifestCache;
  cacheEndpoint?: string;
  spacingM?: number;
  maxRoutePoints?: number;
  maxSearchChunks?: number;
  chunkSize?: number;
  paddingM?: number;
  matchRadiusM?: number;
  bearingToleranceDeg?: number;
  signal?: AbortSignal;
}

export interface ImageryProviderQueryOptions {
  accessToken?: string;
  fetchImplementation?: ImageryFetch;
  timeoutMs?: number;
  signal?: AbortSignal;
}

export interface RouteImageryCacheOptions {
  routeId: string;
  userId: string;
  fetchImplementation?: ImageryFetch;
  endpoint?: string;
  timeoutMs?: number;
}

function isRouteImageryIndexOptions(
  value: RouteImageryIndexOptions | readonly RouteImageryPoint[],
): value is RouteImageryIndexOptions {
  return !Array.isArray(value);
}

export type ImageryIndexerOptions = RouteImageryIndexOptions;
export type RouteImageryCandidate = ImageryCandidate;

export const ROUTE_SAMPLE_SPACING_M = 20;
export const ROUTE_MATCH_RADIUS_M = 25;
export const ROUTE_BEARING_TOLERANCE_DEG = 45;
export const ROUTE_MAX_SAMPLE_POINTS = 500;
export const MAPILLARY_GRAPH_URL = "https://graph.mapillary.com/images";
export const PANORAMAX_STAC_URL = "https://api.panoramax.xyz/api/search";

export function haversineDistanceMeters(
  lat1: number, lon1: number, lat2: number, lon2: number,
): number {
  const rad = Math.PI / 180;
  const dLat = (lat2 - lat1) * rad;
  const dLon = (lon2 - lon1) * rad;
  const a = Math.sin(dLat / 2) ** 2 +
    Math.cos(lat1 * rad) * Math.cos(lat2 * rad) * Math.sin(dLon / 2) ** 2;
  return 6_371_000 * 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - Math.min(1, a)));
}
export const haversineMeters = haversineDistanceMeters;

export function greatCircleBearingDegrees(
  from: RouteImageryPoint,
  to: RouteImageryPoint,
): number {
  const rad = Math.PI / 180;
  const lat1 = from.lat_deg * rad;
  const lat2 = to.lat_deg * rad;
  const dLon = (to.lon_deg - from.lon_deg) * rad;
  const y = Math.sin(dLon) * Math.cos(lat2);
  const x = Math.cos(lat1) * Math.sin(lat2) -
    Math.sin(lat1) * Math.cos(lat2) * Math.cos(dLon);
  return (Math.atan2(y, x) * 180 / Math.PI + 360) % 360;
}
export const routeBearingDegrees = greatCircleBearingDegrees;
export const calculateBearing = greatCircleBearingDegrees;

export function angularBearingDifferenceDegrees(first: number, second: number): number {
  return Math.abs((((first - second) + 540) % 360) - 180);
}
export const bearingDifferenceDegrees = angularBearingDifferenceDegrees;
export const angularDifference = angularBearingDifferenceDegrees;

export function matchesBearingWithinTolerance(
  routeBearingDeg: number,
  imageBearingDeg: number,
  toleranceDeg = ROUTE_BEARING_TOLERANCE_DEG,
): boolean {
  return angularBearingDifferenceDegrees(routeBearingDeg, imageBearingDeg) <=
    toleranceDeg;
}
export const isBearingAligned = matchesBearingWithinTolerance;

function routeDistance(points: readonly RouteImageryPoint[]): number {
  let distance = 0;
  for (let i = 1; i < points.length; i += 1) {
    const previous = points[i - 1];
    const current = points[i];
    if (previous && current) {
      distance += haversineDistanceMeters(
        previous.lat_deg, previous.lon_deg, current.lat_deg, current.lon_deg,
      );
    }
  }
  return distance;
}

function pointAtDistance(
  points: readonly RouteImageryPoint[],
  target: number,
): RouteImageryPoint | null {
  if (points.length === 0) return null;
  let traveled = 0;
  for (let i = 1; i < points.length; i += 1) {
    const previous = points[i - 1];
    const current = points[i];
    if (!previous || !current) continue;
    const segment = haversineDistanceMeters(
      previous.lat_deg, previous.lon_deg, current.lat_deg, current.lon_deg,
    );
    if (target <= traveled + segment || i === points.length - 1) {
      const fraction = segment > 0
        ? Math.min(1, Math.max(0, (target - traveled) / segment))
        : 0;
      return {
        lat_deg: previous.lat_deg + (current.lat_deg - previous.lat_deg) * fraction,
        lon_deg: previous.lon_deg + (current.lon_deg - previous.lon_deg) * fraction,
        elevation_m: typeof previous.elevation_m === "number" &&
          typeof current.elevation_m === "number"
          ? previous.elevation_m + (current.elevation_m - previous.elevation_m) * fraction
          : undefined,
      };
    }
    traveled += segment;
  }
  return points[points.length - 1] ?? null;
}

export function sampleRouteWaypoints(
  points: readonly RouteImageryPoint[],
  spacingM = ROUTE_SAMPLE_SPACING_M,
  maxPoints = ROUTE_MAX_SAMPLE_POINTS,
): SampledRouteWaypoint[] {
  if (points.length === 0) return [];
  const spacing = Number.isFinite(spacingM) && spacingM > 0 ? spacingM : ROUTE_SAMPLE_SPACING_M;
  const cap = Number.isFinite(maxPoints)
    ? Math.max(2, Math.min(ROUTE_MAX_SAMPLE_POINTS, Math.floor(maxPoints)))
    : ROUTE_MAX_SAMPLE_POINTS;
  const total = routeDistance(points);
  if (total <= 0) {
    const first = points[0];
    return first ? [{ ...first, distance_m: 0, bearing_deg: 0 }] : [];
  }
  const samples: SampledRouteWaypoint[] = [];
  for (let distance = 0; distance <= total && samples.length < cap; distance += spacing) {
    const point = pointAtDistance(points, distance);
    if (!point) continue;
    const lookAhead = pointAtDistance(points, Math.min(total, distance + 1));
    samples.push({
      ...point,
      distance_m: distance,
      bearing_deg: lookAhead ? greatCircleBearingDegrees(point, lookAhead) : 0,
    });
  }
  const last = pointAtDistance(points, total);
  const previous = samples[samples.length - 1];
  if (last && (!previous || haversineDistanceMeters(
    previous.lat_deg, previous.lon_deg, last.lat_deg, last.lon_deg,
  ) > 0.1) && samples.length < cap) {
    samples.push({
      ...last,
      distance_m: total,
      bearing_deg: previous ? greatCircleBearingDegrees(previous, last) : 0,
    });
  }
  return samples;
}
export const sampleRouteEvery20m = sampleRouteWaypoints;

export function buildRouteBoundingBox(
  points: readonly RouteImageryPoint[],
  paddingM = 40,
): [number, number, number, number] | null {
  if (points.length === 0) return null;
  let west = Infinity;
  let south = Infinity;
  let east = -Infinity;
  let north = -Infinity;
  let latSum = 0;
  for (const point of points) {
    west = Math.min(west, point.lon_deg);
    south = Math.min(south, point.lat_deg);
    east = Math.max(east, point.lon_deg);
    north = Math.max(north, point.lat_deg);
    latSum += point.lat_deg;
  }
  const latPad = paddingM / 111_000;
  const averageLat = latSum / points.length;
  const lonPad = paddingM /
    (111_000 * Math.max(0.1, Math.cos(averageLat * Math.PI / 180)));
  return [west - lonPad, south - latPad, east + lonPad, north + latPad];
}

export function chunkRouteWaypoints<T>(
  points: readonly T[],
  chunkSize = 20,
): T[][] {
  const size = Number.isFinite(chunkSize) ? Math.max(1, Math.floor(chunkSize)) : 20;
  const chunks: T[][] = [];
  for (let i = 0; i < points.length; i += size) chunks.push(points.slice(i, i + size));
  return chunks;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function numberValue(...values: unknown[]): number | null {
  for (const value of values) {
    if (typeof value === "number" && Number.isFinite(value)) return value;
  }
  return null;
}

function stringValue(...values: unknown[]): string | null {
  for (const value of values) {
    if (typeof value === "string" && value.trim().length > 0) return value;
  }
  return null;
}

function coordinates(value: unknown): [number, number] | null {
  if (Array.isArray(value) && value.length >= 2) {
    const lon = numberValue(value[0]);
    const lat = numberValue(value[1]);
    return lon !== null && lat !== null ? [lon, lat] : null;
  }
  return isRecord(value) ? coordinates(value.coordinates) : null;
}

function assetUrl(assets: unknown): string | null {
  if (!isRecord(assets)) return null;
  for (const name of ["preview", "thumb", "thumbnail", "hd", "sd", "image", "visual"]) {
    const asset = assets[name];
    if (typeof asset === "string") return asset;
    if (isRecord(asset)) {
      const href = stringValue(asset.href, asset.url);
      if (href) return href;
    }
  }
  return null;
}

async function fetchJson(
  url: string,
  fetchImplementation: ImageryFetch,
  timeoutMs: number,
  signal?: AbortSignal,
): Promise<unknown | null> {
  const controller = new AbortController();
  const onAbort = (): void => controller.abort();
  if (signal?.aborted) controller.abort();
  else signal?.addEventListener("abort", onAbort, { once: true });
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const response = await fetchImplementation(url, {
      method: "GET",
      headers: { Accept: "application/json" },
      signal: controller.signal,
    });
    return response.ok ? await response.json() : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
    signal?.removeEventListener("abort", onAbort);
  }
}

export async function queryMapillary(
  points: readonly RouteImageryPoint[],
  options: ImageryProviderQueryOptions = {},
): Promise<ImageryCandidate[]> {
  if (!options.accessToken) return [];
  const bbox = buildRouteBoundingBox(points);
  if (!bbox) return [];
  const url = new URL(MAPILLARY_GRAPH_URL);
  url.searchParams.set("bbox", bbox.join(","));
  url.searchParams.set("limit", "100");
  url.searchParams.set("fields", "id,geometry,computed_geometry,thumb_256_url,thumb_1024_url,thumb_original_url,computed_compass_angle,compass_angle,is_pano,camera_type,sequence_id");
  url.searchParams.set("access_token", options.accessToken);
  const payload = await fetchJson(
    url.toString(), options.fetchImplementation ?? globalThis.fetch,
    options.timeoutMs ?? 2500, options.signal,
  );
  if (!isRecord(payload) || !Array.isArray(payload.data)) return [];
  const candidates: ImageryCandidate[] = [];
  for (const value of payload.data) {
    if (!isRecord(value)) continue;
    const id = stringValue(value.id);
    const geometry = isRecord(value.computed_geometry)
      ? value.computed_geometry
      : value.geometry;
    const point = coordinates(geometry);
    const lon = point?.[0] ?? numberValue(value.computed_longitude, value.lon, value.longitude);
    const lat = point?.[1] ?? numberValue(value.computed_latitude, value.lat, value.latitude);
    const compass = numberValue(value.computed_compass_angle, value.compass_angle);
    const imageUrl = stringValue(
      value.thumb_original_url, value.thumb_2048_url,
      value.thumb_1024_url, value.thumb_url,
    );
    const thumbUrl = stringValue(value.thumb_256_url, value.thumb_1024_url, imageUrl);
    if (!id || lon === null || lat === null || compass === null || !imageUrl || !thumbUrl) continue;
    const cameraType = stringValue(value.camera_type);
    candidates.push({
      image_id: id, lat_deg: lat, lon_deg: lon,
      thumb_url: thumbUrl, image_url: imageUrl,
      compass_deg: (compass + 360) % 360,
      is_pano: value.is_pano === true || cameraType?.toLowerCase() === "spherical",
      provider: "mapillary",
      sequence_id: stringValue(value.sequence_id, value.sequence) ?? undefined,
    });
  }
  return candidates;
}

export async function queryPanoramax(
  points: readonly RouteImageryPoint[],
  options: ImageryProviderQueryOptions = {},
): Promise<ImageryCandidate[]> {
  const bbox = buildRouteBoundingBox(points);
  if (!bbox) return [];
  const url = new URL(PANORAMAX_STAC_URL);
  url.searchParams.set("bbox", bbox.join(","));
  url.searchParams.set("limit", "100");
  url.searchParams.set("f", "geojson");
  const payload = await fetchJson(
    url.toString(), options.fetchImplementation ?? globalThis.fetch,
    options.timeoutMs ?? 2500, options.signal,
  );
  if (!isRecord(payload)) return [];
  const features = Array.isArray(payload.features)
    ? payload.features
    : Array.isArray(payload.items) ? payload.items : [];
  const candidates: ImageryCandidate[] = [];
  for (const value of features) {
    if (!isRecord(value)) continue;
    const properties = isRecord(value.properties) ? value.properties : value;
    const id = stringValue(value.id, properties.id);
    const point = coordinates(value.geometry);
    const lon = point?.[0] ?? numberValue(properties.lon_deg, properties.longitude);
    const lat = point?.[1] ?? numberValue(properties.lat_deg, properties.latitude);
    const compass = numberValue(
      properties.compass_angle, properties.computed_compass_angle,
      properties.heading, properties.bearing,
    );
    const assets = isRecord(value.assets) ? value.assets
      : isRecord(properties.assets) ? properties.assets : null;
    const imageUrl = assetUrl(assets) ??
      stringValue(properties.image_url, properties.url);
    if (!id || lon === null || lat === null || compass === null || !imageUrl) continue;
    candidates.push({
      image_id: id, lat_deg: lat, lon_deg: lon,
      thumb_url: assetUrl(assets) ?? imageUrl, image_url: imageUrl,
      compass_deg: (compass + 360) % 360,
      is_pano: properties.is_pano === true || properties.pano === true ||
        stringValue(properties.camera_type)?.toLowerCase() === "spherical",
      provider: "panoramax",
      sequence_id: stringValue(properties.sequence_id, properties.collection) ?? undefined,
    });
  }
  return candidates;
}

export function getRouteImageryR2Key(userId: string, routeId: string): string {
  return `users/${userId}/routes/${routeId}-imagery.json`;
}
export const routeImageryR2Key = (routeId: string, userId: string): string =>
  getRouteImageryR2Key(userId, routeId);
export const buildRouteImageryR2Key = getRouteImageryR2Key;
export const getRouteImageryCacheKey = getRouteImageryR2Key;

export function formatCoverageBadge(
  coverage: RouteImageryManifest | number,
  locale: "fr-CA" | "en" | "fr" | "en-CA" = "fr-CA",
): string {
  const pct = typeof coverage === "number" ? coverage : coverage.coverage_pct;
  const rounded = Math.max(0, Math.min(100, Math.round(pct)));
  return locale.toLowerCase().startsWith("fr")
    ? `${rounded} % de couverture`
    : `${rounded}% coverage`;
}
export const coverageBadgeLabel = formatCoverageBadge;
export const formatRouteImageryCoverage = formatCoverageBadge;

export function coverageBadgeLabels(coverage: RouteImageryManifest | number): {
  "fr-CA": string;
  en: string;
} {
  return {
    "fr-CA": formatCoverageBadge(coverage, "fr-CA"),
    en: formatCoverageBadge(coverage, "en"),
  };
}

export function buildRouteImageryManifest(
  points: readonly RouteImageryPoint[],
  candidates: readonly ImageryCandidate[],
  matchRadiusM = ROUTE_MATCH_RADIUS_M,
  bearingToleranceDeg = ROUTE_BEARING_TOLERANCE_DEG,
): RouteImageryManifest {
  const samples = sampleRouteWaypoints(points);
  if (samples.length === 0) {
    return { provider: "none", coverage_pct: 0, frames: [] };
  }
  const seenIds = new Set<string>();
  const matched: Array<{ candidate: ImageryCandidate; sample: SampledRouteWaypoint }> = [];
  for (const candidate of candidates) {
    if (!candidate.image_id || seenIds.has(candidate.image_id)) continue;
    let nearest: SampledRouteWaypoint | null = null;
    let nearestDistance = Infinity;
    for (const sample of samples) {
      const distance = haversineDistanceMeters(
        sample.lat_deg, sample.lon_deg, candidate.lat_deg, candidate.lon_deg,
      );
      if (distance < nearestDistance) {
        nearest = sample;
        nearestDistance = distance;
      }
    }
    if (!nearest ||
      nearestDistance > matchRadiusM ||
      angularBearingDifferenceDegrees(nearest.bearing_deg, candidate.compass_deg) >
        bearingToleranceDeg) continue;
    seenIds.add(candidate.image_id);
    matched.push({ candidate, sample: nearest });
  }
  matched.sort((left, right) => {
    const distance = left.sample.distance_m - right.sample.distance_m;
    if (distance !== 0) return distance;
    if (left.candidate.is_pano !== right.candidate.is_pano) {
      return left.candidate.is_pano ? -1 : 1;
    }
    return 0;
  });
  const frames = matched.map(({ candidate, sample }) => ({
    distance_m: Math.round(sample.distance_m * 10) / 10,
    image_id: candidate.image_id,
    thumb_url: candidate.thumb_url,
    image_url: candidate.image_url,
    compass_deg: candidate.compass_deg,
    is_pano: candidate.is_pano,
  }));
  const covered = samples.filter((sample) =>
    frames.some((frame) => Math.abs(frame.distance_m - sample.distance_m) <= matchRadiusM),
  ).length;
  const mapillary = matched.some(({ candidate }) => candidate.provider === "mapillary");
  const panoramax = matched.some(({ candidate }) => candidate.provider === "panoramax");
  const provider: RouteImageryProvider =
    mapillary && panoramax ? "mixed" : mapillary ? "mapillary" :
      panoramax ? "panoramax" : "none";
  return {
    provider,
    coverage_pct: samples.length > 0
      ? Math.round(covered / samples.length * 100)
      : 0,
    frames,
  };
}
export const buildImageryManifest = buildRouteImageryManifest;

export async function cacheRouteImageryManifest(
  manifest: RouteImageryManifest,
  routeIdOrOptions: string | RouteImageryCacheOptions,
  userIdOrFetch?: string | ImageryFetch,
  fetchArgument?: ImageryFetch,
): Promise<boolean> {
  const options: RouteImageryCacheOptions = typeof routeIdOrOptions === "object"
    ? routeIdOrOptions
    : {
      routeId: routeIdOrOptions,
      userId: typeof userIdOrFetch === "string" ? userIdOrFetch : "",
      fetchImplementation: typeof userIdOrFetch === "function" ? userIdOrFetch : fetchArgument,
    };
  if (!options.routeId) return false;
  const r2Key = getRouteImageryR2Key(options.userId, options.routeId);
  const endpoint = options.endpoint ??
    `/api/routes/${encodeURIComponent(options.routeId)}/imagery`;
  try {
    const fetchImplementation = options.fetchImplementation ?? globalThis.fetch;
    const response = await fetchImplementation(endpoint, {
      method: "PUT",
      headers: {
        "Content-Type": "application/json",
        "X-Requested-With": "XMLHttpRequest",
      },
      body: JSON.stringify({ r2_key: r2Key, manifest }),
    });
    return response.ok;
  } catch {
    return false;
  }
}
export const saveRouteImageryManifest = cacheRouteImageryManifest;
export const storeRouteImageryManifest = cacheRouteImageryManifest;

async function withFallback<T>(
  promise: Promise<T>,
  timeoutMs: number,
  fallback: T,
): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | null = null;
  try {
    return await Promise.race([
      promise,
      new Promise<T>((resolve) => {
        timer = setTimeout(() => resolve(fallback), timeoutMs);
      }),
    ]);
  } finally {
    if (timer !== null) clearTimeout(timer);
  }
}

export async function indexRouteImagery(
  routeOrPoints: string | readonly RouteImageryPoint[],
  optionsOrPoints:
    | RouteImageryIndexOptions
    | readonly RouteImageryPoint[] = {},
  maybeOptions: RouteImageryIndexOptions = {},
): Promise<RouteImageryManifest> {
  const empty: RouteImageryManifest = { provider: "none", coverage_pct: 0, frames: [] };
  let points: readonly RouteImageryPoint[];
  let options: RouteImageryIndexOptions;
  if (typeof routeOrPoints === "string") {
    if (!Array.isArray(optionsOrPoints)) return empty;
    points = optionsOrPoints;
    options = { ...maybeOptions, routeId: routeOrPoints };
  } else {
    points = routeOrPoints;
    options = isRouteImageryIndexOptions(optionsOrPoints)
      ? optionsOrPoints
      : maybeOptions;
  }
  if (points.length < 2) return empty;
  const timeoutMs = Number.isFinite(options.timeoutMs)
    ? Math.max(1, Math.floor(options.timeoutMs ?? 8000))
    : 8000;
  const core = (async (): Promise<RouteImageryManifest> => {
    const samples = sampleRouteWaypoints(
      points, options.spacingM ?? ROUTE_SAMPLE_SPACING_M,
      options.maxRoutePoints ?? ROUTE_MAX_SAMPLE_POINTS,
    );
    const chunkSize = options.chunkSize ?? 20;
    const chunks = chunkRouteWaypoints(samples, chunkSize)
      .slice(0, options.maxSearchChunks ?? 25);
    const fetchImplementation = options.fetchImplementation ?? options.fetch ??
      globalThis.fetch;
    const candidates: ImageryCandidate[] = [];
    const useMapillary = options.provider === "mapillary" ||
      options.provider === "both" ||
      (options.provider === undefined && Boolean(options.accessToken));
    const usePanoramax = options.provider === "panoramax" ||
      options.provider === "both" ||
      options.provider === undefined;
    for (const chunk of chunks) {
      if (useMapillary) {
        const found = await queryMapillary(chunk, {
          accessToken: options.accessToken,
          fetchImplementation,
          timeoutMs: 2500,
          signal: options.signal,
        });
        candidates.push(...found);
      }
      if (usePanoramax) {
        const found = await queryPanoramax(chunk, {
          fetchImplementation,
          timeoutMs: 2500,
          signal: options.signal,
        });
        candidates.push(...found);
      }
    }
    const manifest = buildRouteImageryManifest(
      points, candidates,
      options.matchRadiusM ?? ROUTE_MATCH_RADIUS_M,
      options.bearingToleranceDeg ?? ROUTE_BEARING_TOLERANCE_DEG,
    );
    const cache = options.cacheManifest ?? options.storeManifest ?? options.manifestStore;
    if (options.routeId && (cache || options.userId)) {
      const r2Key = getRouteImageryR2Key(options.userId ?? "", options.routeId);
      try {
        if (cache) await cache(manifest, r2Key);
        else await cacheRouteImageryManifest(manifest, {
          routeId: options.routeId,
          userId: options.userId ?? "",
          fetchImplementation,
          endpoint: options.cacheEndpoint,
        });
      } catch {
        return manifest;
      }
    }
    return manifest;
  })();
  return withFallback(core, timeoutMs, empty);
}
export const prepareRouteImagery = indexRouteImagery;
export const indexRouteImageryOnDemand = indexRouteImagery;
export const buildRouteImageryManifestCached = indexRouteImagery;
