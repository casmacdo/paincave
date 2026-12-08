import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react";
import { useNavigate } from "react-router-dom";

import type { FlattenedStep, RoutePayload } from "@paincave/contracts";

import { useAthlete } from "../context/AthleteContext";
import { apiFetch } from "../lib/api";
import { hasActiveRide } from "./bridgeState";
import {
  DEFAULT_BRIDGE_URL,
  useBridgeClient,
  type BridgeClientHandle,
} from "./useBridgeClient";

const BRIDGE_URL_STORAGE_KEY = "paincave_bridge_url_v1";

interface FlattenedWorkoutResponse {
  workout_id: string;
  name: string;
  sport?: string;
  ftp_watts?: number;
  steps?: FlattenedStep[];
}

interface RouteDetailResponse {
  route?: {
    id: string;
    name: string;
    loop_route?: boolean;
  };
  points?: RoutePayload["points"];
}

export interface LaunchWorkoutOptions {
  plannedSessionId?: string | null;
  workoutName?: string;
  routeId?: string | null;
}

export interface LaunchRouteOptions {
  simMode?: boolean;
  difficultyPct?: number;
}

export interface LaunchResult {
  ok: boolean;
  error?: string;
}

export interface SharedBridgeHandle extends BridgeClientHandle {
  bridgeUrl: string;
  setBridgeUrl: (nextUrl: string) => void;
  launchWorkoutOnTrainer: (
    workoutId: string,
    options?: LaunchWorkoutOptions,
  ) => Promise<LaunchResult>;
  launchRouteOnTrainer: (
    routeId: string,
    options?: LaunchRouteOptions,
  ) => Promise<LaunchResult>;
}

const BridgeContext = createContext<SharedBridgeHandle | null>(null);

function readSavedBridgeUrl(): string {
  if (typeof window === "undefined") return DEFAULT_BRIDGE_URL;
  try {
    const saved = window.localStorage.getItem(BRIDGE_URL_STORAGE_KEY)?.trim();
    if (saved && (saved.startsWith("ws://") || saved.startsWith("wss://"))) {
      return saved;
    }
  } catch {
    // Ignore storage access errors.
  }
  return DEFAULT_BRIDGE_URL;
}

function isHrvActive(bridge: BridgeClientHandle): boolean {
  const hrvPhase = bridge.snapshot.telemetry?.sensors?.hrv?.phase;
  const live = bridge.snapshot.telemetry?.sensors?.live_stream;
  const hrvRunning = hrvPhase === "measuring";
  const streamsRunning = Boolean(
    live &&
      (live.hr_running ||
        live.rr_running ||
        live.ecg_running ||
        live.acc_running),
  );
  return hrvRunning || streamsRunning;
}

export function BridgeProvider({
  authenticated = true,
  children,
}: {
  authenticated?: boolean;
  children: ReactNode;
}) {
  const navigate = useNavigate();
  const athlete = useAthlete();
  const [bridgeUrl, setBridgeUrlState] = useState<string>(readSavedBridgeUrl);

  const bridge = useBridgeClient({
    authenticated,
    url: bridgeUrl,
  });

  const setBridgeUrl = useCallback((nextUrl: string) => {
    const trimmed = nextUrl.trim();
    if (!trimmed.startsWith("ws://") && !trimmed.startsWith("wss://")) return;
    setBridgeUrlState(trimmed);
    try {
      window.localStorage.setItem(BRIDGE_URL_STORAGE_KEY, trimmed);
    } catch {
      // Ignore storage access errors.
    }
  }, []);

  useEffect(() => {
    if (typeof window === "undefined") return;
    try {
      if (hasActiveRide(bridge.state)) {
        window.sessionStorage.setItem("paincave.ride_active", "1");
      } else {
        window.sessionStorage.removeItem("paincave.ride_active");
      }
      if (isHrvActive(bridge)) {
        window.sessionStorage.setItem("paincave.polar_hrv_active", "1");
      } else {
        window.sessionStorage.removeItem("paincave.polar_hrv_active");
      }
    } catch {
      // Ignore storage access errors.
    }
  }, [bridge]);

  const fetchRoutePayload = useCallback(
    async (
      routeId: string | null | undefined,
      simMode: boolean,
      difficultyPct: number,
    ): Promise<RoutePayload | null> => {
      try {
        const endpoint = routeId
          ? `/api/routes/${encodeURIComponent(routeId)}`
          : "/api/routes/default";
        const detail = await apiFetch<RouteDetailResponse>(endpoint);
        if (!detail.route || !Array.isArray(detail.points) || detail.points.length < 2) {
          return null;
        }
        return {
          name: detail.route.name,
          points: detail.points,
          loop_route: detail.route.loop_route !== false,
          sim_mode: simMode,
          trainer_difficulty_pct: difficultyPct,
        };
      } catch {
        return null;
      }
    },
    [],
  );

  const launchWorkoutOnTrainer = useCallback(
    async (
      workoutId: string,
      options: LaunchWorkoutOptions = {},
    ): Promise<LaunchResult> => {
      if (hasActiveRide(bridge.state)) {
        return { ok: false, error: "active_ride" };
      }
      try {
        const flattened = await apiFetch<FlattenedWorkoutResponse>(
          `/api/workouts/${encodeURIComponent(workoutId)}/flattened`,
        );
        const steps = Array.isArray(flattened.steps) ? flattened.steps : [];
        if (steps.length === 0) {
          return { ok: false, error: "empty_workout" };
        }
        const route = await fetchRoutePayload(
          options.routeId ?? athlete.defaultRouteId,
          false,
          100,
        );
        bridge.send({
          type: "load_workout",
          workout_id: workoutId,
          planned_session_id: options.plannedSessionId ?? null,
          name: options.workoutName ?? flattened.name,
          ftp_watts: flattened.ftp_watts ?? athlete.ftpWatts,
          lthr_bpm: athlete.lthrBpm,
          hrmax_bpm: athlete.hrmaxBpm,
          weight_kg: athlete.weightKg,
          steps,
          route,
        });
        navigate("/trainer/ride");
        return { ok: true };
      } catch (error) {
        return {
          ok: false,
          error: error instanceof Error ? error.message : "load_failed",
        };
      }
    },
    [athlete, bridge, fetchRoutePayload, navigate],
  );

  const launchRouteOnTrainer = useCallback(
    async (
      routeId: string,
      options: LaunchRouteOptions = {},
    ): Promise<LaunchResult> => {
      if (hasActiveRide(bridge.state)) {
        return { ok: false, error: "active_ride" };
      }
      const route = await fetchRoutePayload(
        routeId,
        options.simMode ?? true,
        options.difficultyPct ?? 100,
      );
      if (!route) {
        return { ok: false, error: "route_not_found" };
      }
      bridge.send({
        type: "load_route",
        name: route.name,
        ftp_watts: athlete.ftpWatts,
        lthr_bpm: athlete.lthrBpm,
        hrmax_bpm: athlete.hrmaxBpm,
        weight_kg: athlete.weightKg,
        route,
      });
      navigate("/trainer/ride");
      return { ok: true };
    },
    [athlete, bridge, fetchRoutePayload, navigate],
  );

  const value = useMemo<SharedBridgeHandle>(
    () => ({
      ...bridge,
      bridgeUrl,
      setBridgeUrl,
      launchWorkoutOnTrainer,
      launchRouteOnTrainer,
    }),
    [bridge, bridgeUrl, setBridgeUrl, launchWorkoutOnTrainer, launchRouteOnTrainer],
  );

  return (
    <BridgeContext.Provider value={value}>{children}</BridgeContext.Provider>
  );
}

export function useOptionalSharedBridge(): SharedBridgeHandle | null {
  return useContext(BridgeContext);
}
