import { useEffect, useMemo, useRef, useState } from "react";

import type {
  RouteImageryManifest,
  RoutePayload,
} from "@paincave/contracts";

import { FramePrefetcher } from "./framePrefetcher";
import { MapLibre3DFollow } from "./MapLibre3DFollow";
import { StreetViewPlayer } from "./StreetViewPlayer";

export type VirtualRideView = "auto" | "street" | "3d";
export type VirtualFallbackReason =
  | "offline"
  | "imagery_unavailable"
  | "coverage_gap";

export interface VirtualFallbackOptions {
  distanceM: number;
  manifest: RouteImageryManifest | null;
  offline?: boolean;
  force3D?: boolean;
  imageUnavailable?: boolean;
  gapThresholdM?: number;
}

export interface VirtualRideStageProps {
  manifest?: RouteImageryManifest | null;
  imageryManifest?: RouteImageryManifest | null;
  routeImageryManifest?: RouteImageryManifest | null;
  route?: RoutePayload | null;
  distanceM?: number | null;
  distance_m?: number | null;
  currentDistanceM?: number | null;
  currentDistance_m?: number | null;
  speedKph?: number | null;
  speed_kph?: number | null;
  bearingDeg?: number | null;
  bearing_deg?: number | null;
  offline?: boolean;
  viewMode?: VirtualRideView;
  mode?: VirtualRideView;
  force3D?: boolean;
  height?: number;
  gapThresholdM?: number;
  onModeChange?: (mode: "street" | "3d") => void;
  onFallbackChange?: (reason: VirtualFallbackReason | null) => void;
}

function resolveNumber(
  camelCase: number | null | undefined,
  snakeCase: number | null | undefined,
  fallback: number,
): number {
  const selected = camelCase ?? snakeCase;
  return typeof selected === "number" && Number.isFinite(selected)
    ? selected
    : fallback;
}

export function getNextFrameGap(
  manifest: RouteImageryManifest | null,
  distanceM: number,
): number {
  const frames = [...(manifest?.frames ?? [])].sort(
    (left, right) => left.distance_m - right.distance_m,
  );
  if (frames.length === 0) return Number.POSITIVE_INFINITY;
  const next = frames.find((frame) => frame.distance_m > distanceM + 0.001);
  if (!next) {
    const last = frames[frames.length - 1];
    if (last && distanceM >= last.distance_m && distanceM - last.distance_m <= 25) {
      return 0;
    }
    return Number.POSITIVE_INFINITY;
  }
  return Math.max(0, next.distance_m - distanceM);
}

export function needsMapLibreFallback(
  options: VirtualFallbackOptions,
): VirtualFallbackReason | null {
  if (options.offline) return "offline";
  if (options.force3D) return "coverage_gap";
  if (options.imageUnavailable) return "imagery_unavailable";
  const frames = options.manifest?.frames ?? [];
  if (frames.length === 0) return "coverage_gap";
  const threshold = Number.isFinite(options.gapThresholdM)
    ? Math.max(0, options.gapThresholdM ?? 60)
    : 60;
  const gap = getNextFrameGap(options.manifest, options.distanceM);
  if (!Number.isFinite(gap) || gap > threshold) return "coverage_gap";
  return null;
}

export function shouldUseMapLibreFallback(
  optionsOrDistance:
    | VirtualFallbackOptions
    | number,
  manifestOrOffline?: RouteImageryManifest | null | boolean,
  offlineArg = false,
  force3DArg = false,
  imageUnavailableArg = false,
  gapThresholdArg = 60,
): boolean {
  const options: VirtualFallbackOptions =
    typeof optionsOrDistance === "object"
      ? optionsOrDistance
      : {
          distanceM: optionsOrDistance,
          manifest: typeof manifestOrOffline === "object"
            ? manifestOrOffline
            : null,
          offline: typeof manifestOrOffline === "boolean"
            ? manifestOrOffline
            : offlineArg,
          force3D: force3DArg,
          imageUnavailable: imageUnavailableArg,
          gapThresholdM: gapThresholdArg,
        };
  return needsMapLibreFallback(options) !== null;
}

export const shouldUseFallback = shouldUseMapLibreFallback;

export function VirtualRideStage({
  manifest,
  imageryManifest,
  routeImageryManifest,
  route,
  distanceM,
  distance_m,
  currentDistanceM,
  currentDistance_m,
  speedKph,
  speed_kph,
  bearingDeg,
  bearing_deg,
  offline,
  viewMode,
  mode,
  force3D = false,
  height = 420,
  gapThresholdM = 60,
  onModeChange,
  onFallbackChange,
}: VirtualRideStageProps) {
  const resolvedManifest =
    manifest ?? imageryManifest ?? routeImageryManifest ?? null;
  const resolvedDistance = resolveNumber(
    distanceM ?? distance_m,
    currentDistanceM ?? currentDistance_m,
    0,
  );
  const resolvedSpeed = resolveNumber(speedKph, speed_kph, 0);
  const resolvedBearing = resolveNumber(bearingDeg, bearing_deg, 0);
  const [browserOffline, setBrowserOffline] = useState(
    () =>
      offline ??
      (typeof navigator !== "undefined"
        ? navigator.onLine === false
        : false),
  );
  const [imageUnavailable, setImageUnavailable] = useState(false);
  const prefetcherRef = useRef<FramePrefetcher | null>(null);
  const prefetchManifestRef = useRef<RouteImageryManifest | null>(null);
  const resolvedViewMode = viewMode ?? mode ?? "auto";

  useEffect(() => {
    if (offline !== undefined) {
      setBrowserOffline(offline);
      return;
    }
    const handleOnline = () => setBrowserOffline(false);
    const handleOffline = () => setBrowserOffline(true);
    window.addEventListener("online", handleOnline);
    window.addEventListener("offline", handleOffline);
    return () => {
      window.removeEventListener("online", handleOnline);
      window.removeEventListener("offline", handleOffline);
    };
  }, [offline]);

  useEffect(() => {
    setImageUnavailable(false);
  }, [resolvedManifest]);

  useEffect(() => {
    if (!resolvedManifest || resolvedManifest.frames.length === 0) {
      prefetcherRef.current?.clear();
      prefetcherRef.current = null;
      prefetchManifestRef.current = null;
      return;
    }
    if (
      !prefetcherRef.current ||
      prefetchManifestRef.current !== resolvedManifest
    ) {
      prefetcherRef.current?.clear();
      prefetcherRef.current = new FramePrefetcher(resolvedManifest);
      prefetchManifestRef.current = resolvedManifest;
    }
    prefetcherRef.current.update(resolvedDistance, resolvedSpeed);
  }, [resolvedManifest, resolvedDistance, resolvedSpeed]);

  useEffect(() => {
    return () => prefetcherRef.current?.clear();
  }, []);

  const fallbackReason = useMemo(() => {
    if (browserOffline) {
      return "offline" as const;
    }
    if (resolvedViewMode === "3d" || force3D) {
      return "coverage_gap" as const;
    }
    return needsMapLibreFallback({
      distanceM: resolvedDistance,
      manifest: resolvedManifest,
      offline: browserOffline,
      force3D: false,
      imageUnavailable,
      gapThresholdM,
    });
  }, [
    browserOffline,
    force3D,
    gapThresholdM,
    imageUnavailable,
    resolvedDistance,
    resolvedManifest,
    resolvedViewMode,
  ]);

  useEffect(() => {
    onFallbackChange?.(fallbackReason);
    onModeChange?.(fallbackReason ? "3d" : "street");
  }, [fallbackReason, onFallbackChange, onModeChange]);

  const use3D = fallbackReason !== null;
  const activeMode: "street" | "3d" = use3D ? "3d" : "street";

  return (
    <section
      className="relative w-full overflow-hidden rounded-xl"
      data-testid="virtual-ride-stage"
      data-view={activeMode}
      data-fallback-reason={fallbackReason ?? "none"}
      style={{ height }}
    >
      {activeMode === "3d" ? (
        <MapLibre3DFollow
          route={route}
          distanceM={resolvedDistance}
          bearingDeg={resolvedBearing}
          speedKph={resolvedSpeed}
          height={height}
          offline={browserOffline}
          reason={fallbackReason ?? "imagery"}
        />
      ) : (
        <StreetViewPlayer
          manifest={resolvedManifest}
          distanceM={resolvedDistance}
          speedKph={resolvedSpeed}
          bearingDeg={resolvedBearing}
          offline={browserOffline}
          height={height}
          resolveImageUrl={(frame) => {
            const cached = prefetcherRef.current?.get(frame.image_url);
            return typeof cached === "string" ? cached : frame.image_url;
          }}
          onFallback={(reason) => {
            if (reason === "imagery_unavailable") {
              setImageUnavailable(true);
            } else if (reason === "offline") {
              setBrowserOffline(true);
            }
          }}
        />
      )}
    </section>
  );
}
