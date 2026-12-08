import { useEffect, useMemo, useRef, useState } from "react";

import type {
  RouteImageryFrame,
  RouteImageryManifest,
} from "@paincave/contracts";

export interface StreetViewPlayerProps {
  manifest?: RouteImageryManifest | null;
  frames?: readonly RouteImageryFrame[];
  imageryManifest?: RouteImageryManifest | null;
  routeImageryManifest?: RouteImageryManifest | null;
  distanceM?: number | null;
  distance_m?: number | null;
  currentDistanceM?: number | null;
  currentDistance_m?: number | null;
  speedKph?: number | null;
  speed_kph?: number | null;
  currentSpeedKph?: number | null;
  bearingDeg?: number | null;
  bearing_deg?: number | null;
  offline?: boolean;
  height?: number;
  crossfadeMs?: number;
  currentFrame?: RouteImageryFrame | null;
  nextFrame?: RouteImageryFrame | null;
  frameProgress?: number;
  resolveImageUrl?: (frame: RouteImageryFrame) => string;
  onFallback?: (reason: "offline" | "imagery_unavailable") => void;
  onImageError?: (frame: RouteImageryFrame) => void;
}

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.max(minimum, Math.min(maximum, value));
}

export function normalize360Degrees(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return ((value % 360) + 360) % 360;
}

export function normalizeYawDegrees(yawDeg: number): number {
  if (!Number.isFinite(yawDeg)) return 0;
  return ((yawDeg + 540) % 360) - 180;
}

export function alignYawToFrame(
  bearingDeg: number,
  compassDeg: number,
): number {
  return normalizeYawDegrees(bearingDeg - compassDeg);
}

export function calculateFrameProgress(
  distanceM: number,
  currentFrame: RouteImageryFrame | null,
  nextFrame: RouteImageryFrame | null,
): number {
  if (!currentFrame || !nextFrame) return 0;
  const span = nextFrame.distance_m - currentFrame.distance_m;
  if (!Number.isFinite(span) || span <= 0) return 0;
  return clamp(
    (distanceM - currentFrame.distance_m) / span,
    0,
    1,
  );
}

export const frameProgressBetween = calculateFrameProgress;

export function calculateForwardZoom(
  progress: number,
  speedKph: number,
): number {
  const normalizedProgress = clamp(progress, 0, 1);
  const speedScale = clamp(speedKph / 40, 0.25, 1);
  return 1 + normalizedProgress * 0.1 * speedScale;
}

export const computeForwardZoom = calculateForwardZoom;

export function findFramePair(
  frames: readonly RouteImageryFrame[],
  distanceM: number,
): {
  current: RouteImageryFrame | null;
  next: RouteImageryFrame | null;
  index: number;
  progress: number;
} {
  const sorted = [...frames].sort(
    (left, right) => left.distance_m - right.distance_m,
  );
  if (sorted.length === 0) {
    return { current: null, next: null, index: -1, progress: 0 };
  }
  let low = 0;
  let high = sorted.length;
  while (low < high) {
    const middle = low + Math.floor((high - low) / 2);
    if ((sorted[middle]?.distance_m ?? 0) <= distanceM) low = middle + 1;
    else high = middle;
  }
  const index = Math.max(0, low - 1);
  const current = sorted[index] ?? sorted[0] ?? null;
  const next = sorted[Math.min(sorted.length - 1, index + 1)] ?? null;
  const resolvedNext = next?.image_id === current?.image_id ? null : next;
  return {
    current,
    next: resolvedNext,
    index,
    progress: calculateFrameProgress(distanceM, current, resolvedNext),
  };
}

function resolveDistance(
  camelCase: number | null | undefined,
  snakeCase: number | null | undefined,
  fallback: number,
): number {
  const selected = camelCase ?? snakeCase;
  return typeof selected === "number" && Number.isFinite(selected)
    ? selected
    : fallback;
}

export function StreetViewPlayer({
  manifest,
  frames,
  imageryManifest,
  routeImageryManifest,
  distanceM,
  distance_m,
  currentDistanceM,
  currentDistance_m,
  speedKph,
  speed_kph,
  currentSpeedKph,
  bearingDeg,
  bearing_deg,
  offline = false,
  height = 420,
  crossfadeMs = 250,
  currentFrame,
  nextFrame,
  frameProgress,
  resolveImageUrl,
  onFallback,
  onImageError,
}: StreetViewPlayerProps) {
  const resolvedManifest =
    manifest ?? imageryManifest ?? routeImageryManifest ?? null;
  const resolvedFrames = frames ?? resolvedManifest?.frames ?? [];
  const distance = resolveDistance(
    distanceM ?? distance_m ?? undefined,
    currentDistanceM ?? currentDistance_m ?? undefined,
    0,
  );
  const speed = resolveDistance(
    speedKph ?? speed_kph ?? undefined,
    currentSpeedKph,
    0,
  );
  const bearing = resolveDistance(bearingDeg, bearing_deg, 0);
  const pair = useMemo(
    () => findFramePair(resolvedFrames, distance),
    [resolvedFrames, distance],
  );
  const resolvedCurrent = currentFrame ?? pair.current;
  const resolvedNext = nextFrame === undefined ? pair.next : nextFrame;
  const progress = frameProgress === undefined
    ? calculateFrameProgress(distance, resolvedCurrent, resolvedNext)
    : clamp(frameProgress, 0, 1);
  const zoom = calculateForwardZoom(progress, speed);
  const [previousFrame, setPreviousFrame] = useState<RouteImageryFrame | null>(null);
  const [crossfading, setCrossfading] = useState(false);
  const previousRef = useRef<RouteImageryFrame | null>(null);
  const [failedFrames, setFailedFrames] = useState<Set<string>>(
    () => new Set<string>(),
  );
  const browserOffline =
    offline ||
    (typeof navigator !== "undefined" && navigator.onLine === false);

  useEffect(() => {
    if (!resolvedCurrent) {
      previousRef.current = null;
      setPreviousFrame(null);
      setCrossfading(false);
      return;
    }
    if (
      previousRef.current &&
      previousRef.current.image_id !== resolvedCurrent.image_id
    ) {
      const reducedMotion =
        typeof window !== "undefined" &&
        typeof window.matchMedia === "function" &&
        window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      if (reducedMotion || crossfadeMs <= 0) {
        previousRef.current = resolvedCurrent;
        setPreviousFrame(null);
        setCrossfading(false);
        return undefined;
      }
      setPreviousFrame(previousRef.current);
      setCrossfading(false);
      const raf = window.requestAnimationFrame(() => setCrossfading(true));
      const timeout = window.setTimeout(() => {
        setCrossfading(false);
        setPreviousFrame(null);
      }, crossfadeMs);
      previousRef.current = resolvedCurrent;
      return () => {
        window.cancelAnimationFrame(raf);
        window.clearTimeout(timeout);
      };
    }
    previousRef.current = resolvedCurrent;
    return undefined;
  }, [resolvedCurrent, crossfadeMs]);

  useEffect(() => {
    if (browserOffline) onFallback?.("offline");
  }, [browserOffline, onFallback]);

  const yaw = resolvedCurrent?.is_pano
    ? alignYawToFrame(bearing, resolvedCurrent.compass_deg)
    : 0;
  const panoramaPosition = resolvedCurrent?.is_pano
    ? clamp(50 + yaw / 3.6, 0, 100)
    : 50;
  const frameFailed =
    resolvedCurrent !== null &&
    failedFrames.has(resolvedCurrent.image_id);

  const handleFrameError = (frame: RouteImageryFrame) => {
    setFailedFrames((existing) => {
      const next = new Set(existing);
      next.add(frame.image_id);
      return next;
    });
    onImageError?.(frame);
    onFallback?.("imagery_unavailable");
  };

  if (!resolvedCurrent || browserOffline || frameFailed) {
    return (
      <div
        className="h-full w-full bg-[var(--pc-inset)]"
        data-testid="street-view-player"
        data-status="unavailable"
        style={{ height }}
      />
    );
  }

  const imageStyle = {
    transform: `scale(${zoom.toFixed(4)})`,
    objectPosition: `${panoramaPosition.toFixed(2)}% 50%`,
  };

  return (
    <div
      className="relative overflow-hidden bg-[var(--pc-inset)]"
      data-testid="street-view-player"
      data-status="ready"
      data-yaw-deg={yaw.toFixed(2)}
      data-bearing-deg={normalize360Degrees(bearing).toFixed(2)}
      data-compass-deg={normalize360Degrees(resolvedCurrent.compass_deg).toFixed(2)}
      data-progress={progress.toFixed(4)}
      data-zoom={zoom.toFixed(4)}
      style={{ height }}
    >
      <img
        key={`current-${resolvedCurrent.image_id}`}
        src={resolveImageUrl ? resolveImageUrl(resolvedCurrent) : resolvedCurrent.image_url}
        alt=""
        draggable={false}
        onError={() => handleFrameError(resolvedCurrent)}
        className="absolute inset-0 h-full w-full object-cover"
        style={{
          ...imageStyle,
          opacity: 1,
        }}
        data-testid="street-view-current"
      />
      {previousFrame && previousFrame.image_id !== resolvedCurrent.image_id ? (
        <img
          key={`previous-${previousFrame.image_id}`}
          src={resolveImageUrl ? resolveImageUrl(previousFrame) : previousFrame.image_url}
          alt=""
          draggable={false}
          className="pointer-events-none absolute inset-0 h-full w-full object-cover"
          style={{
            opacity: crossfading ? 0 : 1,
            transition: `opacity ${Math.max(0, crossfadeMs)}ms linear`,
          }}
          data-testid="street-view-previous"
        />
      ) : null}
    </div>
  );
}
