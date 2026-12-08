import { useTranslation } from "react-i18next";
import type { LiveStreamKind } from "@paincave/contracts";

import { formatClock } from "../ride/powerZones";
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
  const anyLiveRunning = Boolean(
    live.hr_running || live.rr_running || live.ecg_running || live.acc_running,
  );

  return (
    <section className="pc-card">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h2 className="text-base font-semibold text-[var(--pc-text)]">
          {t("measurements.polar_title")}
        </h2>
        <span className="pc-pill" data-testid="polar-hrv-status">
          {statusLabel}
        </span>
      </div>

      {/* 5 KPI Tiles */}
      <div className="mt-4 grid grid-cols-2 gap-2.5 sm:grid-cols-3 lg:grid-cols-5">
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
            {t("measurements.current_hr")}
          </p>
          <strong className="mt-1 block text-xl tabular-nums">
            {(live.recent_hr_bpm ?? []).at(-1) ?? "—"}{" "}
            <span className="text-xs font-normal text-[var(--pc-muted)]">
              bpm
            </span>
          </strong>
        </div>

        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
            {t("measurements.last_rr")}
          </p>
          <strong className="mt-1 block text-xl tabular-nums">
            {(live.recent_rr_ms ?? []).at(-1) ?? "—"}{" "}
            <span className="text-xs font-normal text-[var(--pc-muted)]">
              ms
            </span>
          </strong>
        </div>

        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
            RMSSD
          </p>
          <strong className="mt-1 block text-xl tabular-nums">
            {typeof hrv.rmssd_ms === "number"
              ? Math.round(hrv.rmssd_ms)
              : "—"}{" "}
            <span className="text-xs font-normal text-[var(--pc-muted)]">
              ms
            </span>
          </strong>
          <p className="mt-0.5 text-[11px] text-[var(--pc-muted)]">
            {hrv.rr_count ?? 0} {t("measurements.rr_count")}
          </p>
        </div>

        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
            {t("measurements.ecg_status")}
          </p>
          <strong className="mt-1 block text-lg">
            {live.ecg_running
              ? t("measurements.streaming")
              : t("measurements.idle")}
          </strong>
        </div>

        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
            {t("measurements.battery")}
          </p>
          <strong className="mt-1 block text-xl tabular-nums">
            {typeof live.battery_pct === "number"
              ? `${Math.round(live.battery_pct)}%`
              : "—"}
          </strong>
        </div>
      </div>

      {/* Controls */}
      <div className="mt-4 flex flex-wrap items-center gap-3 border-t border-[var(--pc-border)] pt-4">
        <label className="flex items-center gap-2 text-sm text-[var(--pc-muted)]">
          <span>{t("measurements.duration")}</span>
          <select
            className="min-h-9 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-2.5 text-sm text-[var(--pc-text)]"
            value={durationS}
            onChange={(event) => onDurationChange(Number(event.target.value))}
          >
            {[60, 120, 300, 600, 900].map((duration) => (
              <option key={duration} value={duration}>
                {duration / 60} {t("common.minutes")}
              </option>
            ))}
          </select>
        </label>

        {hrv.phase === "measuring" ? (
          <div className="flex items-center gap-2">
            <strong className="text-base tabular-nums text-[var(--pc-accent)]">
              {formatClock(hrv.remaining_s ?? 0)}
            </strong>
            <button
              type="button"
              className="btn-danger min-h-9"
              onClick={onCancelHrv}
              data-testid="cancel-polar-hrv"
            >
              {t("common.cancel")}
            </button>
          </div>
        ) : (
          <button
            type="button"
            className="btn-primary min-h-9"
            onClick={() => onStartHrv(durationS)}
            data-testid="start-polar-hrv"
          >
            {t("measurements.start")}
          </button>
        )}

        <div className="ml-auto flex flex-wrap items-center gap-3">
          <label className="flex items-center gap-1.5 text-xs">
            <input
              type="checkbox"
              checked={heartRate}
              onChange={(event) => onHeartRateChange(event.target.checked)}
              data-testid="stream-heart-rate"
            />
            {t("measurements.stream_hr")}
          </label>
          <label className="flex items-center gap-1.5 text-xs">
            <input
              type="checkbox"
              checked={rrIntervals}
              onChange={(event) => onRrIntervalsChange(event.target.checked)}
              data-testid="stream-rr"
            />
            RR
          </label>
          <label className="flex items-center gap-1.5 text-xs">
            <input
              type="checkbox"
              checked={ecg}
              onChange={(event) => onEcgChange(event.target.checked)}
              data-testid="stream-ecg"
            />
            ECG
          </label>
          <label className="flex items-center gap-1.5 text-xs">
            <input
              type="checkbox"
              checked={accelerometer}
              onChange={(event) => onAccelerometerChange(event.target.checked)}
              data-testid="stream-acc"
            />
            ACC
          </label>
          <button
            type="button"
            className="btn-secondary min-h-9 px-3 text-xs disabled:cursor-not-allowed disabled:opacity-50"
            disabled={streams.length === 0}
            onClick={() => onStartStreams(streams)}
            data-testid="start-live-streams"
          >
            {t("measurements.start_live")}
          </button>
          <button
            type="button"
            className="btn-secondary min-h-9 px-3 text-xs disabled:cursor-not-allowed disabled:opacity-50"
            disabled={!anyLiveRunning}
            onClick={() => onStopStreams(allStreams)}
            data-testid="stop-live-streams"
          >
            {t("measurements.stop_live")}
          </button>
        </div>
      </div>

      {saveError ? (
        <div
          className="mt-4 flex items-center justify-between gap-3 rounded-xl border border-[var(--pc-rust)] bg-[var(--pc-rust-soft)] p-3"
          role="alert"
          data-testid="polar-hrv-save-error"
        >
          <span className="text-sm text-[var(--pc-rust)]">{saveError}</span>
          <button
            type="button"
            className="btn-secondary min-h-9 px-3 text-xs disabled:opacity-50"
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
          className="mt-3 text-sm text-[var(--pc-accent)]"
          role="status"
          data-testid="polar-hrv-saved"
        >
          {t("measurements.saved")}
        </p>
      ) : null}
    </section>
  );
}
