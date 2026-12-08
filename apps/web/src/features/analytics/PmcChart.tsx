import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import uPlot from "uplot";

import type { PmcPoint } from "./analyticsTypes";
import { sortPmcPoints } from "./chartHelpers";
import { UPlotChart } from "./UPlotChart";

interface PmcFitnessLike {
  daily_pmc?: readonly PmcPoint[] | null;
  dailyPmc?: readonly PmcPoint[] | null;
}

export interface PmcChartProps {
  points?: readonly PmcPoint[] | null;
  data?: readonly PmcPoint[] | null;
  pmc?: readonly PmcPoint[] | PmcPoint | null;
  dailyPmc?: readonly PmcPoint[] | null;
  fitness?: PmcFitnessLike | null;
  initialFitness?: PmcFitnessLike | null;
  initialPmc?: readonly PmcPoint[] | PmcPoint | null;
  testId?: string;
}

function asPmcArray(
  value: readonly PmcPoint[] | PmcPoint | null | undefined,
): PmcPoint[] {
  if (!value) return [];
  if (Array.isArray(value)) return [...value];
  return "day" in value ? [value] : [];
}

export function PmcChart({
  points,
  data,
  pmc,
  dailyPmc,
  fitness,
  initialFitness,
  initialPmc,
  testId = "pmc-chart",
}: PmcChartProps) {
  const { t } = useTranslation();
  const resolved = useMemo<PmcPoint[]>(() => {
    const array =
      points ??
      data ??
      asPmcArray(pmc) ??
      dailyPmc ??
      fitness?.daily_pmc ??
      fitness?.dailyPmc ??
      initialFitness?.daily_pmc ??
      initialFitness?.dailyPmc ??
      asPmcArray(initialPmc);
    return sortPmcPoints(array);
  }, [dailyPmc, data, fitness, initialFitness, initialPmc, pmc, points]);

  if (resolved.length === 0) {
    return (
      <p className="text-sm text-[var(--pc-muted)]" data-testid={testId}>
        {t("analytics.no_pmc")}
      </p>
    );
  }

  const xValues = resolved.map((point) => {
    const timestamp = Date.parse(`${point.day}T00:00:00Z`);
    return Number.isFinite(timestamp) ? timestamp / 1000 : 0;
  });
  const ctlValues = resolved.map((point) => point.ctl ?? null);
  const atlValues = resolved.map((point) => point.atl ?? null);
  const tsbValues = resolved.map((point) => point.tsb ?? null);
  const plotData: uPlot.AlignedData = [
    xValues,
    ctlValues,
    atlValues,
    tsbValues,
  ];
  const options: uPlot.Options = {
    width: 720,
    height: 240,
    padding: [12, 12, 0, 12],
    scales: {
      x: { time: true },
      y: {
        range: (_plot, min, max) => [Math.min(min, -10), Math.max(max, 10)],
      },
    },
    axes: [
      { stroke: "#8e8e93", grid: { stroke: "#e5e5ea", width: 1 } },
      { stroke: "#8e8e93", grid: { stroke: "#e5e5ea", width: 1 }, size: 52 },
    ],
    series: [
      {},
      {
        label: t("analytics.ctl"),
        stroke: "#2f7657",
        fill: "rgba(47, 118, 87, 0.08)",
        width: 2.2,
      },
      { label: t("analytics.atl"), stroke: "#2c6478", width: 1.8 },
      { label: t("analytics.tsb"), stroke: "#8f5f14", width: 1.6 },
    ],
  };

  return (
    <UPlotChart
      data={plotData}
      options={options}
      ariaLabel={t("analytics.pmc")}
      resetKey={`pmc:${resolved.map((point) => point.day).join(",")}`}
      testId={testId}
      height={240}
    />
  );
}
