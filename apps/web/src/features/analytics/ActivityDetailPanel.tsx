import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import type { RoutePayload } from "@paincave/contracts";

import { MapLibreMap } from "../ride/MapLibreMap";
import { haversineMeters } from "../ride/virtual/MapLibre3DFollow";
import { formatClock } from "../ride/powerZones";
import {
  formatActivityDistance,
  formatActivityElevation,
  formatActivityWeight,
} from "./activityFormatting";
import { rideFitDownloadUrl } from "./analyticsApi";
import type {
  RideDetailResponse,
  RideRecord,
  RideTimeseriesPoint,
  UnitSystem,
} from "./analyticsTypes";
import { RideTimeseriesChart } from "./RideTimeseriesChart";

export interface ActivityDetailPanelProps {
  record: RideRecord;
  detail?: RideDetailResponse | null;
  rideUuid: string;
  unitSystem: UnitSystem;
  title: string;
  notes: string;
  rpe: number | null;
  feel: number | null;
  saving: boolean;
  onTitleChange: (title: string) => void;
  onNotesChange: (notes: string) => void;
  onRpeChange: (rpe: number | null) => void;
  onFeelChange: (feel: number | null) => void;
  onSave: () => void;
  onDelete: () => void;
  onRetryStrava: () => void;
  onExtractRoute: () => void;
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null;
}

function numField(rec: Record<string, unknown>, key: string): number | null {
  const v = rec[key];
  return typeof v === "number" && Number.isFinite(v) ? v : null;
}

function strField(rec: Record<string, unknown>, key: string): string | null {
  const v = rec[key];
  return typeof v === "string" && v.trim().length > 0 ? v : null;
}

export function ActivityDetailPanel({
  record,
  detail,
  rideUuid,
  unitSystem,
  title,
  notes,
  rpe,
  feel,
  saving,
  onTitleChange,
  onNotesChange,
  onRpeChange,
  onFeelChange,
  onSave,
  onDelete,
  onRetryStrava,
  onExtractRoute,
}: ActivityDetailPanelProps) {
  const { t } = useTranslation();
  const [tsPoints, setTsPoints] = useState<RideTimeseriesPoint[]>([]);
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);

  const hasFitFile = Boolean(
    record.r2_fit_key ||
      (typeof record.fit_bytes === "number" && record.fit_bytes > 0),
  );

  const gpsRouteData = useMemo(() => {
    const valid = tsPoints.filter(
      (p) =>
        typeof p.lat_deg === "number" &&
        typeof p.lon_deg === "number" &&
        Number.isFinite(p.lat_deg) &&
        Number.isFinite(p.lon_deg),
    );
    if (valid.length < 2) return null;
    const points = valid.map((p) => ({
      lat_deg: p.lat_deg as number,
      lon_deg: p.lon_deg as number,
      elevation_m: p.elevation_m ?? 0,
    }));
    const cumDist: number[] = [0];
    let total = 0;
    for (let i = 1; i < points.length; i += 1) {
      const prev = points[i - 1]!;
      const cur = points[i]!;
      total += haversineMeters(prev.lat_deg, prev.lon_deg, cur.lat_deg, cur.lon_deg);
      cumDist.push(total);
    }
    const route: RoutePayload = {
      name: record.name ?? rideUuid,
      points,
      loop_route: false,
      sim_mode: true,
      trainer_difficulty_pct: 100,
    };
    return { route, cumDist };
  }, [record.name, rideUuid, tsPoints]);

  const hoverDistanceM =
    gpsRouteData && hoverIdx !== null && gpsRouteData.cumDist[hoverIdx] !== undefined
      ? gpsRouteData.cumDist[hoverIdx]
      : null;

  const peaks = useMemo(() => {
    if (!Array.isArray(detail?.peaks)) return [];
    return detail.peaks
      .filter(isRecord)
      .map((p) => ({
        durationS: numField(p, "duration_s"),
        watts: numField(p, "watts"),
      }))
      .filter(
        (p): p is { durationS: number; watts: number } =>
          p.durationS !== null && p.watts !== null,
      )
      .sort((a, b) => a.durationS - b.durationS);
  }, [detail?.peaks]);

  const laps = useMemo(() => {
    if (!Array.isArray(detail?.laps)) return [];
    return detail.laps.filter(isRecord).slice(0, 20);
  }, [detail?.laps]);

  const stravaStatus = record.strava_upload_status ?? null;

  return (
    <div className="grid min-w-0 gap-4 overflow-x-hidden">
      {/* KPI Summary Grid */}
      <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
            {t("activity.duration")}
          </p>
          <strong className="mt-1 block text-lg tabular-nums">
            {typeof record.duration_s === "number"
              ? formatClock(record.duration_s)
              : "—"}
          </strong>
        </div>
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
            {t("activity.distance")}
          </p>
          <strong className="mt-1 block text-lg tabular-nums">
            {formatActivityDistance(record.distance_m, unitSystem)}
          </strong>
        </div>
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
            {t("activity.power")}
          </p>
          <strong className="mt-1 block text-lg tabular-nums">
            {typeof record.avg_power === "number"
              ? `${Math.round(record.avg_power)} W`
              : "—"}
            {typeof record.np_watts === "number" ? (
              <span className="ml-1.5 text-xs font-normal text-[var(--pc-muted)]">
                NP {Math.round(record.np_watts)}
              </span>
            ) : null}
          </strong>
        </div>
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
            {t("activity.heart_rate")}
          </p>
          <strong className="mt-1 block text-lg tabular-nums">
            {typeof record.avg_hr === "number"
              ? `${Math.round(record.avg_hr)} bpm`
              : "—"}
          </strong>
        </div>
      </div>

      <div className="grid grid-cols-3 gap-2">
        <div className="rounded-xl border border-[var(--pc-border)] p-3">
          <p className="text-[11px] uppercase tracking-wide text-[var(--pc-muted)]">
            {t("activity.elevation")}
          </p>
          <strong className="mt-0.5 block text-sm tabular-nums">
            {formatActivityElevation(record.elevation_gain_m, unitSystem)}
          </strong>
        </div>
        <div className="rounded-xl border border-[var(--pc-border)] p-3">
          <p className="text-[11px] uppercase tracking-wide text-[var(--pc-muted)]">
            {t("activity.weight")}
          </p>
          <strong className="mt-0.5 block text-sm tabular-nums">
            {formatActivityWeight(record.weight_kg_snapshot, unitSystem)}
          </strong>
        </div>
        <div className="rounded-xl border border-[var(--pc-border)] p-3">
          <p className="text-[11px] uppercase tracking-wide text-[var(--pc-muted)]">
            TSS
          </p>
          <strong className="mt-0.5 block text-sm tabular-nums">
            {typeof record.tss === "number" ? Math.round(record.tss) : "—"}
          </strong>
        </div>
      </div>

      {/* Embedded Timeseries + GPS Map */}
      {rideUuid ? (
        <section className="grid min-w-0 gap-3 border-t border-[var(--pc-border)] pt-3">
          <h3 className="text-sm font-semibold text-[var(--pc-text)]">
            {t("analytics.timeseries")}
          </h3>
          <RideTimeseriesChart
            rideUuid={rideUuid}
            sport={record.sport}
            onPointsLoaded={setTsPoints}
            onHoverIndex={setHoverIdx}
            testId="modal-ride-timeseries"
          />
          {gpsRouteData ? (
            <MapLibreMap
              route={gpsRouteData.route}
              hoverDistanceM={hoverDistanceM}
              height={220}
            />
          ) : null}
        </section>
      ) : null}

      {/* Peak Power Pills */}
      {peaks.length > 0 ? (
        <section className="border-t border-[var(--pc-border)] pt-3">
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-[var(--pc-muted)]">
            {t("analytics.mmp")}
          </h3>
          <div className="flex flex-wrap gap-2">
            {peaks.map((peak) => (
              <span key={peak.durationS} className="pc-pill tabular-nums">
                {peak.durationS >= 60
                  ? `${Math.round(peak.durationS / 60)}m`
                  : `${peak.durationS}s`}
                : {Math.round(peak.watts)} W
              </span>
            ))}
          </div>
        </section>
      ) : null}

      {/* Laps Summary */}
      {laps.length > 0 ? (
        <section className="border-t border-[var(--pc-border)] pt-3">
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-[var(--pc-muted)]">
            {t("activity.laps")} ({laps.length})
          </h3>
          <div className="max-h-40 overflow-y-auto rounded-xl border border-[var(--pc-border)]">
            <table className="w-full text-left text-xs tabular-nums">
              <thead className="bg-[var(--pc-inset)] text-[var(--pc-muted)]">
                <tr>
                  <th className="px-2.5 py-1.5">#</th>
                  <th className="px-2.5 py-1.5">{t("activity.duration")}</th>
                  <th className="px-2.5 py-1.5">{t("activity.power")}</th>
                  <th className="px-2.5 py-1.5">{t("activity.heart_rate")}</th>
                </tr>
              </thead>
              <tbody>
                {laps.map((lap, idx) => {
                  const dur = numField(lap, "duration_s");
                  const pwr = numField(lap, "avg_power");
                  const hr = numField(lap, "avg_hr");
                  return (
                    <tr
                      key={strField(lap, "id") ?? idx}
                      className="border-t border-[var(--pc-border)]"
                    >
                      <td className="px-2.5 py-1.5">{idx + 1}</td>
                      <td className="px-2.5 py-1.5">
                        {dur !== null ? formatClock(dur) : "—"}
                      </td>
                      <td className="px-2.5 py-1.5">
                        {pwr !== null ? `${Math.round(pwr)} W` : "—"}
                      </td>
                      <td className="px-2.5 py-1.5">
                        {hr !== null ? `${Math.round(hr)} bpm` : "—"}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </section>
      ) : null}

      {/* Editable Metadata */}
      <div className="grid gap-3 border-t border-[var(--pc-border)] pt-3">
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("activity.name")}
          </span>
          <input
            type="text"
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
            value={title}
            onChange={(event) => onTitleChange(event.target.value)}
            data-testid="activity-name-input"
          />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("activity.notes")}
          </span>
          <textarea
            className="min-h-20 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 py-2 text-sm"
            value={notes}
            onChange={(event) => onNotesChange(event.target.value)}
            data-testid="activity-notes-input"
          />
        </label>
      </div>

      {/* RPE + Feel */}
      <div className="grid gap-3 sm:grid-cols-2">
        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <strong className="text-xs uppercase tracking-wide text-[var(--pc-muted)]">
              {t("activity.rpe")}
              {rpe !== null ? ` · ${rpe}/10` : ""}
            </strong>
            <button
              type="button"
              className="text-xs text-[var(--pc-rust)] hover:underline"
              onClick={() => onRpeChange(null)}
              data-testid="clear-rpe"
            >
              {t("activity.clear_rpe")}
            </button>
          </div>
          <div className="flex flex-wrap gap-1">
            {Array.from({ length: 10 }, (_, index) => index + 1).map(
              (value) => (
                <button
                  type="button"
                  key={value}
                  className={
                    rpe === value
                      ? "rounded-lg bg-[var(--pc-accent)] px-2.5 py-1 text-xs font-medium text-white"
                      : "rounded-lg border border-[var(--pc-border)] px-2.5 py-1 text-xs hover:bg-[var(--pc-inset)]"
                  }
                  aria-pressed={rpe === value}
                  onClick={() => onRpeChange(value)}
                  data-testid={`set-rpe-${value}`}
                >
                  {value}
                </button>
              ),
            )}
          </div>
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <strong className="text-xs uppercase tracking-wide text-[var(--pc-muted)]">
              {t("activity.feel")}
              {feel !== null ? ` · ${feel}/5` : ""}
            </strong>
            <button
              type="button"
              className="text-xs text-[var(--pc-rust)] hover:underline"
              onClick={() => onFeelChange(null)}
              data-testid="clear-feel"
            >
              {t("activity.clear_feel")}
            </button>
          </div>
          <div className="flex flex-wrap gap-1">
            {Array.from({ length: 5 }, (_, index) => index + 1).map((value) => (
              <button
                type="button"
                key={value}
                className={
                  feel === value
                    ? "rounded-lg bg-[var(--pc-accent)] px-2.5 py-1 text-xs font-medium text-white"
                    : "rounded-lg border border-[var(--pc-border)] px-2.5 py-1 text-xs hover:bg-[var(--pc-inset)]"
                }
                aria-pressed={feel === value}
                onClick={() => onFeelChange(value)}
                data-testid={`set-feel-${value}`}
              >
                {value}
              </button>
            ))}
          </div>
        </div>
      </div>

      {/* Strava status */}
      {stravaStatus ? (
        <p className="text-xs text-[var(--pc-muted)]">
          Strava: <span className="font-medium text-[var(--pc-text)]">{stravaStatus}</span>
          {record.strava_error ? ` — ${record.strava_error}` : ""}
        </p>
      ) : null}

      {/* Footer Actions */}
      <div className="flex flex-wrap items-center gap-2 border-t border-[var(--pc-border)] pt-3">
        <button
          type="button"
          className="btn-primary min-h-10 disabled:opacity-50"
          disabled={saving}
          onClick={onSave}
          data-testid="activity-save"
        >
          {saving ? t("activity.saving") : t("activity.save")}
        </button>
        <button
          type="button"
          className="btn-secondary min-h-10"
          onClick={onRetryStrava}
          data-testid="activity-strava-retry"
        >
          {t("activity.retry_strava")}
        </button>
        {record.sport === "cycling" && hasFitFile ? (
          <button
            type="button"
            className="btn-secondary min-h-10"
            onClick={onExtractRoute}
            data-testid="activity-extract-route"
          >
            {t("activity.extract_route")}
          </button>
        ) : null}
        {hasFitFile ? (
          <a
            className="btn-secondary inline-flex min-h-10 items-center no-underline"
            href={rideFitDownloadUrl(rideUuid)}
            download
            data-testid="activity-fit-download"
          >
            {t("activity.fit_download")}
          </a>
        ) : null}

        <div className="ml-auto flex items-center gap-1.5">
          {confirmDelete ? (
            <>
              <button
                type="button"
                className="btn-danger min-h-10"
                onClick={onDelete}
                data-testid="activity-delete-confirm"
              >
                {t("activity.confirm_delete")}
              </button>
              <button
                type="button"
                className="btn-secondary min-h-10"
                onClick={() => setConfirmDelete(false)}
              >
                {t("common.cancel")}
              </button>
            </>
          ) : (
            <button
              type="button"
              className="min-h-10 rounded-xl border border-[var(--pc-rust)]/40 px-3 text-sm text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]"
              onClick={() => setConfirmDelete(true)}
              data-testid="activity-delete"
            >
              {t("activity.delete")}
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
