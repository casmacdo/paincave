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
  const options: uPlot.Options = {
    width: 720,
    height: 240,
    padding: [12, 12, 0, 12],
    scales: {
      x: {},
      y: { range: (_plot, min, max) => [0, Math.max(max, 250)] },
    },
    axes: [
      {
        stroke: "#6f7468",
        grid: { stroke: "#ddd5c5" },
        values: (_plot, ticks) =>
          ticks.map((tick) => {
            const index = union.durations.findIndex(
              (duration) => duration === tick,
            );
            return index >= 0 ? formatMmpDuration(tick) : "";
          }),
      },
      {
        stroke: "#6f7468",
        grid: { stroke: "#ddd5c5" },
        size: 56,
      },
    ],
    series: [
      {},
      { label: t("analytics.mmp_42d"), stroke: "#55705a", width: 2 },
      { label: t("analytics.mmp_90d"), stroke: "#58768a", width: 2 },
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
