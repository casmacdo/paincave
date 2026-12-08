import type {
  BridgeCommand,
  BridgeEvent,
  FlattenedStep,
  LiveHistoryPoint,
  RideUploadSummary,
  RoutePayload,
  UploadStatus,
} from "@paincave/contracts";

export const DEFAULT_BRIDGE_WS_URL = "ws://127.0.0.1:8765/ws";
export const SESSION_STORAGE_PREFIX = "paincave_bridge_session_v1:";
export const MAX_HISTORY_POINTS = 7200;

export type BridgeTelemetry = Extract<BridgeEvent, { type: "telemetry" }>;
export type RideSummaryPreview = {
  summary: RideUploadSummary;
  sampleCount: number;
};
export type RideSavedView = {
  rideUuid: string;
  uploadStatus: UploadStatus;
  fitBytes: number;
};
export type UploadStatusUpdateView = {
  rideUuid: string;
  uploadStatus: UploadStatus;
  error: string | null;
  stravaUploadStatus: string | null;
  pendingUploads: number;
};

export interface RoutePositionView {
  distance_m: number;
  lat_deg: number;
  lon_deg: number;
  elevation_m: number;
  grade_pct: number;
  bearing_deg: number;
  speed_kph: number;
}

export interface PersistedBridgeSession {
  loadedWorkoutName: string | null;
  loadedSteps: FlattenedStep[];
  loadedRoute: RoutePayload | null;
  liveHistory: LiveHistoryPoint[];
}

export interface BridgeSnapshot {
  connected: boolean;
  telemetry: BridgeTelemetry | null;
  routePosition: RoutePositionView | null;
  summaryPreview: RideSummaryPreview | null;
  lastSaved: RideSavedView | null;
  lastUploadUpdate: UploadStatusUpdateView | null;
  lastError: string | null;
  loadedWorkoutName: string | null;
  loadedSteps: FlattenedStep[];
  loadedRoute: RoutePayload | null;
  liveHistory: LiveHistoryPoint[];
}

export interface BridgeClientState {
  snapshot: BridgeSnapshot;
  pendingCommands: BridgeCommand[];
  sawNonIdleState: boolean;
  localLoadAtMs: number;
  reconnectAttempt: number;
}

export interface BridgeStateTransition {
  state: BridgeClientState;
  persistDirty: boolean;
}

export function normalizeBridgeUrl(savedUrl?: string | null): string {
  const trimmed = savedUrl?.trim();
  if (
    trimmed &&
    (trimmed.startsWith("ws://") || trimmed.startsWith("wss://"))
  ) {
    if (trimmed === "ws://127.0.0.1:18765/ws") {
      return DEFAULT_BRIDGE_WS_URL;
    }
    return trimmed;
  }
  return DEFAULT_BRIDGE_WS_URL;
}

export function getSessionStorageKey(url: string): string {
  return `${SESSION_STORAGE_PREFIX}${normalizeBridgeUrl(url)}`;
}

export function getPersistedBridgeSession(
  storage: Pick<Storage, "getItem">,
  url: string,
): PersistedBridgeSession | null {
  try {
    const raw =
      storage.getItem(getSessionStorageKey(url)) ??
      storage.getItem(SESSION_STORAGE_PREFIX);
    if (!raw) return null;
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object") return null;
    const value = parsed as Record<string, unknown>;
    const loadedWorkoutName =
      typeof value.loadedWorkoutName === "string"
        ? value.loadedWorkoutName
        : typeof value.loaded_workout_name === "string"
          ? value.loaded_workout_name
          : null;
    const loadedSteps = Array.isArray(value.loadedSteps)
      ? value.loadedSteps
      : Array.isArray(value.loaded_steps)
        ? value.loaded_steps
        : [];
    const loadedRoute =
      value.loadedRoute && typeof value.loadedRoute === "object"
        ? value.loadedRoute
        : value.loaded_route && typeof value.loaded_route === "object"
          ? value.loaded_route
          : null;
    const liveHistory = Array.isArray(value.liveHistory)
      ? value.liveHistory
      : Array.isArray(value.live_history)
        ? value.live_history
        : [];
    return {
      loadedWorkoutName,
      loadedSteps: loadedSteps as FlattenedStep[],
      loadedRoute: loadedRoute as RoutePayload | null,
      liveHistory: liveHistory as LiveHistoryPoint[],
    };
  } catch {
    return null;
  }
}

export function getBridgePersistedSession(
  storage: Pick<Storage, "getItem">,
  url: string,
): PersistedBridgeSession | null {
  return getPersistedBridgeSession(storage, url);
}

export function createBridgeInitialState(
  persisted: PersistedBridgeSession | null = null,
): BridgeClientState {
  const history = persisted?.liveHistory.slice(
    Math.max(0, (persisted.liveHistory.length ?? 0) - MAX_HISTORY_POINTS),
  ) ?? [];
  return {
    snapshot: {
      connected: false,
      telemetry: null,
      routePosition: null,
      summaryPreview: null,
      lastSaved: null,
      lastUploadUpdate: null,
      lastError: null,
      loadedWorkoutName: persisted?.loadedWorkoutName ?? null,
      loadedSteps: persisted?.loadedSteps ?? [],
      loadedRoute: persisted?.loadedRoute ?? null,
      liveHistory: history,
    },
    pendingCommands: [],
    sawNonIdleState: false,
    localLoadAtMs: 0,
    reconnectAttempt: 0,
  };
}

export function createInitialBridgeState(
  persisted: PersistedBridgeSession | null = null,
): BridgeClientState {
  return createBridgeInitialState(persisted);
}

function copySnapshot(state: BridgeClientState): BridgeSnapshot {
  return {
    ...state.snapshot,
    loadedSteps: state.snapshot.loadedSteps.slice(),
    liveHistory: state.snapshot.liveHistory.slice(),
  };
}

export function hasActiveRide(state: BridgeClientState): boolean {
  return (
    state.snapshot.telemetry !== null &&
    ["armed", "running", "paused", "auto_paused", "completed"].includes(
      state.snapshot.telemetry.state,
    )
  );
}

export function applyBridgeEvent(
  state: BridgeClientState,
  event: BridgeEvent,
  nowMs = Date.now(),
): BridgeStateTransition {
  let snapshot = copySnapshot(state);
  let sawNonIdleState = state.sawNonIdleState;
  let localLoadAtMs = state.localLoadAtMs;
  let pendingCommands = state.pendingCommands;
  let persistDirty = false;

  if (event.type === "session_state") {
    const remoteIdle =
      event.workout_name === null &&
      event.steps.length === 0 &&
      event.route === null;
    if (!remoteIdle || pendingCommands.length === 0) {
      snapshot = {
        ...snapshot,
        loadedWorkoutName: event.workout_name,
        loadedSteps: event.steps.slice(),
        loadedRoute: event.route,
        liveHistory: event.history.slice(
          Math.max(0, event.history.length - MAX_HISTORY_POINTS),
        ),
        routePosition: remoteIdle ? null : snapshot.routePosition,
      };
      persistDirty = true;
    }
    if (!remoteIdle) {
      pendingCommands = [];
    }
  } else if (event.type === "route_position") {
    snapshot.routePosition = {
      distance_m: event.distance_m,
      lat_deg: event.lat_deg,
      lon_deg: event.lon_deg,
      elevation_m: event.elevation_m,
      grade_pct: event.grade_pct,
      bearing_deg: event.bearing_deg,
      speed_kph: event.speed_kph,
    };
  } else if (event.type === "telemetry") {
    if (event.state !== "idle") {
      sawNonIdleState = true;
      localLoadAtMs = 0;
      pendingCommands = [];
    }

    if (event.state === "idle") {
      const staleLoad =
        localLoadAtMs > 0 && nowMs - localLoadAtMs > 2500;
      if (staleLoad) {
        pendingCommands = [];
      }
      const shouldClear =
        pendingCommands.length === 0 &&
        (sawNonIdleState || staleLoad || localLoadAtMs === 0);
      snapshot.telemetry = event;
      if (shouldClear) {
        sawNonIdleState = false;
        snapshot.loadedWorkoutName = null;
        snapshot.loadedSteps = [];
        snapshot.loadedRoute = null;
        snapshot.liveHistory = [];
        snapshot.routePosition = null;
        persistDirty = true;
      }
    } else if (event.state === "running" || event.state === "auto_paused") {
      if (event.workout_name !== null) {
        snapshot.loadedWorkoutName = event.workout_name;
      }
      const lastPoint = snapshot.liveHistory.at(-1);
      if (lastPoint?.t_s !== event.elapsed_s) {
        snapshot.liveHistory.push({
          t_s: event.elapsed_s,
          watts: event.watts,
          target_watts: event.target_watts,
          hr_bpm: event.hr_bpm,
        });
        if (snapshot.liveHistory.length > MAX_HISTORY_POINTS) {
          snapshot.liveHistory = snapshot.liveHistory.slice(
            snapshot.liveHistory.length - MAX_HISTORY_POINTS,
          );
        }
      }
      snapshot.telemetry = event;
      persistDirty = true;
    } else {
      if (event.workout_name !== null) {
        snapshot.loadedWorkoutName = event.workout_name;
      }
      snapshot.telemetry = event;
    }
  } else if (event.type === "ride_summary_preview") {
    snapshot.summaryPreview = {
      summary: event.summary,
      sampleCount: event.sample_count,
    };
  } else if (event.type === "ride_saved") {
    sawNonIdleState = false;
    snapshot.summaryPreview = null;
    snapshot.lastSaved = {
      rideUuid: event.ride_uuid,
      uploadStatus: event.upload_status,
      fitBytes: event.fit_bytes,
    };
    snapshot.loadedWorkoutName = null;
    snapshot.loadedSteps = [];
    snapshot.loadedRoute = null;
    snapshot.liveHistory = [];
    persistDirty = true;
  } else if (event.type === "upload_status_update") {
    if (snapshot.telemetry) {
      snapshot.telemetry = {
        ...snapshot.telemetry,
        pending_uploads: event.pending_uploads,
      };
    }
    if (
      snapshot.lastSaved &&
      snapshot.lastSaved.rideUuid === event.ride_uuid
    ) {
      snapshot.lastSaved = {
        ...snapshot.lastSaved,
        uploadStatus: event.upload_status,
      };
    }
    snapshot.lastUploadUpdate = {
      rideUuid: event.ride_uuid,
      uploadStatus: event.upload_status,
      error: event.error,
      stravaUploadStatus: event.strava_upload_status,
      pendingUploads: event.pending_uploads,
    };
  } else if (event.type === "error") {
    const legacyOptionalCommand =
      event.code === "INVALID_COMMAND" &&
      event.message.includes("unknown variant") &&
      [
        "request_ride_summary",
        "set_route_mode",
        "clear_manual_target",
        "retry_uploads",
        "continue_on_route",
      ].some((command) => event.message.includes(command));
    snapshot.lastError = legacyOptionalCommand
      ? null
      : `${event.code}: ${event.message}`;
  }

  return {
    state: {
      ...state,
      snapshot,
      pendingCommands,
      sawNonIdleState,
      localLoadAtMs,
    },
    persistDirty,
  };
}

export function bridgeStateReducer(
  state: BridgeClientState,
  event: BridgeEvent,
  nowMs = Date.now(),
): BridgeClientState {
  return applyBridgeEvent(state, event, nowMs).state;
}

export function prepareBridgeCommand(
  state: BridgeClientState,
  command: BridgeCommand,
  isOpen: boolean,
  nowMs = Date.now(),
): BridgeStateTransition {
  let snapshot = copySnapshot(state);
  let persistDirty = false;
  let sawNonIdleState = state.sawNonIdleState;
  let localLoadAtMs = state.localLoadAtMs;

  if (command.type === "load_workout") {
    if (!hasActiveRide(state) && isOpen) {
      localLoadAtMs = nowMs;
      sawNonIdleState = false;
      snapshot.loadedWorkoutName = command.name;
      snapshot.loadedSteps = command.steps.slice();
      snapshot.loadedRoute = command.route;
      snapshot.liveHistory = [];
      snapshot.lastSaved = null;
      snapshot.summaryPreview = null;
      persistDirty = true;
    }
  } else if (command.type === "load_route") {
    if (!hasActiveRide(state) && isOpen) {
      localLoadAtMs = nowMs;
      sawNonIdleState = false;
      snapshot.loadedWorkoutName = command.name;
      snapshot.loadedSteps = [];
      snapshot.loadedRoute = command.route;
      snapshot.liveHistory = [];
      snapshot.lastSaved = null;
      snapshot.summaryPreview = null;
      persistDirty = true;
    }
  } else if (command.type === "discard") {
    sawNonIdleState = false;
    snapshot.loadedWorkoutName = null;
    snapshot.loadedSteps = [];
    snapshot.loadedRoute = null;
    snapshot.liveHistory = [];
    snapshot.routePosition = null;
    snapshot.summaryPreview = null;
    persistDirty = true;
  } else if (command.type === "pause" && snapshot.telemetry) {
    if (
      snapshot.telemetry.state === "running" ||
      snapshot.telemetry.state === "auto_paused"
    ) {
      snapshot.telemetry = {
        ...snapshot.telemetry,
        state: "paused",
      };
    }
  } else if (command.type === "resume" && snapshot.telemetry) {
    if (
      snapshot.telemetry.state === "paused" ||
      snapshot.telemetry.state === "auto_paused"
    ) {
      snapshot.telemetry = {
        ...snapshot.telemetry,
        state: "running",
      };
    }
  }

  return {
    state: {
      ...state,
      snapshot,
      sawNonIdleState,
      localLoadAtMs,
    },
    persistDirty,
  };
}

export function toPersistedBridgeSession(
  snapshot: BridgeSnapshot,
): PersistedBridgeSession | null {
  const hasSession =
    snapshot.loadedWorkoutName !== null ||
    snapshot.loadedSteps.length > 0 ||
    snapshot.loadedRoute !== null ||
    snapshot.liveHistory.length > 0;
  if (!hasSession) return null;
  const history = snapshot.liveHistory.slice(
    Math.max(0, snapshot.liveHistory.length - MAX_HISTORY_POINTS),
  );
  return {
    loadedWorkoutName: snapshot.loadedWorkoutName,
    loadedSteps: snapshot.loadedSteps.slice(),
    loadedRoute: snapshot.loadedRoute,
    liveHistory: history,
  };
}
