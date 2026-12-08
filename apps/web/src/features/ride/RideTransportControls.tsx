import { useState } from "react";
import { useTranslation } from "react-i18next";

import type { BridgeCommand } from "@paincave/contracts";
import type { BridgeTelemetry } from "../../bridge/bridgeState";

export type RideMode = "erg" | "sim" | "manual";

export interface RideTransportControlsProps {
  telemetry: BridgeTelemetry | null;
  mode: RideMode;
  hasRoute: boolean;
  audioEnabled: boolean;
  fullscreen: boolean;
  workoutPickerOpen: boolean;
  routePickerOpen: boolean;
  onModeChange: (mode: RideMode) => void;
  send: (command: BridgeCommand) => boolean;
  onFinish: () => void;
  onToggleAudio: () => void;
  onToggleFullscreen: () => void;
  onToggleWorkoutPicker: () => void;
  onToggleRoutePicker: () => void;
}

export function RideTransportControls({
  telemetry,
  mode,
  hasRoute,
  audioEnabled,
  fullscreen,
  workoutPickerOpen,
  routePickerOpen,
  onModeChange,
  send,
  onFinish,
  onToggleAudio,
  onToggleFullscreen,
  onToggleWorkoutPicker,
  onToggleRoutePicker,
}: RideTransportControlsProps) {
  const { t } = useTranslation();
  const [confirmDiscard, setConfirmDiscard] = useState(false);

  const state = telemetry?.state ?? "idle";
  const canPause = state === "running" || state === "auto_paused";
  const canResume = state === "paused";
  const canStart = state === "idle" || state === "armed";
  const canFinish =
    state === "running" ||
    state === "paused" ||
    state === "auto_paused" ||
    state === "completed";
  const inWorkoutSteps = (telemetry?.total_steps ?? 0) > 1;
  const ergBias = telemetry?.erg_bias_pct ?? 100;

  const adjustBias = (delta: number) => {
    const next = Math.max(50, Math.min(150, ergBias + delta));
    send({ type: "set_erg_bias", bias_pct: next });
  };

  return (
    <section
      className="pc-card flex flex-wrap items-center justify-between gap-3"
      data-testid="ride-transport-controls"
      aria-label={t("ride.transport")}
    >
      <div className="flex flex-wrap items-center gap-2">
        <div className="pc-segmented" role="group" aria-label={t("ride.mode_selector")}>
          {(["erg", "sim", "manual"] as const).map((option) => (
            <button
              type="button"
              key={option}
              disabled={option === "sim" && !hasRoute}
              className={
                mode === option ? "pc-segment-btn active" : "pc-segment-btn"
              }
              aria-pressed={mode === option}
              onClick={() => onModeChange(option)}
            >
              {t(`ride.mode_${option}`)}
            </button>
          ))}
        </div>

        {canStart ? (
          <button
            type="button"
            className="pc-btn-primary"
            onClick={() => send({ type: "start" })}
          >
            {t("ride.start")}
          </button>
        ) : null}
        {canPause ? (
          <button
            type="button"
            className="pc-btn"
            onClick={() => send({ type: "pause" })}
          >
            {t("ride.pause")}
          </button>
        ) : null}
        {canResume ? (
          <button
            type="button"
            className="pc-btn-primary"
            onClick={() => send({ type: "resume" })}
          >
            {t("ride.resume")}
          </button>
        ) : null}

        {inWorkoutSteps && (canPause || canResume) ? (
          <div className="inline-flex items-center gap-1">
            <button
              type="button"
              className="pc-btn pc-btn-sm"
              onClick={() => send({ type: "prev_step" })}
            >
              {t("ride.prev_step")}
            </button>
            <button
              type="button"
              className="pc-btn pc-btn-sm"
              onClick={() => send({ type: "skip_step" })}
            >
              {t("ride.skip_step")}
            </button>
            <button
              type="button"
              className="pc-btn pc-btn-sm"
              onClick={() => send({ type: "extend_step", seconds: 30 })}
            >
              +30s
            </button>
          </div>
        ) : null}

        {mode === "erg" ? (
          <div
            className="inline-flex items-center gap-1 rounded-lg border border-[var(--pc-border)] bg-[var(--pc-inset)] px-1.5 py-0.5"
            aria-label={t("ride.erg_bias")}
          >
            <button
              type="button"
              className="pc-btn pc-btn-ghost pc-btn-sm px-2"
              onClick={() => adjustBias(-5)}
            >
              −5%
            </button>
            <span className="px-1 text-xs font-semibold tabular-nums text-[var(--pc-text)]">
              {ergBias}%
            </span>
            <button
              type="button"
              className="pc-btn pc-btn-ghost pc-btn-sm px-2"
              onClick={() => adjustBias(5)}
            >
              +5%
            </button>
          </div>
        ) : null}

        {state === "completed" && hasRoute ? (
          <button
            type="button"
            className="pc-btn"
            onClick={() => send({ type: "continue_on_route" })}
          >
            {t("ride.continue_on_route")}
          </button>
        ) : null}

        {canFinish ? (
          <button
            type="button"
            className="pc-btn pc-btn-danger"
            onClick={onFinish}
          >
            {t("ride.finish")}
          </button>
        ) : null}

        {state === "armed" ? (
          <button
            type="button"
            className="pc-btn pc-btn-sm"
            onClick={() => send({ type: "discard" })}
          >
            {t("ride.clear")}
          </button>
        ) : canFinish ? (
          confirmDiscard ? (
            <div className="inline-flex items-center gap-1">
              <button
                type="button"
                className="pc-btn pc-btn-danger pc-btn-sm"
                onClick={() => {
                  setConfirmDiscard(false);
                  send({ type: "discard" });
                }}
              >
                {t("ride.confirm_discard")}
              </button>
              <button
                type="button"
                className="pc-btn pc-btn-sm"
                onClick={() => setConfirmDiscard(false)}
              >
                {t("common.cancel")}
              </button>
            </div>
          ) : (
            <button
              type="button"
              className="pc-btn pc-btn-ghost pc-btn-sm"
              onClick={() => setConfirmDiscard(true)}
            >
              {t("ride.discard")}
            </button>
          )
        ) : null}
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          className="pc-btn pc-btn-sm"
          aria-expanded={workoutPickerOpen}
          onClick={onToggleWorkoutPicker}
        >
          {t("ride.workout_picker")}
        </button>
        <button
          type="button"
          className="pc-btn pc-btn-sm"
          aria-expanded={routePickerOpen}
          onClick={onToggleRoutePicker}
        >
          {t("ride.route_picker")}
        </button>
        <button
          type="button"
          className="pc-btn pc-btn-ghost pc-btn-sm"
          aria-pressed={audioEnabled}
          onClick={onToggleAudio}
        >
          {audioEnabled ? t("ride.audio_on") : t("ride.audio_off")}
        </button>
        <button
          type="button"
          className="pc-btn pc-btn-ghost pc-btn-sm"
          aria-pressed={fullscreen}
          onClick={onToggleFullscreen}
        >
          {fullscreen ? t("ride.exit_fullscreen") : t("ride.fullscreen")}
        </button>
      </div>
    </section>
  );
}
