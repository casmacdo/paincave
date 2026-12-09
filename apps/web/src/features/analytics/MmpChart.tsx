import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import uPlot from "uplot";

import type { MmpPoint } from "./analyticsTypes";
import { buildUnionMmpData, formatMmpDuration } from "./chartHelpers";
import { UPlotChart } from "./UPlotChart";

interface MmpFitnessLike {
  mmp_42d?: readonly MmpPoint[] | null;
  mmp_90d?: readonly MmpPoint[] | null;
  mmp42d?: readonly MmpPoint[] | null;
  mmp90d?: readonly MmpPoint[] | null;
}

export interface MmpChartProps {
  mmp42d?: readonly MmpPoint[] | null;
  mmp90d?: readonly MmpPoint[] | null;
  mmp_42d?: readonly MmpPoint[] | null;
  mmp_90d?: readonly MmpPoint[] | null;
  data42?: readonly MmpPoint[] | null;
  data90?: readonly MmpPoint[] | null;
  fitness?: MmpFitnessLike | null;
  initialFitness?: MmpFitnessLike | null;
  testId?: string;
}

const LOG_TICKS = [5, 15, 30, 60, 180, 300, 600, 1200, 3600];

export function MmpChart({
  mmp42d,
  mmp90d,
  mmp_42d,
  mmp_90d,
  data42,
  data90,
  fitness,
  initialFitness,
  testId = "mmp-chart",
}: MmpChartProps) {
  const { t } = useTranslation();
  const resolved42 =
    mmp42d ??
    mmp_42d ??
    data42 ??
    fitness?.mmp_42d ??
    fitness?.mmp42d ??
    initialFitness?.mmp_42d ??
    initialFitness?.mmp42d ??
    [];
  const resolved90 =
    mmp90d ??
    mmp_90d ??
    data90 ??
    fitness?.mmp_90d ??
    fitness?.mmp90d ??
    initialFitness?.mmp_90d ??
    initialFitness?.mmp90d ??
    [];
  const union = useMemo(
    () => buildUnionMmpData(resolved42, resolved90),
    [resolved42, resolved90],
  );

  if (union.durations.length === 0) {
    return (
      <p className="text-sm text-[var(--pc-muted)]" data-testid={testId}>
        {t("analytics.no_mmp")}
      </p>
    );
  }

  const plotData: uPlot.AlignedData = [
    union.durations,
    union.watts42d,
    union.watts90d,
  ];
  const minDur = Math.max(1, union.durations[0] ?? 1);
  const maxDur = Math.max(minDur + 1, union.durations[union.durations.length - 1] ?? 3600);

  const options: uPlot.Options = {
    width: 720,
    height: 240,
    padding: [12, 12, 0, 12],
    scales: {
      x: { time: false, distr: 3, range: [minDur, maxDur] },
      y: { range: (_plot, _min, max) => [0, Math.max(max * 1.08, 250)] },
    },
    axes: [
      {
        stroke: "#8e8e93",
        grid: { stroke: "#e5e5ea", width: 1 },
        splits: () => LOG_TICKS.filter((tick) => tick >= minDur && tick <= maxDur),
        values: (_plot, ticks) =>
          ticks.map((tick) =>
            typeof tick === "number" && Number.isFinite(tick)
              ? formatMmpDuration(tick)
              : "",
          ),
      },
      {
        stroke: "#8e8e93",
        grid: { stroke: "#e5e5ea", width: 1 },
        size: 52,
      },
    ],
    series: [
      {},
      {
        label: t("analytics.mmp_42d"),
        stroke: "#2f7657",
        fill: "rgba(47, 118, 87, 0.08)",
        width: 2.2,
      },
      {
        label: t("analytics.mmp_90d"),
        stroke: "#2c6478",
        width: 1.8,
        dash: [5, 4],
      },
    ],
  };

  return (
    <UPlotChart
      data={plotData}
      options={options}
      ariaLabel={t("analytics.mmp")}
      resetKey={`mmp:${union.durations.join(",")}`}
      testId={testId}
      height={240}
    />
  );
}
