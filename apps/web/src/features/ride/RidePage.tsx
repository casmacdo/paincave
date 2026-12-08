import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type {
  BridgeCommand,
  RouteImageryManifest,
} from "@paincave/contracts";
import { FinishRideModal } from "../../components/FinishRideModal";
import { useBridgeClient } from "../../bridge/useBridgeClient";
import {
  playCountdownBeep,
  playTransitionChime,
} from "../../lib/audioCues";
import { LiveHudCards } from "./LiveHudCards";
import { LiveWorkoutChart } from "./LiveWorkoutChart";
import {
  RideTransportControls,
  type RideMode,
} from "./RideTransportControls";
import {
  WorkoutPickerDrawer,
  type WorkoutPickerItem,
} from "./WorkoutPickerDrawer";
import {
  RoutePickerDrawer,
  type RoutePickerItem,
} from "./RoutePickerDrawer";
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
  audioEnabled = true,
  imageryManifest,
}: RidePageProps) {
  const { t } = useTranslation();
  const bridge = useBridgeClient({
    authenticated,
    url: bridgeUrl,
  });
  const telemetry = bridge.snapshot.telemetry;
  const route = bridge.snapshot.loadedRoute;
  const steps = bridge.snapshot.loadedSteps;
  const [simDifficulty, setSimDifficulty] = useState(
    route?.trainer_difficulty_pct ?? 100,
  );
  const [mode, setMode] = useState<RideMode>(
    telemetry?.mode === "slope"
      ? "sim"
      : telemetry?.mode === "erg"
        ? "erg"
        : "erg",
  );
  const [manualWatts, setManualWatts] = useState(200);
  const [manualGrade, setManualGrade] = useState(2);
  const [manualResistance, setManualResistance] = useState(25);
  const [workoutPickerOpen, setWorkoutPickerOpen] = useState(false);
  const [routePickerOpen, setRoutePickerOpen] = useState(false);
  const [finishOpen, setFinishOpen] = useState(false);
  const promptedRideUuidRef = useRef<string | null>(null);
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
    if (!("wakeLock" in navigator)) return;
    const navigatorWithWakeLock =
      navigator as Navigator & WakeLockNavigator;
    let released = false;
    navigatorWithWakeLock.wakeLock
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
      setFinishOpen(true);
    }
  }, [telemetry]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
      event.preventDefault();
      const direction = event.key === "ArrowUp" ? 1 : -1;

      if (mode === "erg" || telemetry?.mode === "erg") {
        const bias = telemetry?.erg_bias_pct ?? 100;
        const next = Math.max(
          50,
          Math.min(150, bias + direction * 5),
        );
        bridge.send({
          type: "set_erg_bias",
          bias_pct: next,
        });
        return;
      }

      if (mode === "sim" || telemetry?.mode === "slope") {
        const grade = Math.max(
          -10,
          Math.min(
            20,
            (telemetry?.target_grade_pct ?? manualGrade) + direction,
          ),
        );
        setManualGrade(grade);
        bridge.send({
          type: "set_manual_target",
          mode: "slope",
          watts: null,
          grade_pct: grade,
          resistance_pct: null,
        });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [bridge, manualGrade, mode, telemetry]);

  const changeMode = (nextMode: RideMode) => {
    setMode(nextMode);
    if (nextMode === "erg") {
      bridge.send({ type: "clear_manual_target" });
      bridge.send({
        type: "set_route_mode",
        sim_mode: false,
        trainer_difficulty_pct: null,
      });
    } else if (nextMode === "sim") {
      bridge.send({
        type: "set_route_mode",
        sim_mode: true,
        trainer_difficulty_pct: simDifficulty,
      });
    } else {
      bridge.send({
        type: "set_manual_target",
        mode: "erg",
        watts: manualWatts,
        grade_pct: null,
        resistance_pct: null,
      });
    }
  };

  const workoutItems: WorkoutPickerItem[] =
    bridge.snapshot.loadedWorkoutName
      ? [
          {
            id: "loaded-workout",
            name: bridge.snapshot.loadedWorkoutName,
          },
        ]
      : [];
  const routeItems: RoutePickerItem[] =
    route
      ? [
          {
            id: "loaded-route",
            name: route.name,
          },
        ]
      : [];

  const autoPaused = telemetry?.state === "auto_paused";
  const textCue = telemetry?.text_cue?.trim();
  const virtualGrade =
    mode === "sim" || telemetry?.mode === "slope"
      ? telemetry?.target_grade_pct ??
        telemetry?.grade_pct ??
        manualGrade
      : telemetry?.target_grade_pct ??
        telemetry?.grade_pct ??
        null;

  return (
    <main
      className="destination trainer-workspace"
      data-testid="ride-page"
    >
      <header className="destination-header">
        <p className="eyebrow">{t("nav.trainer")}</p>
        <h1>{t("ride.title")}</h1>
        <p>
          {bridge.connected
            ? t("ride.connected")
            : t("ride.disconnected")}
        </p>
      </header>

      <div className="grid gap-4">
        <RideTransportControls
          telemetry={telemetry}
          mode={mode}
          onModeChange={changeMode}
          send={bridge.send}
          onFinish={() => setFinishOpen(true)}
          onOpenWorkoutPicker={() => setWorkoutPickerOpen(true)}
          onOpenRoutePicker={() => setRoutePickerOpen(true)}
        />

        <div
          data-testid="auto-pause-banner"
          role="status"
          className={
            autoPaused
              ? "rounded-xl border border-amber-400 bg-amber-100 px-4 py-3 text-amber-950"
              : "rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-4 py-3"
          }
        >
          <strong>
            {autoPaused
              ? t("ride.auto_pause_active")
              : t("ride.auto_pause_ready")}
          </strong>
          <span className="ml-2 text-sm text-[var(--pc-muted)]">
            {t("ride.auto_pause_hint")}
          </span>
        </div>

        <div
          data-testid="text-cue-banner"
          role="status"
          className="rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-4 py-3"
        >
          {textCue || t("ride.no_text_cue")}
        </div>

        <LiveHudCards telemetry={telemetry} />

        {route ? (
          <VirtualRideView
            route={route}
            imageryManifest={imageryManifest}
            distanceM={telemetry?.distance_m}
            speedKph={telemetry?.speed_kph}
            bearingDeg={telemetry?.bearing_deg}
            gradePct={virtualGrade}
            height={360}
          />
        ) : null}

        <label className="grid gap-2 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-4 py-3">
          <span className="flex items-center justify-between text-sm">
            <span>{t("ride.sim_difficulty")}</span>
            <strong>{simDifficulty}%</strong>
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

        {mode === "manual" ? (
          <section
            className="grid gap-3 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4 md:grid-cols-3"
            data-testid="manual-controls"
          >
            <label className="grid gap-1 text-sm">
              <span>{t("ride.manual_watts")}</span>
              <input
                type="number"
                min="0"
                max="2500"
                value={manualWatts}
                onChange={(event) => {
                  const watts = Math.max(
                    0,
                    Math.min(2500, Number(event.currentTarget.value)),
                  );
                  setManualWatts(watts);
                  bridge.send({
                    type: "set_manual_target",
                    mode: "erg",
                    watts,
                    grade_pct: null,
                    resistance_pct: null,
                  } satisfies BridgeCommand);
                }}
              />
            </label>
            {route ? (
              <label className="grid gap-1 text-sm">
                <span>{t("ride.manual_grade")}</span>
                <input
                  type="number"
                  min="-10"
                  max="20"
                  value={manualGrade}
                  onChange={(event) => {
                    const grade = Math.max(
                      -10,
                      Math.min(20, Number(event.currentTarget.value)),
                    );
                    setManualGrade(grade);
                    bridge.send({
                      type: "set_manual_target",
                      mode: "slope",
                      watts: null,
                      grade_pct: grade,
                      resistance_pct: null,
                    });
                  }}
                />
              </label>
            ) : null}
            <label className="grid gap-1 text-sm">
              <span>{t("ride.manual_resistance")}</span>
              <input
                type="number"
                min="0"
                max="100"
                value={manualResistance}
                onChange={(event) => {
                  const resistance = Math.max(
                    0,
                    Math.min(100, Number(event.currentTarget.value)),
                  );
                  setManualResistance(resistance);
                  bridge.send({
                    type: "set_manual_target",
                    mode: "resistance",
                    watts: null,
                    grade_pct: null,
                    resistance_pct: resistance,
                  });
                }}
              />
            </label>
          </section>
        ) : null}

        <div className="grid gap-4 lg:grid-cols-2">
          <LiveWorkoutChart
            steps={steps}
            liveHistory={bridge.snapshot.liveHistory}
            liveWatts={telemetry?.watts ?? null}
            liveTargetWatts={telemetry?.target_watts ?? null}
            height={220}
            interactive
          />
        </div>
      </div>

      <WorkoutPickerDrawer
        open={workoutPickerOpen}
        items={workoutItems}
        loadedWorkoutName={bridge.snapshot.loadedWorkoutName}
        onClose={() => setWorkoutPickerOpen(false)}
        onSelect={() => setWorkoutPickerOpen(false)}
      />
      <RoutePickerDrawer
        open={routePickerOpen}
        items={routeItems}
        loadedRouteName={route?.name}
        onClose={() => setRoutePickerOpen(false)}
        onSelect={() => setRoutePickerOpen(false)}
      />
      <FinishRideModal
        open={finishOpen}
        bridge={bridge}
        retryTimeoutMs={8000}
        onClose={() => setFinishOpen(false)}
      />
    </main>
  );
}
