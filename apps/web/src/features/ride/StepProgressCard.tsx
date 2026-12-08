import { useTranslation } from "react-i18next";

import type { FlattenedStep } from "@paincave/contracts";
import type { BridgeTelemetry } from "../../bridge/bridgeState";
import { formatClock } from "./powerZones";

export interface StepProgressCardProps {
  telemetry: BridgeTelemetry | null;
  steps: readonly FlattenedStep[];
}

export function StepProgressCard({ telemetry, steps }: StepProgressCardProps) {
  const { t } = useTranslation();
  const autoPaused = telemetry?.state === "auto_paused";
  const textCue = telemetry?.text_cue?.trim() || null;
  const openEndedRoute = Boolean(
    telemetry?.synthetic_route && (telemetry.total_steps ?? 0) <= 1,
  );
  const totalSteps = telemetry?.total_steps ?? steps.length;
  const currentIndex = telemetry?.step_index ?? 0;
  const currentStep = steps[currentIndex] ?? null;
  const nextStep = !openEndedRoute ? steps[currentIndex + 1] ?? null : null;
  const hasStepProgress = !openEndedRoute && totalSteps > 0;

  if (!autoPaused && !textCue && !hasStepProgress) {
    return null;
  }

  const stepDuration = currentStep?.duration_s ?? Math.max(1, (telemetry?.step_elapsed_s ?? 0) + (telemetry?.step_remaining_s ?? 0));
  const stepElapsed = telemetry?.step_elapsed_s ?? 0;
  const progressPct = Math.max(0, Math.min(100, (stepElapsed / Math.max(1, stepDuration)) * 100));
  const currentLabel = telemetry?.step_label?.trim() || currentStep?.label || t("ride.ready");
  const nextWatts = nextStep?.watts_start ?? nextStep?.watts_end ?? null;

  return (
    <section className="pc-card grid gap-3" data-testid="step-progress-card">
      {autoPaused ? (
        <div
          data-testid="auto-pause-banner"
          role="status"
          className="notice notice-warning m-0 font-medium"
        >
          <strong>{t("ride.auto_pause_active")}</strong>{" "}
          <span>{t("ride.auto_pause_hint")}</span>
        </div>
      ) : null}

      {textCue ? (
        <div
          data-testid="text-cue-banner"
          role="status"
          className="pc-inset text-sm text-[var(--pc-text)]"
        >
          {textCue}
        </div>
      ) : null}

      {hasStepProgress ? (
        <div className="grid gap-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-baseline gap-2">
              <strong className="text-sm text-[var(--pc-text)]">{currentLabel}</strong>
              <span className="text-xs text-[var(--pc-text-muted)]">
                {t("ride.step_counter", {
                  current: Math.min(totalSteps, currentIndex + 1),
                  total: totalSteps,
                })}
              </span>
            </div>
            {nextStep ? (
              <span className="pc-pill text-xs" data-testid="step-up-next">
                {nextWatts !== null
                  ? t("ride.up_next_watts", {
                      label: nextStep.label,
                      duration: formatClock(nextStep.duration_s),
                      watts: nextWatts,
                    })
                  : t("ride.up_next_simple", {
                      label: nextStep.label,
                      duration: formatClock(nextStep.duration_s),
                    })}
              </span>
            ) : null}
          </div>
          <div className="pc-step-progress-track">
            <div
              className="pc-step-progress-fill"
              style={{ width: `${progressPct.toFixed(1)}%` }}
            />
          </div>
        </div>
      ) : null}
    </section>
  );
}
