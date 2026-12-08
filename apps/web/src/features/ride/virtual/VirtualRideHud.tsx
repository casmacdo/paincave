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

function elevationPolyline(
  route: RoutePayload | null | undefined,
): string {
  if (!route || route.points.length === 0) return "";
  const elevations = route.points.map((point) => point.elevation_m);
  const minimum = Math.min(...elevations);
  const maximum = Math.max(...elevations);
  const span = Math.max(1, maximum - minimum);
  return route.points
    .map((point, index) => {
      const x = 8 + (index / Math.max(1, route.points.length - 1)) * 624;
      const y = 64 - ((point.elevation_m - minimum) / span) * 48;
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
      className="pointer-events-none absolute inset-0 z-20"
      data-testid="virtual-ride-hud"
      data-distance-m={distance?.toFixed(2) ?? ""}
      data-speed-kph={speed?.toFixed(2) ?? ""}
      data-grade-pct={grade?.toFixed(2) ?? ""}
    >
      <div
        className="pointer-events-auto absolute left-3 top-3 flex max-w-[calc(100%-1.5rem)] rounded-xl border border-white/20 bg-slate-950/65 p-1 shadow-lg backdrop-blur-md"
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
              viewMode === mode
                ? "min-h-11 rounded-lg bg-white px-3 text-sm font-semibold text-slate-950"
                : "min-h-11 rounded-lg px-3 text-sm font-semibold text-white"
            }
            onClick={() => onViewModeChange(mode)}
          >
            {t(labelKey)}
          </button>
        ))}
      </div>

      <div className="absolute right-3 top-3 grid gap-2 rounded-xl border border-white/20 bg-slate-950/65 p-3 text-right text-white shadow-lg backdrop-blur-md">
        <p
          className="text-xs uppercase tracking-wide text-white/70"
          data-testid="virtual-grade-badge"
          data-grade-pct={grade?.toFixed(2) ?? ""}
        >
          {t("ride.virtual_grade")}
        </p>
        <strong className="text-xl tabular-nums">
          {grade === null ? "—" : `${numberFormat.format(grade)} %`}
        </strong>
      </div>

      <div className="absolute bottom-3 left-3 rounded-xl border border-white/20 bg-slate-950/65 px-3 py-2 text-white shadow-lg backdrop-blur-md">
        <p className="text-xs text-white/70">{t("ride.virtual_speed")}</p>
        <strong className="tabular-nums">
          {speed === null ? "—" : numberFormat.format(speed)}{" "}
          {t("ride.kph")}
        </strong>
      </div>

      {fallbackKey ? (
        <div
          className="absolute bottom-3 right-3 max-w-[18rem] rounded-xl border border-amber-300/40 bg-amber-950/75 px-3 py-2 text-sm text-amber-50 shadow-lg backdrop-blur-md"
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

      <svg
        viewBox="0 0 640 72"
        role="img"
        aria-label={t("ride.route_elevation")}
        data-testid="virtual-elevation-profile"
        className="pointer-events-none absolute bottom-14 left-1/2 w-[min(28rem,calc(100%-14rem))] -translate-x-1/2 rounded-lg border border-white/20 bg-slate-950/55 text-white shadow-lg backdrop-blur-md"
        style={{ height: 72 }}
      >
        {elevationPolyline(route) ? (
          <polyline
            points={elevationPolyline(route)}
            fill="none"
            stroke="#d5e7c7"
            strokeWidth="4"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        ) : null}
        {distance !== null ? (
          <text
            x="16"
            y="16"
            fill="#ffffff"
            fontSize="12"
            fontFamily="system-ui"
          >
            {(distance / 1000).toFixed(2)} {t("ride.kilometers")}
          </text>
        ) : null}
      </svg>
    </div>
  );
}
