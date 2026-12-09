import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { FlattenedStep, LiveHistoryPoint } from "@paincave/contracts";
import { classifyPowerZone, formatClock } from "./powerZones";

export interface LiveWorkoutChartProps {
  steps?: readonly FlattenedStep[];
  liveHistory?: readonly LiveHistoryPoint[];
  history?: readonly LiveHistoryPoint[];
  liveWatts?: number | null;
  liveTargetWatts?: number | null;
  ftpWatts?: number | null;
  stepIndex?: number | null;
  stepElapsedS?: number | null;
  elapsedS?: number | null;
  height?: number;
  compact?: boolean;
  interactive?: boolean;
  onStepClick?: (stepIndex: number) => void;
}

export function getPlanMax(steps: readonly FlattenedStep[]): number {
  let max = 0;
  for (const step of steps) {
    if (typeof step.watts_start === "number" && step.watts_start > max) {
      max = step.watts_start;
    }
    if (typeof step.watts_end === "number" && step.watts_end > max) {
      max = step.watts_end;
    }
  }
  return max;
}

export function getLiveMax(
  history: readonly LiveHistoryPoint[],
  liveWatts?: number | null,
  liveTargetWatts?: number | null,
): number {
  let max = 0;
  for (const point of history) {
    if (typeof point.watts === "number" && point.watts > max) max = point.watts;
    if (typeof point.target_watts === "number" && point.target_watts > max) {
      max = point.target_watts;
    }
  }
  if (typeof liveWatts === "number" && liveWatts > max) max = liveWatts;
  if (typeof liveTargetWatts === "number" && liveTargetWatts > max) {
    max = liveTargetWatts;
  }
  return max;
}

export function computeUnifiedAxisMax(planMax: number, liveMax: number): number {
  const peak = Math.max(planMax, liveMax, 100);
  return Math.ceil(peak / 50) * 50;
}

function stepPeakWatts(step: FlattenedStep, ftp: number): number {
  if (typeof step.watts_start === "number" || typeof step.watts_end === "number") {
    return Math.max(step.watts_start ?? 0, step.watts_end ?? 0);
  }
  return Math.round(ftp * 0.65);
}

function stepWattsAt(step: FlattenedStep, offsetInStep: number, ftp: number): number {
  const start = step.watts_start ?? Math.round(ftp * 0.65);
  const end = step.watts_end ?? start;
  const ratio = step.duration_s > 0 ? Math.max(0, Math.min(1, offsetInStep / step.duration_s)) : 0;
  return start + (end - start) * ratio;
}

export function LiveWorkoutChart({
  steps = [],
  liveHistory,
  history,
  liveWatts = null,
  liveTargetWatts = null,
  ftpWatts = 250,
  stepIndex = null,
  stepElapsedS = null,
  elapsedS = null,
  height = 220,
  compact = false,
  interactive = true,
  onStepClick,
}: LiveWorkoutChartProps) {
  const { t } = useTranslation();
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [hoverTime, setHoverTime] = useState<number | null>(null);
  const [pinnedTime, setPinnedTime] = useState<number | null>(null);

  const safeFtp = typeof ftpWatts === "number" && ftpWatts > 0 ? ftpWatts : 250;
  const sourceHistory = liveHistory ?? history ?? [];

  const totalDuration = useMemo(() => {
    const stepEnd = steps.reduce(
      (max, step) => Math.max(max, step.start_offset_s + step.duration_s),
      0,
    );
    const histEnd = sourceHistory.reduce((max, pt) => Math.max(max, pt.t_s), 0);
    return Math.max(stepEnd, histEnd, 60);
  }, [steps, sourceHistory]);

  const axisMax = useMemo(() => {
    const planMax = getPlanMax(steps);
    const liveMax = getLiveMax(sourceHistory, liveWatts, liveTargetWatts);
    return computeUnifiedAxisMax(Math.max(planMax, safeFtp * 1.15), liveMax);
  }, [steps, sourceHistory, liveWatts, liveTargetWatts, safeFtp]);

  useEffect(() => {
    if (pinnedTime === null) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setPinnedTime(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pinnedTime]);

  const resolvedHeight = compact ? 76 : height;
  const width = compact ? 800 : 1120;
  const padLeft = compact ? 4 : 12;
  const padRight = compact ? 4 : 12;
  const padTop = compact ? 6 : 16;
  const padBottom = compact ? 4 : 24;
  const plotW = width - padLeft - padRight;
  const plotH = Math.max(40, resolvedHeight - padTop - padBottom);
  const baseY = padTop + plotH;

  const xOf = (sec: number) => padLeft + (Math.max(0, Math.min(totalDuration, sec)) / totalDuration) * plotW;
  const yOf = (watts: number) => baseY - (Math.max(0, Math.min(axisMax, watts)) / axisMax) * plotH;
  const yOfHr = (hr: number) => {
    const clamped = Math.max(60, Math.min(205, hr));
    return baseY - ((clamped - 60) / 145) * plotH;
  };

  const playheadSec = useMemo(() => {
    if (typeof stepIndex === "number" && stepIndex >= 0 && stepIndex < steps.length) {
      const step = steps[stepIndex];
      if (step) {
        return step.start_offset_s + Math.max(0, stepElapsedS ?? 0);
      }
    }
    if (typeof elapsedS === "number" && elapsedS > 0) return elapsedS;
    return null;
  }, [steps, stepIndex, stepElapsedS, elapsedS]);

  const { livePowerPath, liveAreaPath, liveTargetPath, liveHrPath } = useMemo(() => {
    if (sourceHistory.length < 2) {
      return { livePowerPath: "", liveAreaPath: "", liveTargetPath: "", liveHrPath: "" };
    }
    const powerPts: string[] = [];
    const targetPts: string[] = [];
    const hrPts: string[] = [];
    let firstX = padLeft;
    let lastX = padLeft;
    for (const pt of sourceHistory) {
      const x = xOf(pt.t_s);
      if (typeof pt.watts === "number") {
        if (powerPts.length === 0) firstX = x;
        lastX = x;
        powerPts.push(`${x.toFixed(1)},${yOf(pt.watts).toFixed(1)}`);
      }
      if (typeof pt.target_watts === "number") {
        targetPts.push(`${x.toFixed(1)},${yOf(pt.target_watts).toFixed(1)}`);
      }
      if (typeof pt.hr_bpm === "number" && pt.hr_bpm > 30) {
        hrPts.push(`${x.toFixed(1)},${yOfHr(pt.hr_bpm).toFixed(1)}`);
      }
    }
    const pLine = powerPts.length >= 2 ? `M ${powerPts.join(" L ")}` : "";
    const pArea =
      powerPts.length >= 2
        ? `${pLine} L ${lastX.toFixed(1)},${baseY.toFixed(1)} L ${firstX.toFixed(1)},${baseY.toFixed(1)} Z`
        : "";
    return {
      livePowerPath: pLine,
      liveAreaPath: pArea,
      liveTargetPath: targetPts.length >= 2 ? `M ${targetPts.join(" L ")}` : "",
      liveHrPath: hrPts.length >= 2 ? `M ${hrPts.join(" L ")}` : "",
    };
  }, [sourceHistory, totalDuration, axisMax, height, compact]);

  const inspectedTime = pinnedTime ?? hoverTime;
  const inspectedStep = useMemo(() => {
    if (inspectedTime === null || steps.length === 0) return null;
    return (
      steps.find(
        (step) =>
          inspectedTime >= step.start_offset_s &&
          inspectedTime <= step.start_offset_s + step.duration_s,
      ) ?? null
    );
  }, [inspectedTime, steps]);

  const inspectedHistory = useMemo(() => {
    if (inspectedTime === null || sourceHistory.length === 0) return null;
    let closest: LiveHistoryPoint | null = null;
    let bestDiff = 5;
    for (const pt of sourceHistory) {
      const diff = Math.abs(pt.t_s - inspectedTime);
      if (diff <= bestDiff) {
        bestDiff = diff;
        closest = pt;
      }
    }
    return closest;
  }, [inspectedTime, sourceHistory]);

  const pointerToTime = (clientX: number): number => {
    const svg = svgRef.current;
    if (!svg) return 0;
    const rect = svg.getBoundingClientRect();
    if (rect.width <= 0) return 0;
    const svgX = ((clientX - rect.left) / rect.width) * width;
    const ratio = Math.max(0, Math.min(1, (svgX - padLeft) / plotW));
    return ratio * totalDuration;
  };

  const ftpY = yOf(safeFtp);
  const midY = padTop + plotH / 2;

  return (
    <section
      className={compact ? "rounded-lg bg-[var(--pc-chart-bg)] p-1" : "pc-chart-wrap"}
      data-testid="live-workout-chart"
      data-axis-max={String(axisMax)}
      data-ftp-watts={String(safeFtp)}
    >
      <svg
        ref={svgRef}
        viewBox={`0 0 ${width} ${resolvedHeight}`}
        preserveAspectRatio={compact ? "none" : "xMidYMid meet"}
        className="block w-full select-none"
        style={{ height: resolvedHeight }}
        role="img"
        aria-label={t("ride.workout_chart")}
        onPointerMove={
          !compact && interactive
            ? (event) => setHoverTime(pointerToTime(event.clientX))
            : undefined
        }
        onPointerLeave={!compact && interactive ? () => setHoverTime(null) : undefined}
        onClick={
          !compact && interactive
            ? (event) => {
                const time = pointerToTime(event.clientX);
                setPinnedTime((prev) => (prev !== null && Math.abs(prev - time) < 3 ? null : time));
              }
            : undefined
        }
      >
        <defs>
          <linearGradient id="pc-live-power-fill" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor="var(--pc-accent)" stopOpacity="0.18" />
            <stop offset="100%" stopColor="var(--pc-accent)" stopOpacity="0.01" />
          </linearGradient>
        </defs>

        {!compact ? (
          <>
            <line x1={padLeft} y1={midY} x2={width - padRight} y2={midY} stroke="var(--pc-chart-grid)" strokeWidth="1" />
            <line x1={padLeft} y1={baseY} x2={width - padRight} y2={baseY} stroke="var(--pc-chart-zero)" strokeWidth="1" />
          </>
        ) : null}

        {steps.map((step) => {
          const x1 = xOf(step.start_offset_s);
          const x2 = xOf(step.start_offset_s + step.duration_s);
          const w1 = step.watts_start ?? Math.round(safeFtp * 0.65);
          const w2 = step.watts_end ?? w1;
          const y1 = yOf(w1);
          const y2 = yOf(w2);
          const zone = classifyPowerZone(stepPeakWatts(step, safeFtp), safeFtp);
          const isHovered = inspectedStep?.step_index === step.step_index;
          return (
            <g
              key={step.step_index}
              className={onStepClick ? "cursor-pointer" : undefined}
              onClick={
                onStepClick
                  ? (event) => {
                      event.stopPropagation();
                      onStepClick(step.step_index);
                    }
                  : undefined
              }
            >
              <polygon
                points={`${x1.toFixed(1)},${baseY.toFixed(1)} ${x1.toFixed(1)},${y1.toFixed(1)} ${x2.toFixed(1)},${y2.toFixed(1)} ${x2.toFixed(1)},${baseY.toFixed(1)}`}
                fill={zone.fillTop}
                opacity={isHovered ? 0.95 : 0.6}
              />
              <line
                x1={x1}
                y1={y1}
                x2={x2}
                y2={y2}
                stroke={zone.color}
                strokeWidth={compact ? 1.8 : isHovered ? 3.2 : 2.4}
                strokeLinecap="round"
              />
            </g>
          );
        })}

        {!compact ? (
          <g>
            <line
              x1={padLeft}
              y1={ftpY}
              x2={width - padRight}
              y2={ftpY}
              stroke="var(--pc-ochre)"
              strokeWidth="1.25"
              strokeDasharray="5 5"
              opacity="0.7"
            />
            <text
              x={width - padRight - 6}
              y={Math.max(padTop + 10, ftpY - 5)}
              textAnchor="end"
              fill="var(--pc-ochre)"
              fontSize="11"
              fontWeight="600"
            >
              FTP
            </text>
          </g>
        ) : null}

        {liveAreaPath ? <path d={liveAreaPath} fill="url(#pc-live-power-fill)" /> : null}
        {liveTargetPath ? (
          <path d={liveTargetPath} fill="none" stroke="var(--pc-ochre)" strokeWidth="1.5" strokeDasharray="4 3" />
        ) : null}
        {liveHrPath ? (
          <path d={liveHrPath} fill="none" stroke="var(--pc-rust)" strokeWidth="1.5" opacity="0.8" />
        ) : null}
        {livePowerPath ? (
          <path d={livePowerPath} fill="none" stroke="var(--pc-accent)" strokeWidth="2.2" />
        ) : null}

        {!compact && playheadSec !== null ? (
          <line
            x1={xOf(playheadSec)}
            y1={padTop}
            x2={xOf(playheadSec)}
            y2={baseY}
            stroke="var(--pc-accent)"
            strokeWidth="2"
          />
        ) : null}

        {!compact && interactive && inspectedTime !== null ? (
          <line
            x1={xOf(inspectedTime)}
            y1={padTop}
            x2={xOf(inspectedTime)}
            y2={baseY}
            stroke="var(--pc-chart-cursor)"
            strokeWidth="1.25"
            strokeDasharray="3 2"
          />
        ) : null}

        {!compact ? (
          <g fill="var(--pc-chart-axis)" fontSize="11">
            <text x={padLeft + 2} y={height - 6} textAnchor="start">0:00</text>
            <text x={padLeft + plotW / 2} y={height - 6} textAnchor="middle">
              {formatClock(totalDuration / 2)}
            </text>
            <text x={width - padRight - 2} y={height - 6} textAnchor="end">
              {formatClock(totalDuration)}
            </text>
          </g>
        ) : null}
      </svg>

      {!compact && interactive ? (
        <div className="pc-hover-bar" data-testid="workout-chart-hover-bar">
          {inspectedTime !== null && inspectedStep ? (
            <>
              <div className="flex flex-wrap items-center gap-2 text-[var(--pc-text)]">
                <strong className="tabular-nums">{formatClock(inspectedTime)}</strong>
                <span className="pc-pill">
                  {classifyPowerZone(
                    stepWattsAt(inspectedStep, inspectedTime - inspectedStep.start_offset_s, safeFtp),
                    safeFtp,
                  ).id}
                </span>
                <span className="font-medium">{inspectedStep.label}</span>
                <span className="text-[var(--pc-text-muted)]">
                  {formatClock(inspectedStep.duration_s)}
                </span>
                <span className="tabular-nums">
                  {inspectedStep.watts_start !== null
                    ? inspectedStep.watts_end !== null && inspectedStep.watts_end !== inspectedStep.watts_start
                      ? `${inspectedStep.watts_start} → ${inspectedStep.watts_end} W`
                      : `${inspectedStep.watts_start} W`
                    : inspectedStep.grade_pct !== null
                      ? `${inspectedStep.grade_pct}%`
                      : "—"}
                </span>
                {inspectedHistory?.watts !== undefined && inspectedHistory.watts !== null ? (
                  <span className="pc-pill pc-pill-green tabular-nums">
                    {Math.round(inspectedHistory.watts)} W
                  </span>
                ) : null}
                {inspectedHistory?.hr_bpm !== undefined && inspectedHistory.hr_bpm !== null ? (
                  <span className="pc-pill pc-pill-red tabular-nums">
                    {inspectedHistory.hr_bpm} bpm
                  </span>
                ) : null}
              </div>
              {pinnedTime !== null ? (
                <button
                  type="button"
                  className="pc-btn pc-btn-sm"
                  onClick={() => setPinnedTime(null)}
                >
                  {t("ride.unpin")}
                </button>
              ) : null}
            </>
          ) : (
            <span>{t("ride.chart_hover_hint")}</span>
          )}
        </div>
      ) : null}
    </section>
  );
}
