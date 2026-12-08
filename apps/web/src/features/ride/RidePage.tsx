import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { BridgeCommand, RouteImageryManifest } from "@paincave/contracts";
import { useOptionalSharedBridge } from "../../bridge/BridgeContext";
import { useBridgeClient } from "../../bridge/useBridgeClient";
import { FinishRideModal } from "../../components/FinishRideModal";
import { useAthlete } from "../../context/AthleteContext";
import { playCountdownBeep, playTransitionChime } from "../../lib/audioCues";
import { LiveHudCards } from "./LiveHudCards";
import { LiveWorkoutChart } from "./LiveWorkoutChart";
import { RouteInlinePicker, WorkoutInlinePicker } from "./RideInlinePickers";
import { RideTransportControls, type RideMode } from "./RideTransportControls";
import { StepProgressCard } from "./StepProgressCard";
import { VirtualRideView } from "./virtual/VirtualRideView";

interface WakeLockSentinel {
  release: () => Promise<void>;
}

interface WakeLockNavigator {
  wakeLock?: {
    request: (type: "screen") => Promise<WakeLockSentinel>;
  };
}

export interface RidePageProps {
  authenticated?: boolean;
  bridgeUrl?: string;
  audioEnabled?: boolean;
  imageryManifest?: RouteImageryManifest | null;
}

export function RidePage({
  authenticated = true,
  bridgeUrl,
  audioEnabled: initialAudio = true,
  imageryManifest,
}: RidePageProps) {
  const { t } = useTranslation();
  const sharedBridge = useOptionalSharedBridge();
  const localBridge = useBridgeClient({
    authenticated: !sharedBridge && authenticated,
    url: bridgeUrl,
  });
  const bridge = sharedBridge ?? localBridge;
  const athlete = useAthlete();

  const telemetry = bridge.snapshot.telemetry;
  const route = bridge.snapshot.loadedRoute;
  const steps = bridge.snapshot.loadedSteps;
  const routePos = bridge.snapshot.routePosition;

  const [simDifficulty, setSimDifficulty] = useState(
    route?.trainer_difficulty_pct ?? 100,
  );
  const [mode, setMode] = useState<RideMode>(
    telemetry?.mode === "slope" ? "sim" : "erg",
  );
  const [manualWatts, setManualWatts] = useState(200);
  const [manualGrade, setManualGrade] = useState(2);
  const [manualResistance, setManualResistance] = useState(25);
  const [workoutPickerOpen, setWorkoutPickerOpen] = useState(false);
  const [routePickerOpen, setRoutePickerOpen] = useState(false);
  const [loadingSelection, setLoadingSelection] = useState(false);
  const [finishOpen, setFinishOpen] = useState(false);
  const [audioEnabled, setAudioEnabled] = useState(initialAudio);
  const [fullscreen, setFullscreen] = useState(false);

  const promptedRideUuidRef = useRef<string | null>(null);
  const defaultRouteLoadedRef = useRef(false);
  const wakeLockRef = useRef<WakeLockSentinel | null>(null);
  const lastCueStepRef = useRef<number | null>(null);
  const lastCountdownRef = useRef<number | null>(null);

  useEffect(() => {
    if (route) {
      setSimDifficulty(route.trainer_difficulty_pct);
      if (telemetry?.mode === "slope") setMode("sim");
    }
  }, [route, telemetry?.mode]);

  useEffect(() => {
    if (
      !sharedBridge ||
      !bridge.connected ||
      defaultRouteLoadedRef.current ||
      route ||
      steps.length > 0 ||
      (telemetry && telemetry.state !== "idle")
    ) {
      return;
    }
    if (!athlete.defaultRouteId) return;
    defaultRouteLoadedRef.current = true;
    void sharedBridge.launchRouteOnTrainer(athlete.defaultRouteId, {
      simMode: true,
      difficultyPct: 100,
    });
  }, [sharedBridge, bridge.connected, route, steps.length, telemetry, athlete.defaultRouteId]);

  useEffect(() => {
    if (!("wakeLock" in navigator)) return;
    const nav = navigator as Navigator & WakeLockNavigator;
    let released = false;
    nav.wakeLock
      ?.request("screen")
      .then((sentinel) => {
        if (released) {
          void sentinel.release();
          return;
        }
        wakeLockRef.current = sentinel;
      })
      .catch(() => undefined);
    return () => {
      released = true;
      const sentinel = wakeLockRef.current;
      wakeLockRef.current = null;
      if (sentinel) void sentinel.release();
    };
  }, []);

  useEffect(() => {
    if (!audioEnabled || telemetry?.state !== "running") return;
    if (telemetry.synthetic_route && telemetry.total_steps <= 1) return;
    if (
      telemetry.step_remaining_s >= 1 &&
      telemetry.step_remaining_s <= 3 &&
      lastCountdownRef.current !== telemetry.step_remaining_s
    ) {
      lastCountdownRef.current = telemetry.step_remaining_s;
      playCountdownBeep();
    }
    const previousStep = lastCueStepRef.current;
    if (previousStep !== null && previousStep !== telemetry.step_index) {
      lastCountdownRef.current = null;
      playTransitionChime();
    }
    lastCueStepRef.current = telemetry.step_index;
  }, [audioEnabled, telemetry]);

  useEffect(() => {
    if (
      telemetry?.state === "completed" &&
      telemetry.ride_uuid &&
      promptedRideUuidRef.current !== telemetry.ride_uuid
    ) {
      promptedRideUuidRef.current = telemetry.ride_uuid;
      bridge.send({ type: "request_ride_summary" });
      setFinishOpen(true);
    }
  }, [bridge, telemetry]);

  const openFinishModal = useCallback(() => {
    if (telemetry?.state === "running" || telemetry?.state === "auto_paused") {
      bridge.send({ type: "pause" });
    }
    bridge.send({ type: "request_ride_summary" });
    setFinishOpen(true);
  }, [bridge, telemetry?.state]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (finishOpen) return;
      const target = event.target as HTMLElement | null;
      const tag = target?.tagName?.toUpperCase();
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target?.isContentEditable) {
        return;
      }

      if (event.key === "Escape" && fullscreen) {
        setFullscreen(false);
        return;
      }
      if (event.key === "m" || event.key === "M") {
        setAudioEnabled((prev) => !prev);
        return;
      }
      if (event.key === "f" || event.key === "F") {
        setFullscreen((prev) => !prev);
        return;
      }
      if (event.key === " ") {
        event.preventDefault();
        const st = telemetry?.state ?? "idle";
        if (st === "running" || st === "auto_paused") bridge.send({ type: "pause" });
        else if (st === "paused") bridge.send({ type: "resume" });
        else if (st === "idle" || st === "armed") bridge.send({ type: "start" });
        return;
      }
      if (event.key === "ArrowRight") {
        event.preventDefault();
        bridge.send({ type: "skip_step" });
        return;
      }
      if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
      event.preventDefault();
      const direction = event.key === "ArrowUp" ? 1 : -1;

      if (mode === "sim" && route) {
        const nextDiff = Math.max(10, Math.min(100, simDifficulty + direction * 5));
        setSimDifficulty(nextDiff);
        bridge.send({
          type: "set_route_mode",
          sim_mode: true,
          trainer_difficulty_pct: nextDiff,
        });
        return;
      }

      const bias = telemetry?.erg_bias_pct ?? 100;
      const nextBias = Math.max(50, Math.min(150, bias + direction * 5));
      bridge.send({ type: "set_erg_bias", bias_pct: nextBias });
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [bridge, finishOpen, fullscreen, mode, route, simDifficulty, telemetry]);

  const changeMode = (nextMode: RideMode) => {
    if (nextMode === "sim" && !route) return;
    setMode(nextMode);
    if (nextMode === "erg") {
      bridge.send({ type: "clear_manual_target" });
      if (steps.length <= 1) {
        bridge.send({
          type: "set_manual_target",
          mode: "erg",
          watts: Math.round(athlete.ftpWatts * 0.65),
          grade_pct: null,
          resistance_pct: null,
        });
      }
      bridge.send({
        type: "set_route_mode",
        sim_mode: false,
        trainer_difficulty_pct: null,
      });
    } else if (nextMode === "sim") {
      bridge.send({ type: "clear_manual_target" });
      bridge.send({
        type: "set_route_mode",
        sim_mode: true,
        trainer_difficulty_pct: simDifficulty,
      });
    }
  };

  const returnToAutomatic = () => {
    bridge.send({ type: "clear_manual_target" });
    setMode(route && steps.length <= 1 ? "sim" : "erg");
  };

  const virtualDistance = routePos?.distance_m ?? telemetry?.distance_m ?? null;
  const virtualSpeed = routePos?.speed_kph ?? telemetry?.speed_kph ?? null;
  const virtualBearing = routePos?.bearing_deg ?? telemetry?.bearing_deg ?? null;
  const virtualGrade =
    routePos?.grade_pct ??
    telemetry?.target_grade_pct ??
    telemetry?.grade_pct ??
    (mode === "sim" ? manualGrade : null);

  const workoutSurface = (
    <div className="grid gap-3">
      <LiveWorkoutChart
        steps={steps}
        liveHistory={bridge.snapshot.liveHistory}
        liveWatts={telemetry?.watts ?? null}
        liveTargetWatts={telemetry?.target_watts ?? null}
        ftpWatts={athlete.ftpWatts}
        stepIndex={telemetry?.step_index ?? null}
        stepElapsedS={telemetry?.step_elapsed_s ?? null}
        elapsedS={telemetry?.elapsed_s ?? null}
        height={240}
        interactive
      />
      <StepProgressCard telemetry={telemetry} steps={steps} />
    </div>
  );

  const virtualSurface = route ? (
    <VirtualRideView
      route={route}
      imageryManifest={imageryManifest}
      distanceM={virtualDistance}
      speedKph={virtualSpeed}
      bearingDeg={virtualBearing}
      gradePct={virtualGrade}
      height={380}
    />
  ) : null;

  return (
    <div
      className={fullscreen ? "pc-fullscreen-hud grid gap-4" : "grid gap-4"}
      data-testid="ride-page"
    >
      <RideTransportControls
        telemetry={telemetry}
        mode={mode}
        hasRoute={Boolean(route)}
        audioEnabled={audioEnabled}
        fullscreen={fullscreen}
        workoutPickerOpen={workoutPickerOpen}
        routePickerOpen={routePickerOpen}
        onModeChange={changeMode}
        send={bridge.send}
        onFinish={openFinishModal}
        onToggleAudio={() => setAudioEnabled((prev) => !prev)}
        onToggleFullscreen={() => setFullscreen((prev) => !prev)}
        onToggleWorkoutPicker={() => {
          setRoutePickerOpen(false);
          setWorkoutPickerOpen((prev) => !prev);
        }}
        onToggleRoutePicker={() => {
          setWorkoutPickerOpen(false);
          setRoutePickerOpen((prev) => !prev);
        }}
      />

      <WorkoutInlinePicker
        open={workoutPickerOpen}
        loading={loadingSelection}
        onClose={() => setWorkoutPickerOpen(false)}
        onSelect={async (workout) => {
          if (!sharedBridge) {
            setWorkoutPickerOpen(false);
            return;
          }
          setLoadingSelection(true);
          try {
            await sharedBridge.launchWorkoutOnTrainer(workout.id, {
              workoutName: workout.name,
            });
            setWorkoutPickerOpen(false);
          } finally {
            setLoadingSelection(false);
          }
        }}
      />

      <RouteInlinePicker
        open={routePickerOpen}
        loading={loadingSelection}
        onClose={() => setRoutePickerOpen(false)}
        onSelect={async (selectedRoute) => {
          if (!sharedBridge) {
            setRoutePickerOpen(false);
            return;
          }
          setLoadingSelection(true);
          try {
            await sharedBridge.launchRouteOnTrainer(selectedRoute.id, {
              simMode: true,
              difficultyPct: simDifficulty,
            });
            setMode("sim");
            setRoutePickerOpen(false);
          } finally {
            setLoadingSelection(false);
          }
        }}
      />

      <LiveHudCards
        telemetry={telemetry}
        ftpWatts={athlete.ftpWatts}
        weightKg={athlete.weightKg}
        routePosition={routePos}
      />

      {mode === "sim" && route ? (
        <>
          {virtualSurface}
          <label className="pc-card grid gap-2">
            <span className="flex items-center justify-between text-sm">
              <span>{t("ride.sim_difficulty")}</span>
              <strong className="tabular-nums">{simDifficulty}%</strong>
            </span>
            <input
              type="range"
              min="10"
              max="100"
              step="1"
              value={simDifficulty}
              aria-label={t("ride.sim_difficulty")}
              onChange={(event) => {
                const next = Number(event.currentTarget.value);
                setSimDifficulty(next);
                bridge.send({
                  type: "set_route_mode",
                  sim_mode: true,
                  trainer_difficulty_pct: next,
                });
              }}
            />
          </label>
          {steps.length > 0 ? workoutSurface : null}
        </>
      ) : (
        <>
          {workoutSurface}
          {virtualSurface}
        </>
      )}

      {mode === "manual" ? (
        <section className="pc-card grid gap-3" data-testid="manual-controls">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2 className="pc-h2 m-0">{t("ride.mode_manual")}</h2>
            <button
              type="button"
              className="pc-btn pc-btn-sm"
              onClick={returnToAutomatic}
            >
              {t("ride.return_automatic")}
            </button>
          </div>
          <div className="grid gap-3 md:grid-cols-3">
            <div className="flex items-end gap-2">
              <label className="grid flex-1 gap-1 text-sm">
                <span className="text-xs text-[var(--pc-text-muted)]">
                  {t("ride.manual_watts")}
                </span>
                <input
                  type="number"
                  min="0"
                  max="2500"
                  value={manualWatts}
                  onChange={(event) =>
                    setManualWatts(Math.max(0, Math.min(2500, Number(event.currentTarget.value))))
                  }
                  className="rounded-lg border border-[var(--pc-border)] px-3 py-1.5"
                />
              </label>
              <button
                type="button"
                className="pc-btn pc-btn-primary pc-btn-sm"
                onClick={() =>
                  bridge.send({
                    type: "set_manual_target",
                    mode: "erg",
                    watts: manualWatts,
                    grade_pct: null,
                    resistance_pct: null,
                  } satisfies BridgeCommand)
                }
              >
                {t("ride.set_target")}
              </button>
            </div>

            <div className="flex items-end gap-2">
              <label className="grid flex-1 gap-1 text-sm">
                <span className="text-xs text-[var(--pc-text-muted)]">
                  {t("ride.manual_grade")}
                </span>
                <input
                  type="number"
                  min="-10"
                  max="20"
                  step="0.5"
                  value={manualGrade}
                  onChange={(event) =>
                    setManualGrade(Math.max(-10, Math.min(20, Number(event.currentTarget.value))))
                  }
                  className="rounded-lg border border-[var(--pc-border)] px-3 py-1.5"
                />
              </label>
              <button
                type="button"
                className="pc-btn pc-btn-primary pc-btn-sm"
                onClick={() =>
                  bridge.send({
                    type: "set_manual_target",
                    mode: "slope",
                    watts: null,
                    grade_pct: manualGrade,
                    resistance_pct: null,
                  })
                }
              >
                {t("ride.set_target")}
              </button>
            </div>

            <div className="flex items-end gap-2">
              <label className="grid flex-1 gap-1 text-sm">
                <span className="text-xs text-[var(--pc-text-muted)]">
                  {t("ride.manual_resistance")}
                </span>
                <input
                  type="number"
                  min="0"
                  max="100"
                  value={manualResistance}
                  onChange={(event) =>
                    setManualResistance(Math.max(0, Math.min(100, Number(event.currentTarget.value))))
                  }
                  className="rounded-lg border border-[var(--pc-border)] px-3 py-1.5"
                />
              </label>
              <button
                type="button"
                className="pc-btn pc-btn-primary pc-btn-sm"
                onClick={() =>
                  bridge.send({
                    type: "set_manual_target",
                    mode: "resistance",
                    watts: null,
                    grade_pct: null,
                    resistance_pct: manualResistance,
                  })
                }
              >
                {t("ride.set_target")}
              </button>
            </div>
          </div>
        </section>
      ) : null}

      <FinishRideModal
        open={finishOpen}
        bridge={bridge}
        ftpWatts={athlete.ftpWatts}
        retryTimeoutMs={8000}
        onClose={() => setFinishOpen(false)}
      />
    </div>
  );
}
