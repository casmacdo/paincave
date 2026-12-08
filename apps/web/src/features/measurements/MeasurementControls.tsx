import { useTranslation } from "react-i18next";
import type { LiveStreamKind } from "@paincave/contracts";

import type {
  HrvMeasurementStatusLike,
  LiveStreamStatusLike,
} from "./polarHrv";

export interface MeasurementControlsProps {
  hrv: HrvMeasurementStatusLike;
  live: LiveStreamStatusLike;
  statusLabel: string;
  durationS: number;
  heartRate: boolean;
  rrIntervals: boolean;
  ecg: boolean;
  accelerometer: boolean;
  saving: boolean;
  saved: boolean;
  saveError: string | null;
  onDurationChange: (duration: number) => void;
  onHeartRateChange: (checked: boolean) => void;
  onRrIntervalsChange: (checked: boolean) => void;
  onEcgChange: (checked: boolean) => void;
  onAccelerometerChange: (checked: boolean) => void;
  onStartStreams: (streams: LiveStreamKind[]) => void;
  onStopStreams: (streams: LiveStreamKind[]) => void;
  onStartHrv: (duration: number) => void;
  onCancelHrv: () => void;
  onRetrySave: () => void;
}

export function MeasurementControls({
  hrv,
  live,
  statusLabel,
  durationS,
  heartRate,
  rrIntervals,
  ecg,
  accelerometer,
  saving,
  saved,
  saveError,
  onDurationChange,
  onHeartRateChange,
  onRrIntervalsChange,
  onEcgChange,
  onAccelerometerChange,
  onStartStreams,
  onStopStreams,
  onStartHrv,
  onCancelHrv,
  onRetrySave,
}: MeasurementControlsProps) {
  const { t } = useTranslation();
  const streams: LiveStreamKind[] = [];
  if (heartRate) streams.push("heart_rate");
  if (rrIntervals) streams.push("rr_intervals");
  if (ecg) streams.push("ecg");
  if (accelerometer) streams.push("accelerometer");
  const allStreams: LiveStreamKind[] = [
    "heart_rate",
    "rr_intervals",
    "ecg",
    "accelerometer",
  ];

  return (
    <section className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold">
          {t("measurements.polar_title")}
        </h2>
        <span
          className="rounded-full bg-[var(--pc-inset)] px-3 py-1 text-xs"
          data-testid="polar-hrv-status"
        >
          {statusLabel}
        </span>
      </div>
      <div className="mt-4 grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">
            {t("measurements.current_hr")}
          </p>
          <strong>
            {(live.recent_hr_bpm ?? []).at(-1) ?? "--"} bpm
          </strong>
        </div>
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">
            {t("measurements.last_rr")}
          </p>
          <strong>
            {(live.recent_rr_ms ?? []).at(-1) ?? "--"} ms
          </strong>
        </div>
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">RMSSD</p>
          <strong>{hrv.rmssd_ms ?? "--"} ms</strong>
        </div>
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">
            {t("measurements.rr_count")}
          </p>
          <strong>{hrv.rr_count ?? 0}</strong>
        </div>
      </div>
      <div className="mt-4 flex flex-wrap items-center gap-2">
        <label className="text-sm text-[var(--pc-muted)]">
          {t("measurements.duration")}
          <select
            className="ml-2 rounded-lg border border-[var(--pc-border)] bg-[var(--pc-card)] px-2 py-2"
            value={durationS}
            onChange={(event) =>
              onDurationChange(Number(event.target.value))
            }
          >
            {[60, 120, 300, 600, 900].map((duration) => (
              <option key={duration} value={duration}>
                {duration / 60} {t("common.minutes")}
              </option>
            ))}
          </select>
        </label>
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={heartRate}
            onChange={(event) =>
              onHeartRateChange(event.target.checked)
            }
            data-testid="stream-heart-rate"
          />
          {t("measurements.stream_hr")}
        </label>
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={rrIntervals}
            onChange={(event) =>
              onRrIntervalsChange(event.target.checked)
            }
            data-testid="stream-rr"
          />
          RR
        </label>
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={ecg}
            onChange={(event) => onEcgChange(event.target.checked)}
            data-testid="stream-ecg"
          />
          ECG
        </label>
        <label className="flex items-center gap-2 text-sm">
          <input
            type="checkbox"
            checked={accelerometer}
            onChange={(event) =>
              onAccelerometerChange(event.target.checked)
            }
            data-testid="stream-acc"
          />
          ACC
        </label>
        <button
          type="button"
          className="rounded-lg border border-[var(--pc-border)] px-3 py-2 text-sm disabled:cursor-not-allowed disabled:opacity-50"
          disabled={streams.length === 0}
          onClick={() => onStartStreams(streams)}
          data-testid="start-live-streams"
        >
          {t("measurements.start_live")}
        </button>
        <button
          type="button"
          className="rounded-lg border border-[var(--pc-border)] px-3 py-2 text-sm"
          onClick={() => onStopStreams(allStreams)}
          data-testid="stop-live-streams"
        >
          {t("measurements.stop_live")}
        </button>
        {hrv.phase === "measuring" ? (
          <>
            <strong>{hrv.remaining_s ?? 0}s</strong>
            <span className="text-sm text-[var(--pc-muted)]">
              {hrv.rr_count ?? 0} {t("measurements.rr_count")}
            </span>
            <button
              type="button"
              className="rounded-lg bg-[var(--pc-rust)] px-3 py-2 text-sm text-white"
              onClick={onCancelHrv}
              data-testid="cancel-polar-hrv"
            >
              {t("common.cancel")}
            </button>
          </>
        ) : (
          <button
            type="button"
            className="rounded-lg bg-[var(--pc-green)] px-3 py-2 text-sm text-white"
            onClick={() => onStartHrv(durationS)}
            data-testid="start-polar-hrv"
          >
            {t("measurements.start")}
          </button>
        )}
      </div>
      {saveError ? (
        <div
          className="mt-4 flex items-center justify-between gap-3 rounded-xl border border-[var(--pc-rust)] p-3"
          role="alert"
          data-testid="polar-hrv-save-error"
        >
          <span className="text-sm">{saveError}</span>
          <button
            type="button"
            className="rounded-lg border border-[var(--pc-border)] px-3 py-2 text-sm disabled:opacity-50"
            disabled={saving}
            onClick={onRetrySave}
            data-testid="retry-polar-hrv-save"
          >
            {t("measurements.retry")}
          </button>
        </div>
      ) : null}
      {saved ? (
        <p
          className="mt-3 text-sm text-[var(--pc-green)]"
          role="status"
          data-testid="polar-hrv-saved"
        >
          {t("measurements.saved")}
        </p>
      ) : null}
    </section>
  );
}
