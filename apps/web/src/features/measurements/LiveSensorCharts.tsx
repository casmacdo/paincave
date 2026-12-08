import { useState } from "react";
import { useTranslation } from "react-i18next";

import type { LiveStreamStatusLike } from "./polarHrv";

function LiveLineChart({
  values,
  title,
  unit,
  color,
  height = 120,
}: {
  values: number[];
  title: string;
  unit: string;
  color: string;
  height?: number;
}) {
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const visible =
    values.length > 2600 ? values.slice(values.length - 2600) : values;

  if (visible.length === 0) {
    return (
      <div className="pc-card">
        <div className="flex items-center justify-between">
          <strong className="text-sm font-semibold text-[var(--pc-text)]">
            {title}
          </strong>
          <span className="text-xs text-[var(--pc-muted)]">{unit}</span>
        </div>
        <p className="mt-6 text-center text-xs text-[var(--pc-muted)]">—</p>
      </div>
    );
  }

  let min = visible[0] ?? 0;
  let max = visible[0] ?? 0;
  for (const item of visible) {
    if (item < min) min = item;
    if (item > max) max = item;
  }
  const span = Math.max(max - min, 1);
  const width = 480;
  const padX = 12;
  const padY = 12;
  const innerW = width - padX * 2;
  const innerH = height - padY * 2;

  const points = visible
    .map((value, index) => {
      const x =
        visible.length === 1
          ? padX + innerW
          : padX + (index / (visible.length - 1)) * innerW;
      const y = padY + innerH - ((value - min) / span) * innerH;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");

  const activeVal =
    hoverIdx !== null && visible[hoverIdx] !== undefined
      ? visible[hoverIdx]
      : visible[visible.length - 1];

  return (
    <div className="pc-card">
      <div className="mb-2 flex items-center justify-between gap-2">
        <strong className="text-sm font-semibold text-[var(--pc-text)]">
          {title}
        </strong>
        <span className="text-xs tabular-nums text-[var(--pc-muted)]">
          {Math.round(min)}–{Math.round(max)} {unit} ·{" "}
          <strong className="text-[var(--pc-text)]">
            {activeVal !== undefined ? Math.round(activeVal) : "—"} {unit}
          </strong>
        </span>
      </div>
      <div className="overflow-hidden rounded-xl border border-[var(--pc-border)] bg-[var(--pc-chart-bg)]">
        <svg
          viewBox={`0 0 ${width} ${height}`}
          role="img"
          aria-label={title}
          className="block w-full"
          style={{ height }}
          onMouseLeave={() => setHoverIdx(null)}
          onMouseMove={(event) => {
            const rect = event.currentTarget.getBoundingClientRect();
            if (rect.width <= 0) return;
            const rel = Math.max(
              0,
              Math.min(1, (event.clientX - rect.left) / rect.width),
            );
            setHoverIdx(Math.round(rel * (visible.length - 1)));
          }}
        >
          {[0.25, 0.5, 0.75].map((ratio) => (
            <line
              key={ratio}
              x1={padX}
              x2={width - padX}
              y1={padY + innerH * ratio}
              y2={padY + innerH * ratio}
              stroke="var(--pc-chart-grid)"
              strokeWidth="1"
            />
          ))}
          <polyline
            fill="none"
            stroke={color}
            strokeWidth="1.8"
            strokeLinejoin="round"
            points={points}
          />
        </svg>
      </div>
    </div>
  );
}

export function LiveSensorCharts({ live }: { live: LiveStreamStatusLike }) {
  const { t } = useTranslation();
  const accSamples = live.recent_acc ?? [];
  const accX = accSamples
    .map((s) => s.x_mg)
    .filter((v): v is number => typeof v === "number");
  const accY = accSamples
    .map((s) => s.y_mg)
    .filter((v): v is number => typeof v === "number");
  const accZ = accSamples
    .map((s) => s.z_mg)
    .filter((v): v is number => typeof v === "number");

  return (
    <div className="mt-4 grid gap-4">
      <div className="grid gap-4 md:grid-cols-2">
        <LiveLineChart
          values={live.recent_hr_bpm ?? []}
          title={t("measurements.hr_chart")}
          unit="bpm"
          color="#a63d3d"
        />
        <LiveLineChart
          values={live.recent_rr_ms ?? []}
          title={t("measurements.rr_chart")}
          unit="ms"
          color="#2c6478"
        />
      </div>

      <LiveLineChart
        values={live.recent_ecg_uv ?? []}
        title={t("measurements.ecg_chart")}
        unit="µV"
        color="#2f7657"
        height={150}
      />

      <div className="grid gap-4 md:grid-cols-3">
        <LiveLineChart
          values={accX}
          title={`${t("measurements.acc_chart")} X`}
          unit="mg"
          color="#2f7657"
          height={100}
        />
        <LiveLineChart
          values={accY}
          title={`${t("measurements.acc_chart")} Y`}
          unit="mg"
          color="#2c6478"
          height={100}
        />
        <LiveLineChart
          values={accZ}
          title={`${t("measurements.acc_chart")} Z`}
          unit="mg"
          color="#745184"
          height={100}
        />
      </div>
    </div>
  );
}
