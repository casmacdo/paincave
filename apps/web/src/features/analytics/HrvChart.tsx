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
  }, [
    biometrics,
    data,
    initialBiometrics,
    points,
  ]);

  if (resolved.length === 0) {
    return (
      <p className="text-sm text-[var(--pc-muted)]" data-testid={testId}>
        {t("analytics.no_hrv")}
      </p>
    );
  }

  const timestamps = resolved.map((point, index) => {
    const parsed = Date.parse(`${point.day}T00:00:00Z`);
    return Number.isFinite(parsed)
      ? Math.floor(parsed / 1000)
      : index + 1;
  });
  const polarValues = resolved.map((point) =>
    point.source === "polar_h10" ? point.hrv_rmssd_ms ?? null : null,
  );
  const otherValues = resolved.map((point) =>
    point.source !== "polar_h10" ? point.hrv_rmssd_ms ?? null : null,
  );
  const plotData: uPlot.AlignedData = [
    timestamps,
    polarValues,
    otherValues,
  ];
  const options: uPlot.Options = {
    width: 720,
    height: 240,
    padding: [12, 12, 0, 12],
    scales: {
      x: { time: true },
      y: { range: (_plot, min, max) => [0, Math.max(max, 100)] },
    },
    axes: [
      { stroke: "#6f7468", grid: { stroke: "#ddd5c5" } },
      {
        stroke: "#6f7468",
        grid: { stroke: "#ddd5c5" },
        size: 56,
      },
    ],
    series: [
      {},
      { label: t("analytics.hrv_polar"), stroke: "#55705a", width: 2 },
      { label: t("analytics.hrv_other"), stroke: "#58768a", width: 2 },
    ],
  };

  return (
    <div data-testid={testId}>
      <div className="mb-2 flex flex-wrap gap-2 text-xs">
        <span className="rounded-full bg-[var(--pc-inset)] px-3 py-1">
          {t("analytics.hrv_polar")}
        </span>
        <span className="rounded-full bg-[var(--pc-inset)] px-3 py-1">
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
