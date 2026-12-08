import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import "maplibre-gl/dist/maplibre-gl.css";

import type { RoutePoint } from "./routesApi";

export interface RoutePreviewProps {
  name: string;
  points: RoutePoint[];
  height?: number;
}

function fallbackPolyline(points: RoutePoint[], width: number, height: number): string {
  if (points.length === 0) return "";
  const lats = points.map((point) => point.lat_deg);
  const lons = points.map((point) => point.lon_deg);
  const minLat = Math.min(...lats);
  const maxLat = Math.max(...lats);
  const minLon = Math.min(...lons);
  const maxLon = Math.max(...lons);
  const latSpan = Math.max(0.0001, maxLat - minLat);
  const lonSpan = Math.max(0.0001, maxLon - minLon);
  const padding = 24;
  return points
    .map((point) => {
      const x =
        padding +
        ((point.lon_deg - minLon) / lonSpan) * (width - padding * 2);
      const y =
        height -
        padding -
        ((point.lat_deg - minLat) / latSpan) * (height - padding * 2);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}

export function RoutePreview({
  name,
  points,
  height = 220,
}: RoutePreviewProps) {
  const { t } = useTranslation();
  const containerRef = useRef<HTMLDivElement>(null);
  const [mapUnavailable, setMapUnavailable] = useState(false);
  const [mapReady, setMapReady] = useState(false);
  const polyline = useMemo(
    () => fallbackPolyline(points, 640, height),
    [height, points],
  );

  useEffect(() => {
    let disposed = false;
    let map: import("maplibre-gl").Map | null = null;

    setMapUnavailable(false);
    setMapReady(false);
    if (points.length < 2) {
      setMapUnavailable(true);
      return;
    }
    void import("maplibre-gl")
      .then((module) => {
        if (disposed || !containerRef.current) return;
        try {
          const instance = new module.Map({
            container: containerRef.current,
            style: "https://demotiles.maplibre.org/style.json",
            center: [
              points[Math.floor(points.length / 2)]?.lon_deg ?? 0,
              points[Math.floor(points.length / 2)]?.lat_deg ?? 0,
            ],
            zoom: 10,
            interactive: false,
            attributionControl: false,
          });
          map = instance;
          instance.on("load", () => {
            if (disposed) return;
            const coordinates = points.map(
              (point) => [point.lon_deg, point.lat_deg] as [number, number],
            );
            const lons = coordinates.map((coordinate) => coordinate[0]);
            const lats = coordinates.map((coordinate) => coordinate[1]);
            instance.fitBounds(
              [Math.min(...lons), Math.min(...lats), Math.max(...lons), Math.max(...lats)],
              { padding: 24, animate: false },
            );
            instance.addSource("route-preview", {
              type: "geojson",
              data: {
                type: "Feature",
                properties: {},
                geometry: { type: "LineString", coordinates },
              },
            });
            instance.addLayer({
              id: "route-preview-line",
              type: "line",
              source: "route-preview",
              paint: { "line-color": "#55705a", "line-width": 5 },
            });
            setMapReady(true);
          });
          instance.on("error", () => {
            if (!disposed) setMapUnavailable(true);
          });
        } catch {
          setMapUnavailable(true);
        }
      })
      .catch(() => {
        if (!disposed) setMapUnavailable(true);
      });
    return () => {
      disposed = true;
      map?.remove();
    };
  }, [points]);

  if (points.length === 0 || mapUnavailable) {
    return (
      <section
        className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3"
        data-testid="route-preview"
      >
        <p className="mb-2 text-sm font-semibold">{t("routes.preview")}</p>
        {points.length > 0 ? (
          <svg
            viewBox={`0 0 640 ${height}`}
            role="img"
            aria-label={name}
            className="block w-full rounded-xl bg-[var(--pc-inset)]"
            style={{ height }}
          >
            <polyline
              points={polyline}
              fill="none"
              stroke="#55705a"
              strokeWidth="5"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
        ) : (
          <div
            className="grid place-items-center rounded-xl bg-[var(--pc-inset)] text-sm text-[var(--pc-muted)]"
            style={{ height }}
          >
            {t("routes.preview_unavailable")}
          </div>
        )}
        {points.length > 0 ? (
          <p className="mt-2 text-xs text-[var(--pc-muted)]">
            {t("routes.preview_fallback")}
          </p>
        ) : null}
      </section>
    );
  }

  return (
    <section
      className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3"
      data-testid="route-preview"
    >
      <p className="mb-2 text-sm font-semibold">{t("routes.preview")}</p>
      <div
        ref={containerRef}
        role="img"
        aria-label={name}
        className="w-full rounded-xl bg-[var(--pc-inset)]"
        style={{ height }}
        data-map-ready={mapReady ? "true" : "false"}
      />
    </section>
  );
}
