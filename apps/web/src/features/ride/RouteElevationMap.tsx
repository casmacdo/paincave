import { useTranslation } from "react-i18next";
import type { RoutePayload } from "@paincave/contracts";

export interface RouteElevationMapProps {
  route: RoutePayload | null;
  riderDistanceM?: number | null;
  height?: number;
}

export function RouteElevationMap({
  route,
  riderDistanceM,
  height = 160,
}: RouteElevationMapProps) {
  const { t } = useTranslation();
  if (!route || route.points.length === 0) {
    return (
      <section
        className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3"
        data-testid="route-elevation-map"
        aria-label={t("ride.route_elevation")}
      >
        <p className="text-sm text-[var(--pc-muted)]">
          {t("ride.no_route_loaded")}
        </p>
      </section>
    );
  }

  const elevations = route.points.map((point) => point.elevation_m);
  const minElevation = Math.min(...elevations);
  const maxElevation = Math.max(...elevations);
  const elevationSpan = Math.max(1, maxElevation - minElevation);
  const width = 640;
  const padding = 20;
  const points = route.points
    .map((point, index) => {
      const x =
        padding +
        (index / Math.max(1, route.points.length - 1)) *
          (width - padding * 2);
      const y =
        height -
        padding -
        ((point.elevation_m - minElevation) / elevationSpan) *
          (height - padding * 2);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");

  return (
    <section
      className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3"
      data-testid="route-elevation-map"
      aria-label={t("ride.route_elevation")}
    >
      <div className="mb-2 flex items-center justify-between">
        <p className="text-sm font-semibold">{t("ride.route_elevation")}</p>
        {riderDistanceM !== null && riderDistanceM !== undefined ? (
          <p className="text-xs text-[var(--pc-muted)]">
            {(riderDistanceM / 1000).toFixed(2)} {t("ride.kilometers")}
          </p>
        ) : null}
      </div>
      <svg
        viewBox={`0 0 ${width} ${height}`}
        role="img"
        aria-label={t("ride.route_elevation")}
        className="block w-full rounded-xl bg-[var(--pc-inset)]"
        style={{ height }}
      >
        <polyline
          points={points}
          fill="none"
          stroke="#55705a"
          strokeWidth="4"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
      </svg>
    </section>
  );
}
