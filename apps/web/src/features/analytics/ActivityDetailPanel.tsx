import { useTranslation } from "react-i18next";

import type { RideRecord, UnitSystem } from "./analyticsTypes";
import {
  formatActivityDistance,
  formatActivityElevation,
  formatActivityWeight,
} from "./activityFormatting";
import { rideFitDownloadUrl } from "./analyticsApi";

export interface ActivityDetailPanelProps {
  record: RideRecord;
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

export function ActivityDetailPanel({
  record,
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
  return (
    <>
      <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">
            {t("activity.duration")}
          </p>
          <strong>
            {typeof record.duration_s === "number"
              ? `${Math.floor(record.duration_s / 60)}:${(record.duration_s % 60).toString().padStart(2, "0")}`
              : "--"}
          </strong>
        </div>
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">
            {t("activity.distance")}
          </p>
          <strong>
            {formatActivityDistance(record.distance_m, unitSystem)}
          </strong>
        </div>
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">
            {t("activity.power")}
          </p>
          <strong>
            {typeof record.avg_power === "number"
              ? `${Math.round(record.avg_power)} W`
              : "--"}
          </strong>
        </div>
        <div className="rounded-xl bg-[var(--pc-inset)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">
            {t("activity.heart_rate")}
          </p>
          <strong>
            {typeof record.avg_hr === "number"
              ? `${Math.round(record.avg_hr)} bpm`
              : "--"}
          </strong>
        </div>
      </div>
      <div className="mt-3 grid gap-2 sm:grid-cols-3">
        <div className="rounded-xl border border-[var(--pc-border)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">
            {t("activity.elevation")}
          </p>
          <strong>
            {formatActivityElevation(
              record.elevation_gain_m,
              unitSystem,
            )}
          </strong>
        </div>
        <div className="rounded-xl border border-[var(--pc-border)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">
            {t("activity.weight")}
          </p>
          <strong>
            {formatActivityWeight(
              record.weight_kg_snapshot,
              unitSystem,
            )}
          </strong>
        </div>
        <div className="rounded-xl border border-[var(--pc-border)] p-3">
          <p className="text-xs text-[var(--pc-muted)]">TSS</p>
          <strong>
            {typeof record.tss === "number"
              ? Math.round(record.tss)
              : "--"}
          </strong>
        </div>
      </div>
      <div className="mt-4 grid gap-3">
        <label className="grid gap-1 text-sm">
          {t("activity.name")}
          <input
            type="text"
            className="rounded-lg border border-[var(--pc-border)] bg-white px-3 py-2"
            value={title}
            onChange={(event) => onTitleChange(event.target.value)}
            data-testid="activity-name-input"
          />
        </label>
        <label className="grid gap-1 text-sm">
          {t("activity.notes")}
          <textarea
            className="min-h-24 rounded-lg border border-[var(--pc-border)] bg-white px-3 py-2"
            value={notes}
            onChange={(event) => onNotesChange(event.target.value)}
            data-testid="activity-notes-input"
          />
        </label>
      </div>
      <div className="mt-4 grid gap-3 sm:grid-cols-2">
        <div>
          <div className="mb-2 flex items-center justify-between">
            <strong className="text-sm">{t("activity.rpe")}</strong>
            <button
              type="button"
              className="text-xs text-[var(--pc-rust)]"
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
                      ? "rounded-md bg-[var(--pc-green)] px-2 py-1 text-xs text-white"
                      : "rounded-md border border-[var(--pc-border)] px-2 py-1 text-xs"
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
          <div className="mb-2 flex items-center justify-between">
            <strong className="text-sm">{t("activity.feel")}</strong>
            <button
              type="button"
              className="text-xs text-[var(--pc-rust)]"
              onClick={() => onFeelChange(null)}
              data-testid="clear-feel"
            >
              {t("activity.clear_feel")}
            </button>
          </div>
          <div className="flex flex-wrap gap-1">
            {Array.from({ length: 5 }, (_, index) => index + 1).map(
              (value) => (
                <button
                  type="button"
                  key={value}
                  className={
                    feel === value
                      ? "rounded-md bg-[var(--pc-green)] px-2 py-1 text-xs text-white"
                      : "rounded-md border border-[var(--pc-border)] px-2 py-1 text-xs"
                  }
                  aria-pressed={feel === value}
                  onClick={() => onFeelChange(value)}
                  data-testid={`set-feel-${value}`}
                >
                  {value}
                </button>
              ),
            )}
          </div>
        </div>
      </div>
      <div className="mt-5 flex flex-wrap gap-2">
        <button
          type="button"
          className="rounded-lg bg-[var(--pc-green)] px-4 py-2 text-sm text-white disabled:opacity-50"
          disabled={saving}
          onClick={onSave}
          data-testid="activity-save"
        >
          {saving ? t("activity.saving") : t("activity.save")}
        </button>
        <button
          type="button"
          className="rounded-lg border border-[var(--pc-border)] px-3 py-2 text-sm"
          onClick={onRetryStrava}
          data-testid="activity-strava-retry"
        >
          {t("activity.retry_strava")}
        </button>
        {record.sport === "cycling" ? (
          <button
            type="button"
            className="rounded-lg border border-[var(--pc-border)] px-3 py-2 text-sm"
            onClick={onExtractRoute}
            data-testid="activity-extract-route"
          >
            {t("activity.extract_route")}
          </button>
        ) : null}
        <a
          className="rounded-lg border border-[var(--pc-border)] px-3 py-2 text-sm"
          href={rideFitDownloadUrl(rideUuid)}
          download
          data-testid="activity-fit-download"
        >
          {t("activity.fit_download")}
        </a>
        <button
          type="button"
          className="ml-auto rounded-lg bg-[var(--pc-rust)] px-3 py-2 text-sm text-white"
          onClick={onDelete}
          data-testid="activity-delete"
        >
          {t("activity.delete")}
        </button>
      </div>
    </>
  );
}
