import { useEffect, useMemo, useRef, useState } from "react";
import "maplibre-gl/dist/maplibre-gl.css";

import type { RoutePayload } from "@paincave/contracts";

export interface RoutePosition {
  latDeg: number;
  lonDeg: number;
  elevationM: number;
  bearingDeg: number;
  distanceM: number;
}

export interface MapLibre3DFollowProps {
  route?: RoutePayload | null;
  distanceM?: number | null;
  distance_m?: number | null;
  currentDistanceM?: number | null;
  currentDistance_m?: number | null;
  bearingDeg?: number | null;
  bearing_deg?: number | null;
  speedKph?: number | null;
  speed_kph?: number | null;
  height?: number;
  mapStyleUrl?: string;
  terrainUrl?: string;
  offline?: boolean;
  reason?: string;
  onUnavailable?: () => void;
}

const DEFAULT_MAP_STYLE = "https://tiles.openfreemap.org/styles/bright";
const DEFAULT_TERRAIN_URL =
  "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png";

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.max(minimum, Math.min(maximum, value));
}

export function normalizeBearing(bearingDeg: number): number {
  if (!Number.isFinite(bearingDeg)) return 0;
  return ((bearingDeg % 360) + 360) % 360;
}

export function haversineMeters(
  latA: number,
  lonA: number,
  latB: number,
  lonB: number,
): number {
  const earthRadiusM = 6_371_000;
  const latARadians = latA * Math.PI / 180;
  const latBRadians = latB * Math.PI / 180;
  const deltaLat = (latB - latA) * Math.PI / 180;
  const deltaLon = (lonB - lonA) * Math.PI / 180;
  const sinLat = Math.sin(deltaLat / 2);
  const sinLon = Math.sin(deltaLon / 2);
  const haversine =
    sinLat * sinLat +
    Math.cos(latARadians) * Math.cos(latBRadians) *
      sinLon * sinLon;
  return earthRadiusM * 2 * Math.asin(Math.sqrt(clamp(haversine, 0, 1)));
}

export function greatCircleBearing(
  latA: number,
  lonA: number,
  latB: number,
  lonB: number,
): number {
  const latARadians = latA * Math.PI / 180;
  const latBRadians = latB * Math.PI / 180;
  const deltaLon = (lonB - lonA) * Math.PI / 180;
  const y =
    Math.sin(deltaLon) * Math.cos(latBRadians);
  const x =
    Math.cos(latARadians) * Math.sin(latBRadians) -
    Math.sin(latARadians) * Math.cos(latBRadians) * Math.cos(deltaLon);
  return normalizeBearing(Math.atan2(y, x) * 180 / Math.PI);
}

export function routePositionAtDistance(
  route: RoutePayload | null,
  distanceM: number,
): RoutePosition | null {
  if (!route || route.points.length === 0) return null;
  if (route.points.length === 1) {
    const point = route.points[0];
    if (!point) return null;
    return {
      latDeg: point.lat_deg,
      lonDeg: point.lon_deg,
      elevationM: point.elevation_m,
      bearingDeg: 0,
      distanceM: 0,
    };
  }
  const distances: number[] = [0];
  for (let index = 1; index < route.points.length; index += 1) {
    const previous = route.points[index - 1];
    const current = route.points[index];
    if (!previous || !current) continue;
    distances.push(
      (distances[index - 1] ?? 0) +
        haversineMeters(
          previous.lat_deg,
          previous.lon_deg,
          current.lat_deg,
          current.lon_deg,
        ),
    );
  }
  const target = clamp(distanceM, 0, distances.at(-1) ?? 0);
  let segmentIndex = 1;
  for (; segmentIndex < distances.length; segmentIndex += 1) {
    if ((distances[segmentIndex] ?? 0) >= target) break;
  }
  const startIndex = Math.max(0, segmentIndex - 1);
  const endIndex = Math.min(route.points.length - 1, segmentIndex);
  const start = route.points[startIndex];
  const end = route.points[endIndex];
  const startDistance = distances[startIndex] ?? 0;
  const endDistance = distances[endIndex] ?? startDistance;
  if (!start || !end) return null;
  const span = endDistance - startDistance;
  const progress = span > 0
    ? clamp((target - startDistance) / span, 0, 1)
    : 0;
  return {
    latDeg: start.lat_deg + (end.lat_deg - start.lat_deg) * progress,
    lonDeg: start.lon_deg + (end.lon_deg - start.lon_deg) * progress,
    elevationM:
      start.elevation_m +
      (end.elevation_m - start.elevation_m) * progress,
    bearingDeg: greatCircleBearing(
      start.lat_deg,
      start.lon_deg,
      end.lat_deg,
      end.lon_deg,
    ),
    distanceM: target,
  };
}

export const positionAtRouteDistance = routePositionAtDistance;

export function resolveOptionalNumber(
  camelCase: number | null | undefined,
  snakeCase: number | null | undefined,
  fallback: number,
): number {
  const selected = camelCase ?? snakeCase;
  return typeof selected === "number" && Number.isFinite(selected)
    ? selected
    : fallback;
}

export function MapLibre3DFollow({
  route,
  distanceM,
  distance_m,
  currentDistanceM,
  currentDistance_m,
  bearingDeg,
  bearing_deg,
  speedKph,
  speed_kph,
  height = 420,
  mapStyleUrl = DEFAULT_MAP_STYLE,
  terrainUrl = DEFAULT_TERRAIN_URL,
  offline = false,
  reason,
  onUnavailable,
}: MapLibre3DFollowProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const mapRef = useRef<import("maplibre-gl").Map | null>(null);
  const [mapReady, setMapReady] = useState(false);
  const [mapUnavailable, setMapUnavailable] = useState(false);
  const resolvedDistance = resolveOptionalNumber(
    distanceM ?? distance_m,
    currentDistanceM ?? currentDistance_m,
    0,
  );
  const resolvedBearing = resolveOptionalNumber(bearingDeg, bearing_deg, 0);
  const resolvedSpeed = resolveOptionalNumber(speedKph, speed_kph, 0);
  const position = useMemo(
    () => routePositionAtDistance(route ?? null, resolvedDistance),
    [route, resolvedDistance],
  );

  useEffect(() => {
    let disposed = false;
    let map: import("maplibre-gl").Map | null = null;
    setMapReady(false);
    setMapUnavailable(false);
    if (!route || route.points.length < 2 || offline) {
      setMapUnavailable(true);
      onUnavailable?.();
      return undefined;
    }
    void import("maplibre-gl")
      .then((module) => {
        if (disposed || !containerRef.current) return;
        try {
          const start = position ?? routePositionAtDistance(route, 0);
          const instance = new module.Map({
            container: containerRef.current,
            style: mapStyleUrl,
            center: start
              ? [start.lonDeg, start.latDeg]
              : [0, 0],
            zoom: 17.5,
            pitch: 65,
            bearing: normalizeBearing(
              typeof bearingDeg === "number" ||
                typeof bearing_deg === "number"
                ? resolvedBearing
                : start?.bearingDeg ?? 0,
            ),
            interactive: true,
            attributionControl: false,
          });
          map = instance;
          mapRef.current = instance;
          instance.on("load", () => {
            if (disposed) return;
            try {
              if (!instance.getSource("virtual-3d-terrain")) {
                instance.addSource("virtual-3d-terrain", {
                  type: "raster-dem",
                  tiles: [terrainUrl],
                  tileSize: 256,
                  encoding: "terrarium",
                });
                instance.setTerrain({
                  source: "virtual-3d-terrain",
                  exaggeration: 1.2,
                });
              }
              if (
                instance.getSource("openmaptiles") &&
                !instance.getLayer("virtual-3d-buildings")
              ) {
                instance.addLayer({
                  id: "virtual-3d-buildings",
                  type: "fill-extrusion",
                  source: "openmaptiles",
                  "source-layer": "building",
                  minzoom: 15,
                  paint: {
                    "fill-extrusion-color": "#9aa0a6",
                    "fill-extrusion-height": [
                      "coalesce",
                      ["get", "render_height"],
                      ["get", "height"],
                      8,
                    ],
                    "fill-extrusion-opacity": 0.72,
                  },
                });
              }
              if (!instance.getSource("virtual-3d-route")) {
                instance.addSource("virtual-3d-route", {
                  type: "geojson",
                  data: {
                    type: "Feature",
                    properties: {},
                    geometry: {
                      type: "LineString",
                      coordinates: route.points.map((pt) => [pt.lon_deg, pt.lat_deg]),
                    },
                  },
                });
                instance.addLayer({
                  id: "virtual-3d-route-line",
                  type: "line",
                  source: "virtual-3d-route",
                  paint: {
                    "line-color": "#387556",
                    "line-width": 5,
                  },
                });
              }
              setMapReady(true);
            } catch {
              setMapUnavailable(true);
              onUnavailable?.();
            }
          });
          instance.on("error", () => {
            if (!disposed) {
              setMapUnavailable(true);
              onUnavailable?.();
            }
          });
        } catch {
          if (!disposed) {
            setMapUnavailable(true);
            onUnavailable?.();
          }
        }
      })
      .catch(() => {
        if (!disposed) {
          setMapUnavailable(true);
          onUnavailable?.();
        }
      });
    return () => {
      disposed = true;
      mapRef.current = null;
      map?.remove();
    };
  }, [
    mapStyleUrl,
    offline,
    route,
    terrainUrl,
  ]);

  useEffect(() => {
    if (!mapReady) return;
    const map = mapRef.current;
    if (!map || !position) return;
    const bearingProvided =
      typeof bearingDeg === "number" ||
      typeof bearing_deg === "number";
    const bearing = normalizeBearing(
      bearingProvided ? resolvedBearing : position.bearingDeg,
    );
    if (typeof map.easeTo === "function") {
      map.easeTo({
        center: [position.lonDeg, position.latDeg],
        zoom: 17.5,
        pitch: 65,
        bearing,
        duration: 240,
      });
    }
  }, [mapReady, position, resolvedBearing, resolvedSpeed]);

  const fallbackPolyline = useMemo(() => {
    if (!route || route.points.length === 0) return "";
    const lats = route.points.map((point) => point.lat_deg);
    const lons = route.points.map((point) => point.lon_deg);
    const minLat = Math.min(...lats);
    const maxLat = Math.max(...lats);
    const minLon = Math.min(...lons);
    const maxLon = Math.max(...lons);
    const latSpan = Math.max(0.0001, maxLat - minLat);
    const lonSpan = Math.max(0.0001, maxLon - minLon);
    return route.points
      .map((point) => {
        const x = 24 + ((point.lon_deg - minLon) / lonSpan) * 592;
        const y = height - 24 - ((point.lat_deg - minLat) / latSpan) * (height - 48);
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
  }, [height, route]);

  return (
    <div
      ref={containerRef}
      className="relative w-full overflow-hidden rounded-xl bg-[var(--pc-inset)]"
      data-testid="maplibre-3d-follow"
      data-map-ready={mapReady ? "true" : "false"}
      data-pitch="65"
      data-bearing={normalizeBearing(
        typeof bearingDeg === "number" ||
          typeof bearing_deg === "number"
          ? resolvedBearing
          : position?.bearingDeg ?? 0,
      ).toFixed(2)}
      data-center-lat={position?.latDeg.toFixed(6) ?? ""}
      data-center-lon={position?.lonDeg.toFixed(6) ?? ""}
      data-fallback-reason={reason ?? "imagery"}
      style={{ height }}
    >
      {mapUnavailable ? (
        route && route.points.length > 0 ? (
          <svg
            viewBox={`0 0 640 ${height}`}
            role="img"
            className="h-full w-full"
          >
            <polyline
              points={fallbackPolyline}
              fill="none"
              stroke="#58768a"
              strokeWidth="5"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        ) : (
          <div className="h-full w-full" />
        )
      ) : null}
    </div>
  );
}
