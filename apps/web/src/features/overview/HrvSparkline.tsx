import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import i18next from "../../lib/i18n";
import type { BiometricsDay } from "./overviewApi";

export interface HrvSparklineProps {
  biometrics: readonly BiometricsDay[];
  baselineAvg?: number | null;
}

function formatDayShort(day: string): string {
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (!parts) return day;
  const date = new Date(
    Number(parts[1]),
    Number(parts[2]) - 1,
    Number(parts[3]),
    12,
  );
  return new Intl.DateTimeFormat(
    i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA",
    { month: "short", day: "numeric" },
  ).format(date);
}

export function HrvSparkline({ biometrics, baselineAvg }: HrvSparklineProps) {
  const { t } = useTranslation();
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);

  const points = useMemo(() => {
    const recent = biometrics
      .filter(
        (row) =>
          typeof row.hrv_rmssd_ms === "number" &&
          Number.isFinite(row.hrv_rmssd_ms),
      )
      .slice(-14);
    return recent.map((row) => ({
      day: row.day,
      hrv: row.hrv_rmssd_ms as number,
    }));
  }, [biometrics]);

  if (points.length < 2) {
    return null;
  }

  const width = 400;
  const height = 84;
  const padX = 12;
  const padY = 12;
  const innerW = width - padX * 2;
  const innerH = height - padY * 2;

  const values = points.map((p) => p.hrv);
  if (typeof baselineAvg === "number" && Number.isFinite(baselineAvg)) {
    values.push(baselineAvg);
  }
  const minVal = Math.max(0, Math.min(...values) - 5);
  const maxVal = Math.max(minVal + 10, Math.max(...values) + 5);

  const xOf = (idx: number) =>
    padX + (points.length === 1 ? innerW / 2 : (idx / (points.length - 1)) * innerW);
  const yOf = (val: number) =>
    padY + innerH - ((val - minVal) / (maxVal - minVal)) * innerH;

  const linePath = points
    .map((p, idx) => `${idx === 0 ? "M" : "L"}${xOf(idx).toFixed(1)},${yOf(p.hrv).toFixed(1)}`)
    .join(" ");

  const areaPath = `${linePath} L${xOf(points.length - 1).toFixed(1)},${(padY + innerH).toFixed(1)} L${xOf(0).toFixed(1)},${(padY + innerH).toFixed(1)} Z`;

  const baselineY =
    typeof baselineAvg === "number" && Number.isFinite(baselineAvg)
      ? yOf(baselineAvg)
      : null;

  const activePoint =
    hoverIdx !== null && points[hoverIdx] ? points[hoverIdx] : null;

  return (
    <div className="mt-3">
      <div className="overflow-hidden rounded-xl border border-[var(--pc-border)] bg-[var(--pc-chart-bg)]">
        <svg
          viewBox={`0 0 ${width} ${height}`}
          className="block h-[84px] w-full"
          role="img"
          aria-label={t("overview.readiness.hrv_trend_label")}
          onMouseLeave={() => setHoverIdx(null)}
          onMouseMove={(event) => {
            const rect = event.currentTarget.getBoundingClientRect();
            if (rect.width <= 0) return;
            const rel = Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width));
            const idx = Math.round(rel * (points.length - 1));
            setHoverIdx(idx);
          }}
        >
          {baselineY !== null ? (
            <line
              x1={padX}
              x2={width - padX}
              y1={baselineY}
              y2={baselineY}
              stroke="var(--pc-ochre)"
              strokeOpacity="0.6"
              strokeWidth="1.2"
              strokeDasharray="4 4"
            />
          ) : null}
          <path d={areaPath} fill="var(--pc-accent)" fillOpacity="0.1" />
          <path
            d={linePath}
            fill="none"
            stroke="var(--pc-accent)"
            strokeWidth="2"
            strokeLinejoin="round"
            strokeLinecap="round"
          />
          {points.map((p, idx) => (
            <circle
              key={p.day}
              cx={xOf(idx)}
              cy={yOf(p.hrv)}
              r={hoverIdx === idx ? 4 : 2.2}
              fill={hoverIdx === idx ? "var(--pc-accent)" : "var(--pc-card)"}
              stroke="var(--pc-accent)"
              strokeWidth="1.5"
            />
          ))}
          {hoverIdx !== null && points[hoverIdx] ? (
            <line
              x1={xOf(hoverIdx)}
              x2={xOf(hoverIdx)}
              y1={padY}
              y2={padY + innerH}
              stroke="var(--pc-text)"
              strokeOpacity="0.25"
              strokeWidth="1"
            />
          ) : null}
        </svg>
      </div>
      <div className="pc-hover-bar mt-1.5">
        {activePoint ? (
          <span className="font-medium text-[var(--pc-text)]">
            {formatDayShort(activePoint.day)} · {Math.round(activePoint.hrv)} ms
            {typeof baselineAvg === "number" && Number.isFinite(baselineAvg)
              ? ` (${t("overview.readiness.baseline_short")} ${Math.round(baselineAvg)} ms)`
              : ""}
          </span>
        ) : (
          <span>{t("overview.readiness.hrv_14d_hint")}</span>
        )}
      </div>
    </div>
  );
}
