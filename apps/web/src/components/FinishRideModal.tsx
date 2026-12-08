import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { BridgeCommand } from "@paincave/contracts";
import type { BridgeSnapshot } from "../bridge/bridgeState";
import { LiveWorkoutChart } from "../features/ride/LiveWorkoutChart";
import { formatClock } from "../features/ride/powerZones";

export const FINISH_UPLOAD_RETRY_TIMEOUT_MS = 8000;
export const RETRY_UPLOAD_TIMEOUT_MS = FINISH_UPLOAD_RETRY_TIMEOUT_MS;

export interface FinishRideBridge {
  snapshot?: BridgeSnapshot;
  send?: (command: BridgeCommand) => boolean;
  sendCommand?: (command: BridgeCommand) => boolean;
  clearSavedRide?: () => boolean;
}

export interface FinishRideModalProps {
  open?: boolean;
  bridge?: FinishRideBridge;
  snapshot?: BridgeSnapshot;
  sendCommand?: (command: BridgeCommand) => boolean;
  ftpWatts?: number;
  retryTimeoutMs?: number;
  stravaConnected?: boolean;
  onClose: () => void;
  onViewActivity?: (rideUuid: string) => void;
}

type FinishPhase =
  | { type: "review" }
  | { type: "saving" }
  | { type: "error"; message: string }
  | { type: "result"; rideUuid: string };

function readSendFunction(
  props: FinishRideModalProps,
): ((command: BridgeCommand) => boolean) | null {
  return (
    props.sendCommand ??
    props.bridge?.send ??
    props.bridge?.sendCommand ??
    null
  );
}

export function FinishRideModal({
  open = true,
  bridge,
  snapshot: snapshotOverride,
  sendCommand,
  ftpWatts = 250,
  retryTimeoutMs = FINISH_UPLOAD_RETRY_TIMEOUT_MS,
  stravaConnected = false,
  onClose,
  onViewActivity,
}: FinishRideModalProps) {
  const { t } = useTranslation();
  const snapshot = snapshotOverride ?? bridge?.snapshot;
  const summary = snapshot?.summaryPreview?.summary ?? null;
  const initialName =
    summary?.name ??
    snapshot?.loadedWorkoutName ??
    "";
  const [name, setName] = useState(initialName);
  const [nameEdited, setNameEdited] = useState(false);
  const [rpe, setRpe] = useState<number | null>(null);
  const [feel, setFeel] = useState<number | null>(null);
  const [notes, setNotes] = useState("");
  const [uploadStrava, setUploadStrava] = useState(stravaConnected);
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [phase, setPhase] = useState<FinishPhase>({ type: "review" });
  const timeoutRef = useRef<number | null>(null);
  const baselineSavedUuidRef = useRef(snapshot?.lastSaved?.rideUuid ?? null);
  const hasReceivedSavedRef = useRef(false);

  const send = readSendFunction({
    open,
    bridge,
    snapshot: snapshotOverride,
    sendCommand,
    retryTimeoutMs,
    stravaConnected,
    onClose,
    onViewActivity,
  });

  const clearTimeoutGuard = () => {
    if (timeoutRef.current !== null) {
      window.clearTimeout(timeoutRef.current);
      timeoutRef.current = null;
    }
  };

  const startTimeoutGuard = () => {
    clearTimeoutGuard();
    timeoutRef.current = window.setTimeout(() => {
      timeoutRef.current = null;
      setPhase({
        type: "error",
        message: t("finish_ride.timeout"),
      });
    }, retryTimeoutMs);
  };

  useEffect(() => {
    if (!nameEdited && snapshot?.summaryPreview?.summary.name) {
      setName(snapshot.summaryPreview.summary.name);
    }
  }, [nameEdited, snapshot?.summaryPreview?.summary.name]);

  useEffect(() => {
    if (!snapshot?.lastSaved) return;
    const rideUuid = snapshot.lastSaved.rideUuid;
    if (
      !hasReceivedSavedRef.current &&
      baselineSavedUuidRef.current === rideUuid
    ) {
      return;
    }
    if (phase.type === "saving" || phase.type === "review") {
      hasReceivedSavedRef.current = true;
      clearTimeoutGuard();
      setPhase({ type: "result", rideUuid });
    }
  }, [phase.type, snapshot?.lastSaved]);

  useEffect(() => {
    if (phase.type !== "saving" || !snapshot?.lastError) return;
    clearTimeoutGuard();
    setPhase({ type: "error", message: snapshot.lastError });
  }, [phase.type, snapshot?.lastError]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      clearTimeoutGuard();
    };
  }, [onClose]);

  if (!open) return null;

  const saveRide = () => {
    if (!send) {
      setPhase({
        type: "error",
        message: t("finish_ride.bridge_unavailable"),
      });
      return;
    }
    const sent = send({
      type: "stop_and_save",
      name: name.trim().length > 0 ? name.trim() : null,
      rpe,
      feel,
      notes: notes.trim().length > 0 ? notes.trim() : null,
      upload_strava: uploadStrava,
    });
    if (!sent) {
      setPhase({
        type: "error",
        message: t("finish_ride.send_failed"),
      });
      return;
    }
    setPhase({ type: "saving" });
    startTimeoutGuard();
  };

  const retryUpload = () => {
    if (!send) {
      setPhase({
        type: "error",
        message: t("finish_ride.bridge_unavailable"),
      });
      return;
    }
    const sent = send({ type: "retry_uploads" });
    if (!sent) {
      setPhase({
        type: "error",
        message: t("finish_ride.send_failed"),
      });
      return;
    }
    setPhase({ type: "saving" });
    startTimeoutGuard();
  };

  const closeAndClear = () => {
    bridge?.clearSavedRide?.();
    onClose();
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={t("finish_ride.title")}
      className="fixed inset-0 z-50 grid place-items-center bg-black/20 p-4"
      data-testid="finish-ride-modal"
    >
      <section className="max-h-[90vh] w-full max-w-2xl overflow-y-auto rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-5 shadow-xl">
        <div className="mb-4 flex items-center justify-between">
          <h2 className="text-xl font-semibold">{t("finish_ride.title")}</h2>
          {phase.type !== "saving" ? (
            <button
              type="button"
              className="min-h-11 rounded-xl border border-[var(--pc-border)] px-4"
              onClick={closeAndClear}
            >
              {t("common.cancel")}
            </button>
          ) : null}
        </div>

        {phase.type === "saving" ? (
          <div className="py-8 text-center" aria-live="polite">
            <p className="text-sm text-[var(--pc-muted)]">
              {t("finish_ride.saving")}
            </p>
          </div>
        ) : phase.type === "result" ? (
          <div className="space-y-4" aria-live="polite">
            <p className="font-medium text-[var(--pc-text)]">
              {snapshot?.lastSaved?.uploadStatus === "queued"
                ? t("finish_ride.saved_queued")
                : snapshot?.lastSaved?.uploadStatus === "failed"
                  ? t("finish_ride.saved_failed")
                  : t("finish_ride.saved")}
            </p>
            {snapshot?.lastUploadUpdate?.error ? (
              <p className="notice notice-error" role="alert">
                {snapshot.lastUploadUpdate.error}
              </p>
            ) : null}
            <div className="flex flex-wrap gap-2">
              {snapshot?.lastSaved?.uploadStatus === "failed" ? (
                <button
                  type="button"
                  className="pc-btn"
                  onClick={retryUpload}
                >
                  {t("finish_ride.retry")}
                </button>
              ) : null}
              {onViewActivity ? (
                <button
                  type="button"
                  className="primary-button px-5"
                  onClick={() => onViewActivity(phase.rideUuid)}
                >
                  {t("finish_ride.view_activity")}
                </button>
              ) : null}
              <button
                type="button"
                className="pc-btn"
                onClick={closeAndClear}
              >
                {t("finish_ride.close")}
              </button>
            </div>
          </div>
        ) : (
          <div className="space-y-4">
            {summary ? (
              <div className="grid grid-cols-3 gap-2 sm:grid-cols-6">
                <div className="pc-inset p-2">
                  <div className="pc-hud-label">{t("ride.elapsed")}</div>
                  <strong className="text-sm tabular-nums">{formatClock(summary.duration_s)}</strong>
                </div>
                <div className="pc-inset p-2">
                  <div className="pc-hud-label">NP / Avg</div>
                  <strong className="text-sm tabular-nums">
                    {summary.np_watts ?? summary.avg_power ?? "—"} W
                  </strong>
                </div>
                <div className="pc-inset p-2">
                  <div className="pc-hud-label">TSS / IF</div>
                  <strong className="text-sm tabular-nums">
                    {Math.round(summary.tss)}
                    {summary.intensity_factor ? ` · ${summary.intensity_factor.toFixed(2)}` : ""}
                  </strong>
                </div>
                <div className="pc-inset p-2">
                  <div className="pc-hud-label">{t("ride.heart_rate")}</div>
                  <strong className="text-sm tabular-nums">
                    {summary.avg_hr ?? "—"} / {summary.max_hr ?? "—"}
                  </strong>
                </div>
                <div className="pc-inset p-2">
                  <div className="pc-hud-label">kJ</div>
                  <strong className="text-sm tabular-nums">{Math.round(summary.work_kj)}</strong>
                </div>
                <div className="pc-inset p-2">
                  <div className="pc-hud-label">{t("ride.distance")}</div>
                  <strong className="text-sm tabular-nums">
                    {typeof summary.distance_m === "number"
                      ? `${(summary.distance_m / 1000).toFixed(1)} km`
                      : "—"}
                  </strong>
                </div>
              </div>
            ) : null}
            {snapshot && (snapshot.loadedSteps.length > 0 || snapshot.liveHistory.length > 1) ? (
              <LiveWorkoutChart
                steps={snapshot.loadedSteps}
                liveHistory={snapshot.liveHistory}
                ftpWatts={ftpWatts}
                height={110}
                compact
                interactive={false}
              />
            ) : null}
            {summary && summary.peaks.length > 0 ? (
              <div className="flex flex-wrap gap-1.5">
                {summary.peaks
                  .filter((peak) => [5, 60, 300, 1200].includes(peak.duration_s))
                  .map((peak) => (
                    <span key={peak.duration_s} className="pc-pill text-xs tabular-nums">
                      {peak.duration_s < 60 ? `${peak.duration_s}s` : `${peak.duration_s / 60}m`}: {peak.watts} W
                    </span>
                  ))}
              </div>
            ) : null}
            {phase.type === "error" ? (
              <p className="notice notice-error" role="alert">
                {phase.message}
              </p>
            ) : null}
            <label className="grid gap-1 text-sm">
              <span className="font-medium">{t("finish_ride.name")}</span>
              <input
                value={name}
                onChange={(event) => {
                  setNameEdited(true);
                  setName(event.target.value);
                }}
                className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-white px-3"
              />
            </label>

            <fieldset className="grid gap-2">
              <legend className="text-sm font-medium">
                {t("finish_ride.rpe")}
              </legend>
              <div className="flex flex-wrap gap-1">
                {Array.from({ length: 10 }, (_, index) => index + 1).map(
                  (value) => (
                    <button
                      type="button"
                      key={value}
                      aria-pressed={rpe === value}
                      className={
                        rpe === value
                          ? "min-h-11 min-w-11 rounded-lg bg-[var(--pc-green)] text-white"
                          : "min-h-11 min-w-11 rounded-lg border border-[var(--pc-border)]"
                      }
                      onClick={() => setRpe(value)}
                    >
                      {value}
                    </button>
                  ),
                )}
                <button
                  type="button"
                  aria-label={t("finish_ride.clear_rpe")}
                  className="min-h-11 rounded-lg border border-[var(--pc-border)] px-3"
                  onClick={() => setRpe(null)}
                >
                  {t("finish_ride.unset")}
                </button>
              </div>
            </fieldset>

            <fieldset className="grid gap-2">
              <legend className="text-sm font-medium">
                {t("finish_ride.feel")}
              </legend>
              <div className="flex flex-wrap gap-1">
                {Array.from({ length: 5 }, (_, index) => index + 1).map(
                  (value) => (
                    <button
                      type="button"
                      key={value}
                      aria-pressed={feel === value}
                      className={
                        feel === value
                          ? "min-h-11 min-w-11 rounded-lg bg-[var(--pc-green)] text-white"
                          : "min-h-11 min-w-11 rounded-lg border border-[var(--pc-border)]"
                      }
                      onClick={() => setFeel(value)}
                    >
                      {value}
                    </button>
                  ),
                )}
                <button
                  type="button"
                  aria-label={t("finish_ride.clear_feel")}
                  className="min-h-11 rounded-lg border border-[var(--pc-border)] px-3"
                  onClick={() => setFeel(null)}
                >
                  {t("finish_ride.unset")}
                </button>
              </div>
            </fieldset>

            <label className="grid gap-1 text-sm">
              <span className="font-medium">{t("finish_ride.notes")}</span>
              <textarea
                value={notes}
                onChange={(event) => setNotes(event.target.value)}
                className="min-h-20 rounded-xl border border-[var(--pc-border)] bg-white px-3 py-2"
              />
            </label>

            {stravaConnected ? (
              <label className="flex items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={uploadStrava}
                  onChange={(event) => setUploadStrava(event.currentTarget.checked)}
                />
                <span>{t("finish_ride.upload_strava")}</span>
              </label>
            ) : null}

            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  className="primary-button px-5"
                  onClick={saveRide}
                >
                  {t("finish_ride.save")}
                </button>
                {phase.type === "error" ? (
                  <button
                    type="button"
                    className="pc-btn"
                    onClick={retryUpload}
                  >
                    {t("finish_ride.retry")}
                  </button>
                ) : null}
              </div>
              {confirmDiscard ? (
                <div className="flex items-center gap-1">
                  <button
                    type="button"
                    className="pc-btn pc-btn-danger pc-btn-sm"
                    onClick={() => {
                      send?.({ type: "discard" });
                      setConfirmDiscard(false);
                      onClose();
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
              )}
            </div>
          </div>
        )}
      </section>
    </div>
  );
}
