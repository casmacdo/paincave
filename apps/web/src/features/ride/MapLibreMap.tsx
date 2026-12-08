import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import "maplibre-gl/dist/maplibre-gl.css";

import type { RoutePayload } from "@paincave/contracts";
import { routePositionAtDistance } from "./virtual/MapLibre3DFollow";

export interface MapLibreMapProps {
  route: RoutePayload | null;
  currentDistanceM?: number | null;
  hoverDistanceM?: number | null;
  height?: number;
}

const OPENFREEMAP_STYLE = "https://tiles.openfreemap.org/styles/bright";

export function MapLibreMap({
  route,
  currentDistanceM = null,
  hoverDistanceM = null,
  height = 240,
}: MapLibreMapProps) {
  const { t } = useTranslation();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mapRef = useRef<import("maplibre-gl").Map | null>(null);
  const [mapReady, setMapReady] = useState(false);
  const [fallbackSvg, setFallbackSvg] = useState(false);

  const riderPos = useMemo(
    () =>
      route && typeof currentDistanceM === "number" && Number.isFinite(currentDistanceM)
        ? routePositionAtDistance(route, currentDistanceM)
        : null,
    [route, currentDistanceM],
  );

  const hoverPos = useMemo(
    () =>
      route && typeof hoverDistanceM === "number" && Number.isFinite(hoverDistanceM)
        ? routePositionAtDistance(route, hoverDistanceM)
        : null,
    [route, hoverDistanceM],
  );

  useEffect(() => {
    let disposed = false;
    let map: import("maplibre-gl").Map | null = null;
    setMapReady(false);
    setFallbackSvg(false);

    if (!route || route.points.length < 2) {
      setFallbackSvg(true);
      return undefined;
    }
    const isOffline =
      typeof navigator !== "undefined" && navigator.onLine === false;
    if (isOffline) {
      setFallbackSvg(true);
      return undefined;
    }

    void import("maplibre-gl")
      .then((maplibre) => {
        if (disposed || !containerRef.current) return;
        try {
          const coords: Array<[number, number]> = route.points.map((pt) => [
            pt.lon_deg,
            pt.lat_deg,
          ]);
          const instance = new maplibre.Map({
            container: containerRef.current,
            style: OPENFREEMAP_STYLE,
            center: coords[0] ?? [0, 0],
            zoom: 13,
            interactive: true,
          });
          instance.addControl(
            new maplibre.NavigationControl({ showCompass: false }),
            "top-right",
          );
          map = instance;
          mapRef.current = instance;

          instance.on("load", () => {
            if (disposed) return;
            try {
              instance.addSource("paincave-route", {
                type: "geojson",
                data: {
                  type: "Feature",
                  properties: {},
                  geometry: { type: "LineString", coordinates: coords },
                },
              });
              instance.addLayer({
                id: "paincave-route-line",
                type: "line",
                source: "paincave-route",
                paint: {
                  "line-color": "#387556",
                  "line-width": 4,
                },
              });
              instance.addSource("paincave-rider", {
                type: "geojson",
                data: { type: "FeatureCollection", features: [] },
              });
              instance.addLayer({
                id: "paincave-rider-halo",
                type: "circle",
                source: "paincave-rider",
                paint: {
                  "circle-radius": 10,
                  "circle-color": "rgba(47, 118, 87, 0.25)",
                },
              });
              instance.addLayer({
                id: "paincave-rider-dot",
                type: "circle",
                source: "paincave-rider",
                paint: {
                  "circle-radius": 5,
                  "circle-color": "#2f7657",
                  "circle-stroke-color": "#ffffff",
                  "circle-stroke-width": 2,
                },
              });
              instance.addSource("paincave-hover", {
                type: "geojson",
                data: { type: "FeatureCollection", features: [] },
              });
              instance.addLayer({
                id: "paincave-hover-dot",
                type: "circle",
                source: "paincave-hover",
                paint: {
                  "circle-radius": 5,
                  "circle-color": "#d4502a",
                  "circle-stroke-color": "#ffffff",
                  "circle-stroke-width": 2,
                },
              });

              const lons = coords.map((c) => c[0]);
              const lats = coords.map((c) => c[1]);
              instance.fitBounds(
                [
                  [Math.min(...lons), Math.min(...lats)],
                  [Math.max(...lons), Math.max(...lats)],
                ],
                { padding: 28, duration: 0 },
              );
              setMapReady(true);
            } catch {
              setFallbackSvg(true);
            }
          });
          instance.on("error", () => {
            if (!disposed) setFallbackSvg(true);
          });
        } catch {
          if (!disposed) setFallbackSvg(true);
        }
      })
      .catch(() => {
        if (!disposed) setFallbackSvg(true);
      });

    return () => {
      disposed = true;
      mapRef.current = null;
      map?.remove();
    };
  }, [route]);

  useEffect(() => {
    if (!mapReady) return;
    const map = mapRef.current;
    if (!map) return;
    const riderSource = map.getSource("paincave-rider") as
      | import("maplibre-gl").GeoJSONSource
      | undefined;
    riderSource?.setData(
      riderPos
        ? {
            type: "FeatureCollection",
            features: [
              {
                type: "Feature",
                properties: {},
                geometry: {
                  type: "Point",
                  coordinates: [riderPos.lonDeg, riderPos.latDeg],
                },
              },
            ],
          }
        : { type: "FeatureCollection", features: [] },
    );
    const hoverSource = map.getSource("paincave-hover") as
      | import("maplibre-gl").GeoJSONSource
      | undefined;
    hoverSource?.setData(
      hoverPos
        ? {
            type: "FeatureCollection",
            features: [
              {
                type: "Feature",
                properties: {},
                geometry: {
                  type: "Point",
                  coordinates: [hoverPos.lonDeg, hoverPos.latDeg],
                },
              },
            ],
          }
        : { type: "FeatureCollection", features: [] },
    );
  }, [mapReady, riderPos, hoverPos]);

  const svgProjection = useMemo(() => {
    if (!route || route.points.length < 2) return null;
    const lats = route.points.map((pt) => pt.lat_deg);
    const lons = route.points.map((pt) => pt.lon_deg);
    const minLat = Math.min(...lats);
    const maxLat = Math.max(...lats);
    const minLon = Math.min(...lons);
    const maxLon = Math.max(...lons);
    const midLat = ((minLat + maxLat) / 2) * (Math.PI / 180);
    const cosLat = Math.max(0.2, Math.cos(midLat));
    const spanX = Math.max(0.0001, (maxLon - minLon) * cosLat);
    const spanY = Math.max(0.0001, maxLat - minLat);
    const w = 480;
    const h = Math.max(140, height);
    const pad = 20;
    const scale = Math.min((w - pad * 2) / spanX, (h - pad * 2) / spanY);
    const project = (lat: number, lon: number): [number, number] => [
      pad + (lon - minLon) * cosLat * scale + (w - pad * 2 - spanX * scale) / 2,
      h - pad - (lat - minLat) * scale - (h - pad * 2 - spanY * scale) / 2,
    ];
    const points = route.points
      .map((pt) => {
        const [x, y] = project(pt.lat_deg, pt.lon_deg);
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
    const riderPt = riderPos ? project(riderPos.latDeg, riderPos.lonDeg) : null;
    const hoverPt = hoverPos ? project(hoverPos.latDeg, hoverPos.lonDeg) : null;
    return { w, h, points, riderPt, hoverPt };
  }, [route, height, riderPos, hoverPos]);

  if (!route) return null;

  return (
    <section
      className="pc-card overflow-hidden p-0"
      data-testid="maplibre-map"
      aria-label={t("ride.route_map")}
    >
      <div className="relative w-full" style={{ height }}>
        <div
          ref={containerRef}
          className={fallbackSvg ? "hidden" : "h-full w-full"}
        />
        {fallbackSvg && svgProjection ? (
          <svg
            viewBox={`0 0 ${svgProjection.w} ${svgProjection.h}`}
            className="h-full w-full bg-[var(--pc-chart-bg)]"
            role="img"
            aria-label={route.name}
          >
            <polyline
              points={svgProjection.points}
              fill="none"
              stroke="#387556"
              strokeWidth="4"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
            {svgProjection.hoverPt ? (
              <circle
                cx={svgProjection.hoverPt[0]}
                cy={svgProjection.hoverPt[1]}
                r="5"
                fill="#d4502a"
                stroke="#ffffff"
                strokeWidth="2"
              />
            ) : null}
            {svgProjection.riderPt ? (
              <circle
                cx={svgProjection.riderPt[0]}
                cy={svgProjection.riderPt[1]}
                r="6"
                fill="#2f7657"
                stroke="#ffffff"
                strokeWidth="2"
              />
            ) : null}
          </svg>
        ) : null}
      </div>
    </section>
  );
}
