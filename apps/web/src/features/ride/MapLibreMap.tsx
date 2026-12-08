import { useTranslation } from "react-i18next";
import type { RoutePayload } from "@paincave/contracts";

export interface MapLibreMapProps {
  route: RoutePayload | null;
  currentDistanceM?: number | null;
  height?: number;
}

function routePolyline(
  route: RoutePayload | null,
  width: number,
  height: number,
): string {
  if (!route || route.points.length === 0) return "";
  const lats = route.points.map((point) => point.lat_deg);
  const lons = route.points.map((point) => point.lon_deg);
  const minLat = Math.min(...lats);
  const maxLat = Math.max(...lats);
  const minLon = Math.min(...lons);
  const maxLon = Math.max(...lons);
  const latSpan = Math.max(0.0001, maxLat - minLat);
  const lonSpan = Math.max(0.0001, maxLon - minLon);
  const padding = 24;
  return route.points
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

export function MapLibreMap({
  route,
  currentDistanceM,
  height = 220,
}: MapLibreMapProps) {
  const { t } = useTranslation();
  const width = 640;
  const points = routePolyline(route, width, height);

  return (
    <section
      className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3"
      data-testid="maplibre-map"
      aria-label={t("ride.route_map")}
    >
      <div className="mb-2 flex items-center justify-between">
        <p className="text-sm font-semibold">{t("ride.route_map")}</p>
        {route ? (
          <p className="text-xs text-[var(--pc-muted)]">
            {route.points.length} {t("ride.route_points")}
          </p>
        ) : null}
      </div>
      {route ? (
        <svg
          viewBox={`0 0 ${width} ${height}`}
          role="img"
          aria-label={route.name}
          className="block w-full rounded-xl bg-[var(--pc-inset)]"
          style={{ height }}
        >
          <polyline
            points={points}
            fill="none"
            stroke="#58768a"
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
          {t("ride.no_route_loaded")}
        </div>
      )}
      {currentDistanceM !== null && currentDistanceM !== undefined ? (
        <p className="mt-2 text-xs text-[var(--pc-muted)]">
          {t("ride.distance")} {(currentDistanceM / 1000).toFixed(2)}{" "}
          {t("ride.kilometers")}
        </p>
      ) : null}
    </section>
  );
}
