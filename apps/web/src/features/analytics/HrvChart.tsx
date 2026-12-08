import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import uPlot from "uplot";

import type { HrvPoint } from "./analyticsTypes";
import { UPlotChart } from "./UPlotChart";

interface HrvBiometricsLike {
  biometrics?: readonly HrvPoint[] | null;
  data?: readonly HrvPoint[] | null;
  points?: readonly HrvPoint[] | null;
}

export interface HrvChartProps {
  points?: readonly HrvPoint[] | null;
  data?: readonly HrvPoint[] | null;
  biometrics?: readonly HrvPoint[] | null;
  initialBiometrics?: HrvBiometricsLike | null;
  testId?: string;
}

export function HrvChart({
  points,
  data,
  biometrics,
  initialBiometrics,
  testId = "hrv-chart",
}: HrvChartProps) {
  const { t } = useTranslation();
  const resolved = useMemo(() => {
    const source =
      points ??
      data ??
      biometrics ??
      initialBiometrics?.biometrics ??
      initialBiometrics?.data ??
      initialBiometrics?.points ??
      [];
    return [...source]
      .filter((point) => typeof point.hrv_rmssd_ms === "number")
      .sort((left, right) => left.day.localeCompare(right.day));
  }, [biometrics, data, initialBiometrics, points]);

  if (resolved.length === 0) {
    return (
      <p className="text-sm text-[var(--pc-muted)]" data-testid={testId}>
        {t("analytics.no_hrv")}
      </p>
    );
  }

  const timestamps = resolved.map((point, index) => {
    const parsed = Date.parse(`${point.day}T00:00:00Z`);
    return Number.isFinite(parsed) ? Math.floor(parsed / 1000) : index + 1;
  });

  // Continuous 7-point rolling trend line so mixed Polar/Garmin days stay connected.
  const trendValues = resolved.map((_, idx) => {
    const windowStart = Math.max(0, idx - 6);
    let sum = 0;
    let count = 0;
    for (let i = windowStart; i <= idx; i += 1) {
      const val = resolved[i]?.hrv_rmssd_ms;
      if (typeof val === "number" && Number.isFinite(val)) {
        sum += val;
        count += 1;
      }
    }
    return count > 0 ? Math.round((sum / count) * 10) / 10 : null;
  });

  const polarValues = resolved.map((point) =>
    point.source === "polar_h10" ? point.hrv_rmssd_ms ?? null : null,
  );
  const otherValues = resolved.map((point) =>
    point.source !== "polar_h10" ? point.hrv_rmssd_ms ?? null : null,
  );

  const plotData: uPlot.AlignedData = [
    timestamps,
    trendValues,
    polarValues,
    otherValues,
  ];

  const options: uPlot.Options = {
    width: 720,
    height: 240,
    padding: [12, 12, 0, 12],
    scales: {
      x: { time: true },
      y: { range: (_plot, _min, max) => [0, Math.max(max * 1.12, 80)] },
    },
    axes: [
      { stroke: "#8e8e93", grid: { stroke: "#e5e5ea", width: 1 } },
      { stroke: "#8e8e93", grid: { stroke: "#e5e5ea", width: 1 }, size: 52 },
    ],
    series: [
      {},
      {
        label: t("analytics.hrv_trend"),
        stroke: "#2f7657",
        fill: "rgba(47, 118, 87, 0.07)",
        width: 2.2,
      },
      {
        label: t("analytics.hrv_polar"),
        stroke: "#2f7657",
        fill: "#2f7657",
        paths: () => null,
        points: { show: true, size: 7, fill: "#2f7657" },
      },
      {
        label: t("analytics.hrv_other"),
        stroke: "#2c6478",
        fill: "#2c6478",
        paths: () => null,
        points: { show: true, size: 6, fill: "#2c6478" },
      },
    ],
  };

  return (
    <div data-testid={testId}>
      <div className="mb-2 flex flex-wrap gap-2 text-xs text-[var(--pc-muted)]">
        <span className="pc-pill flex items-center gap-1.5">
          <span className="h-2 w-2 rounded-full bg-[#2f7657]" />
          {t("analytics.hrv_polar")}
        </span>
        <span className="pc-pill flex items-center gap-1.5">
          <span className="h-2 w-2 rounded-full bg-[#2c6478]" />
          {t("analytics.hrv_other")}
        </span>
      </div>
      <UPlotChart
        data={plotData}
        options={options}
        ariaLabel={t("analytics.hrv")}
        resetKey={`hrv:${resolved.map((point) => point.day).join(",")}`}
        height={240}
      />
    </div>
  );
}
