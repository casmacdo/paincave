import { useTranslation } from "react-i18next";

import type { RoutePayload } from "@paincave/contracts";

export type VirtualRideHudView = "street" | "3d" | "classic";
export type VirtualRideHudFallback =
  | "offline"
  | "imagery_unavailable"
  | "coverage_gap"
  | null;

export interface VirtualRideHudProps {
  route?: RoutePayload | null;
  distanceM?: number | null;
  speedKph?: number | null;
  gradePct?: number | null;
  viewMode: VirtualRideHudView;
  fallbackReason?: VirtualRideHudFallback;
  onViewModeChange: (mode: VirtualRideHudView) => void;
}

function elevationPolyline(route: RoutePayload | null | undefined): string {
  if (!route || route.points.length === 0) return "";
  const elevations = route.points.map((point) => point.elevation_m);
  const minimum = Math.min(...elevations);
  const maximum = Math.max(...elevations);
  const span = Math.max(1, maximum - minimum);
  return route.points
    .map((point, index) => {
      const x = 8 + (index / Math.max(1, route.points.length - 1)) * 624;
      const y = 60 - ((point.elevation_m - minimum) / span) * 44;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}

function validNumber(value: number | null | undefined): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

export function VirtualRideHud({
  route,
  distanceM,
  speedKph,
  gradePct,
  viewMode,
  fallbackReason,
  onViewModeChange,
}: VirtualRideHudProps) {
  const { t, i18n } = useTranslation();
  const distance = validNumber(distanceM);
  const speed = validNumber(speedKph);
  const grade = validNumber(gradePct);
  const locale = i18n.resolvedLanguage ?? i18n.language;
  const numberFormat = new Intl.NumberFormat(locale, {
    minimumFractionDigits: 0,
    maximumFractionDigits: 1,
  });

  const fallbackKey =
    fallbackReason === "offline"
      ? "ride.virtual_offline"
      : fallbackReason === "imagery_unavailable"
        ? "ride.virtual_imagery_unavailable"
        : fallbackReason === "coverage_gap"
          ? "ride.virtual_coverage_gap"
          : null;

  return (
    <div
      className="pointer-events-none absolute inset-0 z-20 flex flex-col justify-between p-3"
      data-testid="virtual-ride-hud"
      data-distance-m={distance?.toFixed(2) ?? ""}
      data-speed-kph={speed?.toFixed(2) ?? ""}
      data-grade-pct={grade?.toFixed(2) ?? ""}
    >
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div
          className="pointer-events-auto pc-segmented bg-[var(--pc-card)]/95 shadow-sm"
          role="group"
          aria-label={t("ride.virtual_view")}
        >
          {([
            ["street", "ride.virtual_street"],
            ["3d", "ride.virtual_3d"],
            ["classic", "ride.virtual_classic"],
          ] as const).map(([mode, labelKey]) => (
            <button
              type="button"
              key={mode}
              aria-pressed={viewMode === mode}
              data-testid={`virtual-view-${mode}`}
              className={
                viewMode === mode ? "pc-segment-btn active" : "pc-segment-btn"
              }
              onClick={() => onViewModeChange(mode)}
            >
              {t(labelKey)}
            </button>
          ))}
        </div>

        <div className="flex items-center gap-2 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)]/95 px-3 py-1.5 text-[var(--pc-text)] shadow-sm">
          <span
            className="text-xs font-medium text-[var(--pc-text-muted)]"
            data-testid="virtual-grade-badge"
            data-grade-pct={grade?.toFixed(2) ?? ""}
          >
            {t("ride.virtual_grade")}
          </span>
          <strong className="text-base font-semibold tabular-nums">
            {grade === null ? "—" : `${numberFormat.format(grade)} %`}
          </strong>
        </div>
      </div>

      <div className="flex flex-wrap items-end justify-between gap-2">
        <div className="flex items-center gap-3 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)]/95 px-3 py-1.5 text-[var(--pc-text)] shadow-sm">
          <div>
            <p className="text-[11px] text-[var(--pc-text-muted)]">
              {t("ride.virtual_speed")}
            </p>
            <strong className="text-sm tabular-nums">
              {speed === null ? "—" : numberFormat.format(speed)} {t("ride.kph")}
            </strong>
          </div>
          {distance !== null ? (
            <div className="border-l border-[var(--pc-border)] pl-3">
              <p className="text-[11px] text-[var(--pc-text-muted)]">
                {t("ride.distance")}
              </p>
              <strong className="text-sm tabular-nums">
                {(distance / 1000).toFixed(2)} {t("ride.kilometers")}
              </strong>
            </div>
          ) : null}
        </div>

        <svg
          viewBox="0 0 640 68"
          role="img"
          aria-label={t("ride.route_elevation")}
          data-testid="virtual-elevation-profile"
          className="hidden h-14 w-56 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)]/95 shadow-sm sm:block"
        >
          {elevationPolyline(route) ? (
            <polyline
              points={elevationPolyline(route)}
              fill="none"
              stroke="var(--pc-accent)"
              strokeWidth="3.5"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          ) : null}
        </svg>

        {fallbackKey ? (
          <div
            className="max-w-xs rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)]/95 px-3 py-1.5 text-xs font-medium text-[var(--pc-ochre)] shadow-sm"
            role="status"
            data-testid={
              fallbackReason === "offline"
                ? "virtual-offline-notice"
                : "virtual-fallback-notice"
            }
          >
            {t(fallbackKey)}
          </div>
        ) : null}
      </div>
    </div>
  );
}
