import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { RoutePayload } from "@paincave/contracts";
import { haversineMeters } from "./virtual/MapLibre3DFollow";

export interface RouteElevationMapProps {
  route: RoutePayload | null;
  riderDistanceM?: number | null;
  height?: number;
  trimRange?: [number, number] | null;
  onHoverDistanceChange?: (distanceM: number | null) => void;
  onRangeSelected?: (startIdx: number, endIdx: number) => void;
}

interface ProfileSample {
  index: number;
  distanceM: number;
  elevationM: number;
  gradePct: number;
}

function gradeColor(gradePct: number): string {
  if (gradePct < -2) return "#2e7d9b";
  if (gradePct < 3) return "#387556";
  if (gradePct < 6) return "#c9820a";
  if (gradePct < 10) return "#d4502a";
  return "#a63d3d";
}

export function RouteElevationMap({
  route,
  riderDistanceM = null,
  height = 160,
  trimRange = null,
  onHoverDistanceChange,
  onRangeSelected,
}: RouteElevationMapProps) {
  const { t } = useTranslation();
  const svgRef = useRef<SVGSVGElement | null>(null);
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const [pinnedIdx, setPinnedIdx] = useState<number | null>(null);
  const [dragStartIdx, setDragStartIdx] = useState<number | null>(null);
  const [dragEndIdx, setDragEndIdx] = useState<number | null>(null);

  const profile = useMemo(() => {
    if (!route || route.points.length === 0) return null;
    const samples: ProfileSample[] = [];
    let cumulative = 0;
    for (let i = 0; i < route.points.length; i += 1) {
      const pt = route.points[i]!;
      let grade = 0;
      if (i > 0) {
        const prev = route.points[i - 1]!;
        const seg = haversineMeters(
          prev.lat_deg,
          prev.lon_deg,
          pt.lat_deg,
          pt.lon_deg,
        );
        cumulative += seg;
        if (seg > 1) {
          grade = ((pt.elevation_m - prev.elevation_m) / seg) * 100;
        }
      }
      samples.push({
        index: i,
        distanceM: cumulative,
        elevationM: pt.elevation_m,
        gradePct: Math.max(-25, Math.min(25, grade)),
      });
    }
    const elevations = samples.map((s) => s.elevationM);
    const minElev = Math.min(...elevations);
    const maxElev = Math.max(...elevations);
    return {
      samples,
      totalDistanceM: Math.max(1, cumulative),
      minElev,
      maxElev,
      elevSpan: Math.max(10, maxElev - minElev),
    };
  }, [route]);

  useEffect(() => {
    if (pinnedIdx === null) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        setPinnedIdx(null);
        onHoverDistanceChange?.(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pinnedIdx, onHoverDistanceChange]);

  if (!route || !profile) return null;

  const width = 800;
  const padX = 10;
  const padTop = 10;
  const padBottom = 10;
  const plotW = width - padX * 2;
  const plotH = Math.max(40, height - padTop - padBottom);
  const baseY = padTop + plotH;

  const xOf = (distM: number) =>
    padX + (Math.max(0, Math.min(profile.totalDistanceM, distM)) / profile.totalDistanceM) * plotW;
  const yOf = (elevM: number) =>
    baseY - ((elevM - profile.minElev) / profile.elevSpan) * plotH;

  const nearestIndexFromClientX = (clientX: number): number => {
    const svg = svgRef.current;
    if (!svg) return 0;
    const rect = svg.getBoundingClientRect();
    if (rect.width <= 0) return 0;
    const svgX = ((clientX - rect.left) / rect.width) * width;
    const targetDist = Math.max(0, Math.min(1, (svgX - padX) / plotW)) * profile.totalDistanceM;
    let best = 0;
    let bestDiff = Infinity;
    for (const s of profile.samples) {
      const diff = Math.abs(s.distanceM - targetDist);
      if (diff < bestDiff) {
        bestDiff = diff;
        best = s.index;
      }
    }
    return best;
  };

  const riderDistWrapped =
    typeof riderDistanceM === "number" && Number.isFinite(riderDistanceM) && riderDistanceM >= 0
      ? route.loop_route && profile.totalDistanceM > 0
        ? riderDistanceM % profile.totalDistanceM
        : Math.min(profile.totalDistanceM, riderDistanceM)
      : null;

  const riderSample = useMemo(() => {
    if (riderDistWrapped === null) return null;
    let best = profile.samples[0] ?? null;
    let bestDiff = Infinity;
    for (const s of profile.samples) {
      const diff = Math.abs(s.distanceM - riderDistWrapped);
      if (diff < bestDiff) {
        bestDiff = diff;
        best = s;
      }
    }
    return best;
  }, [profile.samples, riderDistWrapped]);

  const activeIdx = pinnedIdx ?? hoverIdx;
  const activeSample = activeIdx !== null ? profile.samples[activeIdx] ?? null : null;

  const selection: [number, number] | null =
    dragStartIdx !== null && dragEndIdx !== null && dragStartIdx !== dragEndIdx
      ? [Math.min(dragStartIdx, dragEndIdx), Math.max(dragStartIdx, dragEndIdx)]
      : trimRange;

  const selectionStats = useMemo(() => {
    if (!selection) return null;
    const [startI, endI] = selection;
    const slice = profile.samples.slice(startI, endI + 1);
    if (slice.length < 2) return null;
    const distKm = ((slice.at(-1)?.distanceM ?? 0) - (slice[0]?.distanceM ?? 0)) / 1000;
    let ascent = 0;
    let maxGrade = 0;
    for (let i = 1; i < slice.length; i += 1) {
      const delta = (slice[i]?.elevationM ?? 0) - (slice[i - 1]?.elevationM ?? 0);
      if (delta > 0) ascent += delta;
      maxGrade = Math.max(maxGrade, slice[i]?.gradePct ?? 0);
    }
    return { distKm, ascent, maxGrade };
  }, [selection, profile.samples]);

  return (
    <section
      className="pc-card grid gap-2"
      data-testid="route-elevation-map"
      aria-label={t("ride.route_elevation")}
    >
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-[var(--pc-text-muted)]">
        <span className="font-medium tabular-nums">
          {(profile.totalDistanceM / 1000).toFixed(1)} {t("ride.kilometers")}
        </span>
        <span className="tabular-nums">
          {Math.round(profile.minElev)} m – {Math.round(profile.maxElev)} m
        </span>
      </div>

      <div className="rounded-xl border border-[var(--pc-border)] bg-[var(--pc-chart-bg)] p-2">
        <svg
          ref={svgRef}
          viewBox={`0 0 ${width} ${height}`}
          className="block w-full select-none"
          style={{ height }}
          role="img"
          aria-label={route.name}
          onPointerDown={(event) => {
            if (!onRangeSelected) return;
            const idx = nearestIndexFromClientX(event.clientX);
            setDragStartIdx(idx);
            setDragEndIdx(idx);
          }}
          onPointerMove={(event) => {
            const idx = nearestIndexFromClientX(event.clientX);
            setHoverIdx(idx);
            const sample = profile.samples[idx];
            if (sample) onHoverDistanceChange?.(sample.distanceM);
            if (dragStartIdx !== null) setDragEndIdx(idx);
          }}
          onPointerUp={() => {
            if (dragStartIdx !== null && dragEndIdx !== null && dragStartIdx !== dragEndIdx) {
              onRangeSelected?.(
                Math.min(dragStartIdx, dragEndIdx),
                Math.max(dragStartIdx, dragEndIdx),
              );
            }
            setDragStartIdx(null);
          }}
          onPointerLeave={() => {
            setHoverIdx(null);
            setDragStartIdx(null);
            if (pinnedIdx === null) onHoverDistanceChange?.(null);
          }}
          onClick={(event) => {
            const idx = nearestIndexFromClientX(event.clientX);
            setPinnedIdx((prev) => (prev === idx ? null : idx));
          }}
        >
          {profile.samples.slice(1).map((sample, i) => {
            const prev = profile.samples[i]!;
            const x1 = xOf(prev.distanceM);
            const x2 = xOf(sample.distanceM);
            const y1 = yOf(prev.elevationM);
            const y2 = yOf(sample.elevationM);
            const color = gradeColor(sample.gradePct);
            return (
              <g key={sample.index}>
                <polygon
                  points={`${x1.toFixed(1)},${baseY.toFixed(1)} ${x1.toFixed(1)},${y1.toFixed(1)} ${x2.toFixed(1)},${y2.toFixed(1)} ${x2.toFixed(1)},${baseY.toFixed(1)}`}
                  fill={color}
                  fillOpacity="0.22"
                />
                <line
                  x1={x1}
                  y1={y1}
                  x2={x2}
                  y2={y2}
                  stroke={color}
                  strokeWidth="2.2"
                />
              </g>
            );
          })}

          {selection ? (
            <rect
              x={xOf(profile.samples[selection[0]]?.distanceM ?? 0)}
              y={padTop}
              width={Math.max(
                2,
                xOf(profile.samples[selection[1]]?.distanceM ?? 0) -
                  xOf(profile.samples[selection[0]]?.distanceM ?? 0),
              )}
              height={plotH}
              fill="var(--pc-river)"
              fillOpacity="0.14"
              stroke="var(--pc-river)"
              strokeWidth="1"
            />
          ) : null}

          {activeSample ? (
            <line
              x1={xOf(activeSample.distanceM)}
              y1={padTop}
              x2={xOf(activeSample.distanceM)}
              y2={baseY}
              stroke="var(--pc-chart-cursor)"
              strokeWidth="1.25"
              strokeDasharray="3 2"
            />
          ) : null}

          {riderSample ? (
            <circle
              cx={xOf(riderSample.distanceM)}
              cy={yOf(riderSample.elevationM)}
              r="5"
              fill="var(--pc-accent)"
              stroke="var(--pc-chart-dot-stroke)"
              strokeWidth="2"
            />
          ) : null}
        </svg>
      </div>

      {activeSample || selectionStats ? (
        <div className="pc-hover-bar mt-0">
          {activeSample ? (
            <div className="flex flex-wrap items-center gap-3 text-[var(--pc-text)] tabular-nums">
              <strong>{(activeSample.distanceM / 1000).toFixed(2)} {t("ride.kilometers")}</strong>
              <span>{Math.round(activeSample.elevationM)} m</span>
              <span className="pc-pill">
                {activeSample.gradePct >= 0 ? "+" : ""}{activeSample.gradePct.toFixed(1)}%
              </span>
            </div>
          ) : null}
          {selectionStats ? (
            <span className="text-xs text-[var(--pc-text-muted)] tabular-nums">
              {selectionStats.distKm.toFixed(2)} km · +{Math.round(selectionStats.ascent)} m · max {selectionStats.maxGrade.toFixed(1)}%
            </span>
          ) : null}
        </div>
      ) : null}
    </section>
  );
}
