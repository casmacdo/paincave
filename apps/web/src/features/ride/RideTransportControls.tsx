import { useTranslation } from "react-i18next";

import type { BridgeCommand } from "@paincave/contracts";
import type { BridgeTelemetry } from "../../bridge/bridgeState";

export type RideMode = "erg" | "sim" | "manual";

export interface RideTransportControlsProps {
  telemetry: BridgeTelemetry | null;
  mode: RideMode;
  onModeChange: (mode: RideMode) => void;
  send: (command: BridgeCommand) => boolean;
  onFinish: () => void;
  onOpenWorkoutPicker: () => void;
  onOpenRoutePicker: () => void;
}

export function RideTransportControls({
  telemetry,
  mode,
  onModeChange,
  send,
  onFinish,
  onOpenWorkoutPicker,
  onOpenRoutePicker,
}: RideTransportControlsProps) {
  const { t } = useTranslation();
  const state = telemetry?.state ?? "idle";
  const canPause =
    state === "running" || state === "auto_paused";
  const canResume = state === "paused";
  const canStart =
    state === "idle" ||
    state === "armed";

  return (
    <section
      className="flex flex-wrap items-center gap-2"
      data-testid="ride-transport-controls"
      aria-label={t("ride.transport")}
    >
      <div className="inline-flex rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-1">
        {(["erg", "sim", "manual"] as const).map((option) => (
          <button
            type="button"
            key={option}
            className={
              mode === option
                ? "min-h-9 rounded-lg bg-[var(--pc-inset)] px-3 text-sm font-semibold"
                : "min-h-9 rounded-lg px-3 text-sm text-[var(--pc-muted)]"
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
          className="primary-button px-5"
          onClick={() => {
            send({ type: "start" });
          }}
        >
          {t("ride.start")}
        </button>
      ) : null}
      {canPause ? (
        <button
          type="button"
          className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-4"
          onClick={() => {
            send({ type: "pause" });
          }}
        >
          {t("ride.pause")}
        </button>
      ) : null}
      {canResume ? (
        <button
          type="button"
          className="primary-button px-5"
          onClick={() => {
            send({ type: "resume" });
          }}
        >
          {t("ride.resume")}
        </button>
      ) : null}
      {state !== "idle" ? (
        <button
          type="button"
          className="min-h-11 rounded-xl border border-[var(--pc-rust)] px-4 text-[var(--pc-rust)]"
          onClick={onFinish}
        >
          {t("ride.finish")}
        </button>
      ) : null}

      <button
        type="button"
        className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-4"
        onClick={onOpenWorkoutPicker}
      >
        {t("ride.workout_picker")}
      </button>
      <button
        type="button"
        className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-4"
        onClick={onOpenRoutePicker}
      >
        {t("ride.route_picker")}
      </button>
    </section>
  );
}
