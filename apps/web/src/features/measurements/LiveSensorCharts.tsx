import { useTranslation } from "react-i18next";

import type { LiveStreamStatusLike } from "./polarHrv";

function LiveLineChart({
  values,
  title,
  unit,
  color,
}: {
  values: number[];
  title: string;
  unit: string;
  color: string;
}) {
  const visible =
    values.length > 2600 ? values.slice(values.length - 2600) : values;
  if (visible.length === 0) {
    return (
      <div className="rounded-xl border border-[var(--pc-border)] p-3">
        <strong className="text-sm">{title}</strong>
        <p className="mt-2 text-xs text-[var(--pc-muted)]">--</p>
      </div>
    );
  }
  const min = visible.reduce(
    (value, item) => Math.min(value, item),
    visible[0] ?? 0,
  );
  const max = visible.reduce(
    (value, item) => Math.max(value, item),
    visible[0] ?? 0,
  );
  const span = Math.max(max - min, 1);
  const points = visible
    .map((value, index) => {
      const x =
        visible.length === 1
          ? 360
          : 20 + (index / (visible.length - 1)) * 340;
      const y = 100 - ((value - min) / span) * 80;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  return (
    <div className="rounded-xl border border-[var(--pc-border)] p-3">
      <div className="mb-2 flex items-center justify-between">
        <strong className="text-sm">{title}</strong>
        <span className="text-xs text-[var(--pc-muted)]">{unit}</span>
      </div>
      <svg
        viewBox="0 0 360 110"
        role="img"
        aria-label={title}
        className="h-28 w-full"
      >
        <polyline
          fill="none"
          stroke={color}
          strokeWidth="2"
          points={points}
        />
      </svg>
    </div>
  );
}

export function LiveSensorCharts({
  live,
}: {
  live: LiveStreamStatusLike;
}) {
  const { t } = useTranslation();
  const accValues = (live.recent_acc ?? [])
    .map((sample) => sample.z_mg)
    .filter((value): value is number => typeof value === "number");
  return (
    <div className="mt-4 grid gap-3 md:grid-cols-2">
      <LiveLineChart
        values={live.recent_hr_bpm ?? []}
        title={t("measurements.hr_chart")}
        unit="bpm"
        color="#a75f4f"
      />
      <LiveLineChart
        values={live.recent_rr_ms ?? []}
        title={t("measurements.rr_chart")}
        unit="ms"
        color="#58768a"
      />
      <LiveLineChart
        values={live.recent_ecg_uv ?? []}
        title={t("measurements.ecg_chart")}
        unit="uV"
        color="#55705a"
      />
      <LiveLineChart
        values={accValues}
        title={t("measurements.acc_chart")}
        unit="mg"
        color="#7c6c82"
      />
    </div>
  );
}
