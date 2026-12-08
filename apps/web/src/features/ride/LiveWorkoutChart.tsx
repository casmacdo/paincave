import { useEffect, useMemo, useRef } from "react";
import { useTranslation } from "react-i18next";
import uPlot from "uplot";

import type {
  FlattenedStep,
  LiveHistoryPoint,
} from "@paincave/contracts";

export interface LiveWorkoutChartProps {
  steps?: FlattenedStep[];
  liveHistory?: LiveHistoryPoint[];
  history?: LiveHistoryPoint[];
  liveWatts?: number | null;
  liveTargetWatts?: number | null;
  ftpWatts?: number;
  height?: number;
  interactive?: boolean;
  elapsedS?: number;
  elapsed_s?: number;
  stepIndex?: number;
}

export function computeUnifiedAxisMax(
  planMax: number,
  liveMax: number,
): number {
  const max = Math.max(
    100,
    Number.isFinite(planMax) ? planMax : 0,
    Number.isFinite(liveMax) ? liveMax : 0,
  );
  return Math.ceil(max / 50) * 50;
}

export const unifiedYAxisMax = computeUnifiedAxisMax;

export function getPlanMax(steps: FlattenedStep[]): number {
  let max = 0;
  for (const step of steps) {
    max = Math.max(
      max,
      step.watts_start ?? 0,
      step.watts_end ?? 0,
      step.mode === "slope" ? 300 : 0,
    );
  }
  return max;
}

export function getLiveMax(
  history: LiveHistoryPoint[],
  liveWatts: number | null = null,
  liveTargetWatts: number | null = null,
): number {
  let max = liveWatts ?? 0;
  max = Math.max(max, liveTargetWatts ?? 0);
  for (const point of history) {
    max = Math.max(max, point.watts ?? 0, point.target_watts ?? 0);
  }
  return max;
}

export function buildUnifiedChartData(
  steps: FlattenedStep[],
  history: LiveHistoryPoint[],
): uPlot.AlignedData {
  const liveTimes = history
    .map((point) => point.t_s)
    .filter((time, index, times) => times.indexOf(time) === index);
  const planEnd = steps.reduce(
    (max, step) =>
      Math.max(max, step.start_offset_s + step.duration_s),
    0,
  );
  const liveEnd = liveTimes.reduce((max, time) => Math.max(max, time), 0);
  const end = Math.max(planEnd, liveEnd);
  const pointCount = Math.min(
    720,
    Math.max(120, Math.ceil(end / 5)),
  );
  const times: number[] = [];
  const planned: Array<number | null> = [];
  const live: Array<number | null> = [];

  for (let index = 0; index <= pointCount; index += 1) {
    const time =
      end > 0
        ? Math.round((index / pointCount) * end)
        : index;
    times.push(time);
    const step = steps.find(
      (candidate) =>
        time >= candidate.start_offset_s &&
        time < candidate.start_offset_s + candidate.duration_s,
    );
    if (step) {
      const stepStart = step.start_offset_s;
      const stepDuration = Math.max(1, step.duration_s);
      const progress = (time - stepStart) / stepDuration;
      const wattsStart = step.watts_start ?? step.watts_end ?? null;
      const wattsEnd = step.watts_end ?? step.watts_start ?? null;
      if (wattsStart !== null && wattsEnd !== null) {
        planned.push(
          Math.round(
            wattsStart + (wattsEnd - wattsStart) * Math.max(0, Math.min(1, progress)),
          ),
        );
      } else {
        planned.push(null);
      }
    } else {
      planned.push(null);
    }

    const livePoint = history.reduce<LiveHistoryPoint | null>(
      (closest, point) =>
        closest === null ||
        Math.abs(point.t_s - time) < Math.abs(closest.t_s - time)
          ? point
          : closest,
      null,
    );
    live.push(livePoint?.watts ?? null);
  }

  return [times, planned, live];
}

export function LiveWorkoutChart({
  steps = [],
  liveHistory,
  history,
  liveWatts = null,
  liveTargetWatts = null,
  ftpWatts,
  height = 220,
  interactive = true,
}: LiveWorkoutChartProps) {
  const { t } = useTranslation();
  const chartRef = useRef<HTMLDivElement | null>(null);
  const plotRef = useRef<uPlot | null>(null);
  const sourceHistory = liveHistory ?? history ?? [];
  const planMax = getPlanMax(steps);
  const liveMax = getLiveMax(
    sourceHistory,
    liveWatts,
    liveTargetWatts,
  );
  const unifiedMax = computeUnifiedAxisMax(
    planMax,
    liveMax,
  );

  const chartData = useMemo(
    () => buildUnifiedChartData(steps, sourceHistory),
    [steps, sourceHistory],
  );

  useEffect(() => {
    const container = chartRef.current;
    if (!container) return;
    try {
      if (!document.createElement("canvas").getContext("2d")) return;
    } catch {
      return;
    }

    const width = Math.max(280, container.clientWidth || 600);
    const options: uPlot.Options = {
      width,
      height,
      class: "paincave-uplot",
      series: [
        {},
        {
          label: t("ride.planned"),
          stroke: "#58768a",
          width: 2,
        },
        {
          label: t("ride.live"),
          stroke: "#55705a",
          width: 2,
        },
      ],
      scales: {
        x: { time: false },
        y: {
          range: () => [0, unifiedMax],
        },
      },
      axes: [
        { show: true },
        {
          show: true,
          size: 44,
        },
      ],
      legend: { show: interactive },
      cursor: { show: interactive, drag: { x: false, y: false } },
    };

    try {
      plotRef.current = new uPlot(options, chartData, container);
    } catch {
      plotRef.current = null;
    }

    return () => {
      plotRef.current?.destroy();
      plotRef.current = null;
    };
  }, [height, interactive, planMax, t]);

  useEffect(() => {
    const plot = plotRef.current;
    if (!plot) return;
    plot.setData(chartData, false);
  }, [chartData]);

  useEffect(() => {
    plotRef.current?.setScale("y", { min: 0, max: unifiedMax });
  }, [unifiedMax]);

  return (
    <section
      className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3"
      data-testid="live-workout-chart"
      aria-label={t("ride.workout_profile")}
    >
      <div
        ref={chartRef}
        className="min-h-[220px] w-full"
        style={{ height }}
        data-unified-max={unifiedMax}
        data-ftp-watts={ftpWatts ?? ""}
      />
    </section>
  );
}
