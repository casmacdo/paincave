import { useCallback, useEffect, useRef, useState } from "react";
import type { BridgeCommand, BridgeEvent } from "@paincave/contracts";

import {
  applyBridgeEvent,
  createBridgeInitialState,
  getPersistedBridgeSession,
  getSessionStorageKey,
  normalizeBridgeUrl,
  prepareBridgeCommand,
  toPersistedBridgeSession,
  type BridgeClientState,
  type BridgeSnapshot,
} from "./bridgeState";

export const BRIDGE_SESSION_STORAGE_PREFIX =
  "paincave_bridge_session_v1:";
export const BRIDGE_RECONNECT_BASE_MS = 1000;
export const BRIDGE_RECONNECT_MAX_MS = 15000;
export const BRIDGE_PERSIST_INTERVAL_MS = 10000;
export const DEFAULT_BRIDGE_URL = "ws://127.0.0.1:8765/ws";
export const SESSION_STORAGE_PREFIX = BRIDGE_SESSION_STORAGE_PREFIX;
export const SESSION_STORAGE_THROTTLE_MS = BRIDGE_PERSIST_INTERVAL_MS;

export interface UseBridgeClientOptions {
  authenticated?: boolean;
  url?: string;
  bridgeUrl?: string;
  wsUrl?: string;
  storage?: Pick<Storage, "getItem" | "setItem" | "removeItem">;
  WebSocketFactory?: () => WebSocket;
}

export interface BridgeClientHandle {
  connected: boolean;
  snapshot: BridgeSnapshot;
  state: BridgeClientState;
  url: string;
  send: (command: BridgeCommand) => boolean;
  sendCommand: (command: BridgeCommand) => boolean;
  clearSavedRide: () => boolean;
  clearSummaryPreview: () => boolean;
  clearError: () => boolean;
  disconnect: () => void;
  retryConnection: () => void;
}

function getDefaultStorage(): UseBridgeClientOptions["storage"] {
  if (typeof window === "undefined") return undefined;
  try {
    return window.sessionStorage;
  } catch {
    return undefined;
  }
}

function isStateTransition(
  previous: BridgeSnapshot,
  event: Extract<BridgeEvent, { type: "telemetry" }>,
): boolean {
  return (
    previous.telemetry?.state !== event.state ||
    previous.loadedWorkoutName !== event.workout_name ||
    event.elapsed_s === 0
  );
}

export function useBridgeClient(
  authenticatedOrOptions:
    | boolean
    | UseBridgeClientOptions = false,
  maybeOptions: UseBridgeClientOptions = {},
): BridgeClientHandle {
  const options =
    typeof authenticatedOrOptions === "boolean"
      ? { ...maybeOptions, authenticated: authenticatedOrOptions }
      : authenticatedOrOptions;
  const authenticated = options.authenticated === true;
  const url = normalizeBridgeUrl(
    options.url ?? options.bridgeUrl ?? options.wsUrl,
  );
  const storage = options.storage ?? getDefaultStorage();

  const [state, setState] = useState<BridgeClientState>(() => {
    if (!storage) return createBridgeInitialState();
    const persisted = getPersistedBridgeSession(storage, url);
    return createBridgeInitialState(persisted);
  });
  const stateRef = useRef(state);
  const socketRef = useRef<WebSocket | null>(null);
  const reconnectTimerRef = useRef<number | null>(null);
  const reconnectAttemptRef = useRef(0);
  const mountedRef = useRef(false);
  const dirtyRef = useRef(false);
  const lastPersistAtRef = useRef(0);

  const commitState = useCallback((next: BridgeClientState) => {
    stateRef.current = next;
    setState(next);
  }, []);

  const clearReconnectTimer = useCallback(() => {
    if (reconnectTimerRef.current !== null) {
      window.clearTimeout(reconnectTimerRef.current);
      reconnectTimerRef.current = null;
    }
  }, []);

  const persistNow = useCallback(
    (force = false) => {
      if (!storage) return;
      const now = Date.now();
      if (!force && now - lastPersistAtRef.current < BRIDGE_PERSIST_INTERVAL_MS) {
        return;
      }
      const persisted = toPersistedBridgeSession(stateRef.current.snapshot);
      try {
        const key = getSessionStorageKey(url);
        if (persisted) {
          storage.setItem(
            key,
            JSON.stringify({
              loaded_workout_name: persisted.loadedWorkoutName,
              loaded_steps: persisted.loadedSteps,
              loaded_route: persisted.loadedRoute,
              live_history: persisted.liveHistory,
            }),
          );
        } else {
          storage.removeItem(key);
        }
        lastPersistAtRef.current = now;
        dirtyRef.current = false;
      } catch {
        dirtyRef.current = true;
      }
    },
    [storage, url],
  );

  const disconnect = useCallback(() => {
    clearReconnectTimer();
    const socket = socketRef.current;
    socketRef.current = null;
    if (socket) {
      socket.onopen = null;
      socket.onclose = null;
      socket.onmessage = null;
      socket.onerror = null;
      if (
        socket.readyState === WebSocket.CONNECTING ||
        socket.readyState === WebSocket.OPEN
      ) {
        socket.close();
      }
    }
    const next = {
      ...stateRef.current,
      snapshot: {
        ...stateRef.current.snapshot,
        connected: false,
      },
    };
    commitState(next);
  }, [clearReconnectTimer, commitState]);

  const connectRef = useRef<(() => void) | null>(null);

  const scheduleReconnect = useCallback(() => {
    clearReconnectTimer();
    if (!mountedRef.current) return;
    const attempt = reconnectAttemptRef.current;
    const delay = Math.min(
      BRIDGE_RECONNECT_BASE_MS * 2 ** attempt,
      BRIDGE_RECONNECT_MAX_MS,
    );
    reconnectAttemptRef.current = attempt + 1;
    reconnectTimerRef.current = window.setTimeout(() => {
      reconnectTimerRef.current = null;
      connectRef.current?.();
    }, delay);
  }, [clearReconnectTimer]);

  useEffect(() => {
    mountedRef.current = true;

    if (!authenticated) {
      disconnect();
      return () => {
        mountedRef.current = false;
        clearReconnectTimer();
      };
    }

    const connect = () => {
      clearReconnectTimer();
      if (socketRef.current?.readyState === WebSocket.OPEN) return;

      let socket: WebSocket;
      try {
        socket = options.WebSocketFactory
          ? options.WebSocketFactory()
          : new WebSocket(url);
      } catch {
        scheduleReconnect();
        return;
      }
      socketRef.current = socket;

      socket.onopen = () => {
        reconnectAttemptRef.current = 0;
        clearReconnectTimer();
        commitState({
          ...stateRef.current,
          snapshot: {
            ...stateRef.current.snapshot,
            connected: true,
          },
        });
      };

      socket.onmessage = (message: MessageEvent<string>) => {
        try {
          const parsed: unknown = JSON.parse(String(message.data));
          if (
            !parsed ||
            typeof parsed !== "object" ||
            !("type" in parsed)
          ) {
            return;
          }
          const event = parsed as BridgeEvent;
          const previousSnapshot = stateRef.current.snapshot;
          const transition = applyBridgeEvent(
            stateRef.current,
            event,
            Date.now(),
          );
          commitState(transition.state);
          if (transition.persistDirty) {
            const immediate =
              event.type === "session_state" ||
              event.type === "ride_saved" ||
              (event.type === "telemetry" &&
                isStateTransition(previousSnapshot, event));
            if (immediate) {
              persistNow(true);
            } else {
              dirtyRef.current = true;
            }
          }
        } catch {
          return;
        }
      };

      socket.onclose = () => {
        if (socketRef.current === socket) socketRef.current = null;
        commitState({
          ...stateRef.current,
          snapshot: {
            ...stateRef.current.snapshot,
            connected: false,
          },
        });
        scheduleReconnect();
      };

      socket.onerror = () => {
        // onclose will schedule the reconnect.
      };
    };
    connectRef.current = connect;
    connect();

    const persistInterval = window.setInterval(() => {
      if (dirtyRef.current) persistNow(false);
    }, BRIDGE_PERSIST_INTERVAL_MS);

    return () => {
      mountedRef.current = false;
      clearReconnectTimer();
      window.clearInterval(persistInterval);
      persistNow(true);
      disconnect();
      connectRef.current = null;
    };
  }, [
    authenticated,
    clearReconnectTimer,
    commitState,
    disconnect,
    options.WebSocketFactory,
    persistNow,
    scheduleReconnect,
    url,
  ]);

  const send = useCallback(
    (command: BridgeCommand): boolean => {
      const socket = socketRef.current;
      if (!socket || socket.readyState !== WebSocket.OPEN) return false;
      try {
        socket.send(JSON.stringify(command));
      } catch {
        return false;
      }

      const transition = prepareBridgeCommand(
        stateRef.current,
        command,
        true,
        Date.now(),
      );
      const isLoadCommand =
        command.type === "load_workout" || command.type === "load_route";
      const next = {
        ...transition.state,
        pendingCommands: isLoadCommand
          ? [command]
          : command.type === "discard"
            ? []
            : transition.state.pendingCommands,
      };
      commitState(next);
      if (transition.persistDirty) {
        persistNow(true);
      }
      return true;
    },
    [commitState, persistNow],
  );

  const clearSavedRide = useCallback(() => {
    if (!stateRef.current.snapshot.lastSaved) return false;
    commitState({
      ...stateRef.current,
      snapshot: {
        ...stateRef.current.snapshot,
        lastSaved: null,
      },
    });
    return true;
  }, [commitState]);

  const clearSummaryPreview = useCallback(() => {
    if (!stateRef.current.snapshot.summaryPreview) return false;
    commitState({
      ...stateRef.current,
      snapshot: {
        ...stateRef.current.snapshot,
        summaryPreview: null,
      },
    });
    return true;
  }, [commitState]);

  const clearError = useCallback(() => {
    if (!stateRef.current.snapshot.lastError) return false;
    commitState({
      ...stateRef.current,
      snapshot: {
        ...stateRef.current.snapshot,
        lastError: null,
      },
    });
    return true;
  }, [commitState]);

  const retryConnection = useCallback(() => {
    clearReconnectTimer();
    if (authenticated) connectRef.current?.();
  }, [authenticated, clearReconnectTimer]);

  return {
    connected: state.snapshot.connected,
    snapshot: state.snapshot,
    state,
    url,
    send,
    sendCommand: send,
    clearSavedRide,
    clearSummaryPreview,
    clearError,
    disconnect,
    retryConnection,
  };
}
