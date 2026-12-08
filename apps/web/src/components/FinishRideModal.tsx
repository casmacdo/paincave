import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import type { BridgeCommand } from "@paincave/contracts";
import type { BridgeSnapshot } from "../bridge/bridgeState";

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
  retryTimeoutMs = FINISH_UPLOAD_RETRY_TIMEOUT_MS,
  stravaConnected = false,
  onClose,
  onViewActivity,
}: FinishRideModalProps) {
  const { t } = useTranslation();
  const snapshot = snapshotOverride ?? bridge?.snapshot;
  const initialName =
    snapshot?.summaryPreview?.summary.name ??
    snapshot?.loadedWorkoutName ??
    "";
  const [name, setName] = useState(initialName);
  const [nameEdited, setNameEdited] = useState(false);
  const [rpe, setRpe] = useState<number | null>(null);
  const [feel, setFeel] = useState<number | null>(null);
  const [notes, setNotes] = useState("");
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
      upload_strava: stravaConnected,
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
      <section className="w-full max-w-lg rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-5 shadow-xl">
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
            <p>{t("finish_ride.saved")}</p>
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
              className="min-h-11 rounded-xl border border-[var(--pc-border)] px-4"
              onClick={closeAndClear}
            >
              {t("finish_ride.close")}
            </button>
          </div>
        ) : (
          <div className="space-y-4">
            {phase.type === "error" ? (
              <p className="rounded-xl border border-[var(--pc-rust)] p-3 text-sm text-[var(--pc-rust)]" role="alert">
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
                  className="min-h-11 rounded-xl border border-[var(--pc-border)] px-4"
                  onClick={retryUpload}
                >
                  {t("finish_ride.retry")}
                </button>
              ) : null}
            </div>
          </div>
        )}
      </section>
    </div>
  );
}
