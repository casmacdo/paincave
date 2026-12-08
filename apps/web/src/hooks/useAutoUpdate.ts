import { useCallback, useEffect, useRef, useState } from "react";

import type { FetchImplementation } from "../lib/api";

export interface AutoUpdateBlockState {
  rideActive?: boolean;
  activeRide?: boolean;
  isRideActive?: boolean;
  isActiveRide?: boolean;
  polarHrvActive?: boolean;
  activePolarHrv?: boolean;
  hrvActive?: boolean;
  hrvMeasurementActive?: boolean;
  isPolarHrvActive?: boolean;
  isActivePolarHrv?: boolean;
  idle?: boolean;
}

export function shouldBlockAutoUpdate(
  stateOrRide: AutoUpdateBlockState | boolean,
  polarHrvActive: boolean = false,
): boolean {
  if (typeof stateOrRide === "boolean") {
    return stateOrRide || polarHrvActive;
  }
  if (stateOrRide.idle === false) {
    return true;
  }
  return Boolean(
    stateOrRide.rideActive ||
      stateOrRide.activeRide ||
      stateOrRide.isRideActive ||
      stateOrRide.isActiveRide ||
      stateOrRide.polarHrvActive ||
      stateOrRide.activePolarHrv ||
      stateOrRide.hrvActive ||
      stateOrRide.hrvMeasurementActive ||
      stateOrRide.isPolarHrvActive ||
      stateOrRide.isActivePolarHrv,
  );
}

export const isAutoUpdateBlocked = shouldBlockAutoUpdate;

export interface UseAutoUpdateOptions extends AutoUpdateBlockState {
  intervalMs?: number;
  pollIntervalMs?: number;
  getIsIdle?: () => boolean;
  getIdleState?: () => boolean;
  isIdle?: boolean | (() => boolean);
  fetchImpl?: FetchImplementation;
  reload?: () => void;
  onReload?: () => void;
  initialBuildSha?: string;
  buildSha?: string;
  onUpdateAvailable?: (buildSha: string) => void;
}

export interface UseAutoUpdateResult {
  blocked: boolean;
  updateAvailable: boolean;
  checkNow: () => Promise<void>;
  reloadNow: () => void;
}

function readStorageFlag(key: string): boolean {
  try {
    const value = window.sessionStorage.getItem(key);
    if (!value) return false;
    const normalized = value.trim().toLowerCase();
    if (normalized === "true" || normalized === "1") return true;
    if (["running", "active", "paused", "starting", "measuring"].includes(normalized)) {
      return true;
    }
  } catch {
    return false;
  }
  return false;
}

function readSessionState(): AutoUpdateBlockState {
  return {
    rideActive:
      readStorageFlag("paincave.ride_active") ||
      readStorageFlag("paincave.active_ride") ||
        readStorageFlag("paincave.activeRide") ||
        readStorageFlag("paincave.bridge.ride_active"),
    polarHrvActive:
      readStorageFlag("paincave.polar_hrv_active") ||
        readStorageFlag("paincave.polar.hrv_active") ||
        readStorageFlag("paincave.polarHrvActive") ||
        readStorageFlag("paincave.hrv_active"),
  };
}

function readIdleOption(options: UseAutoUpdateOptions): boolean {
  if (typeof options.isIdle === "function") {
    return options.isIdle();
  }
  if (typeof options.isIdle === "boolean") {
    return options.isIdle;
  }
  if (options.getIsIdle) {
    return options.getIsIdle();
  }
  if (options.getIdleState) {
    return options.getIdleState();
  }
  const sessionState = readSessionState();
  return !shouldBlockAutoUpdate({
    ...options,
    rideActive: options.rideActive || sessionState.rideActive,
    polarHrvActive: options.polarHrvActive || sessionState.polarHrvActive,
  });
}

function readStoredBuildSha(): string | null {
  try {
    return window.sessionStorage.getItem("paincave.build_sha");
  } catch {
    return null;
  }
}

function writeStoredBuildSha(buildSha: string): void {
  try {
    window.sessionStorage.setItem("paincave.build_sha", buildSha);
  } catch {
    // Session storage is optional; the hook remains functional in memory.
  }
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function useAutoUpdate(
  initialOptions: UseAutoUpdateOptions = {},
): UseAutoUpdateResult {
  const optionsRef = useRef(initialOptions);
  optionsRef.current = initialOptions;
  const [blocked, setBlocked] = useState(false);
  const [updateAvailable, setUpdateAvailable] = useState(false);
  const knownShaRef = useRef<string | null>(
    initialOptions.initialBuildSha ??
      initialOptions.buildSha ??
      (typeof window === "undefined" ? null : readStoredBuildSha()),
  );

  const reloadNow = useCallback((): void => {
    const options = optionsRef.current;
    if (options.reload) {
      options.reload();
      return;
    }
    if (options.onReload) {
      options.onReload();
      return;
    }
    if (typeof window !== "undefined") {
      try {
        window.location.reload();
      } catch {
        // Location reload can be unavailable in embedded/test contexts.
      }
    }
  }, []);

  const checkNow = useCallback(async (): Promise<void> => {
    const options = optionsRef.current;
    if (!readIdleOption(options)) {
      setBlocked(true);
      return;
    }
    setBlocked(false);

    const fetchImpl = options.fetchImpl ?? globalThis.fetch;
    try {
      const response = await fetchImpl("/api/version", {
        method: "GET",
        credentials: "same-origin",
        headers: { Accept: "application/json" },
      });
      if (!response.ok) {
        return;
      }
      const text = await response.text();
      if (text.trim().length === 0) {
        return;
      }
      const parsed: unknown = JSON.parse(text) as unknown;
      if (!isRecord(parsed) || typeof parsed.build_sha !== "string") {
        return;
      }

      // Re-check all idle sources after the network request, not just before it.
      if (!readIdleOption(options)) {
        setBlocked(true);
        return;
      }

      const buildSha = parsed.build_sha;
      const previousSha = knownShaRef.current;
      if (previousSha === null) {
        knownShaRef.current = buildSha;
        writeStoredBuildSha(buildSha);
        setUpdateAvailable(false);
        return;
      }
      if (buildSha === previousSha) {
        setUpdateAvailable(false);
        return;
      }

      knownShaRef.current = buildSha;
      writeStoredBuildSha(buildSha);
      setUpdateAvailable(true);
      setBlocked(false);
      options.onUpdateAvailable?.(buildSha);
      if (readIdleOption(options)) {
        reloadNow();
      } else {
        setBlocked(true);
      }
    } catch {
      // A version poll failure must never disrupt the live ride or measurements.
      setBlocked(!readIdleOption(options));
    }
  }, [reloadNow]);

  useEffect(() => {
    const intervalMs =
      initialOptions.pollIntervalMs ??
      initialOptions.intervalMs ??
      60_000;
    void checkNow();
    if (intervalMs <= 0) {
      return;
    }
    const interval = window.setInterval(() => {
      void checkNow();
    }, intervalMs);
    return () => window.clearInterval(interval);
  }, [checkNow, initialOptions.intervalMs, initialOptions.pollIntervalMs]);

  return { blocked, updateAvailable, checkNow, reloadNow };
}
