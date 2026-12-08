import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { useAthlete } from "../../context/AthleteContext";
import { localTodayIso } from "../../lib/dates";
import {
  createThreshold,
  deleteThreshold,
  listThresholds,
  type AthleteThreshold,
} from "./settingsApi";

export interface ThresholdsSectionProps {
  initialThresholds?: AthleteThreshold[];
  onLoad?: () => Promise<AthleteThreshold[]>;
  onCreate?: (payload: Partial<AthleteThreshold>) => Promise<AthleteThreshold>;
  onDelete?: (id: string) => Promise<void>;
}

function optionalNumber(value: string): number | null {
  if (value.trim() === "") return null;
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : null;
}

export function ThresholdsSection({
  initialThresholds,
  onLoad,
  onCreate,
  onDelete,
}: ThresholdsSectionProps) {
  const { t } = useTranslation();
  const athlete = useAthlete();
  const isImperial = athlete.units === "imperial";

  const [thresholds, setThresholds] = useState<AthleteThreshold[]>(
    initialThresholds ? [...initialThresholds] : [],
  );
  const [effectiveFrom, setEffectiveFrom] = useState(localTodayIso());
  const [ftp, setFtp] = useState("");
  const [lthr, setLthr] = useState("");
  const [hrmax, setHrmax] = useState("");
  const [pace, setPace] = useState("");
  const [weight, setWeight] = useState("");
  const [notes, setNotes] = useState("");
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [loading, setLoading] = useState(initialThresholds === undefined);
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);

  const refresh = async (): Promise<void> => {
    setLoading(true);
    setErrorKey(null);
    try {
      setThresholds(await (onLoad ?? listThresholds)());
    } catch {
      setErrorKey("settings.thresholds.load_failed");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (initialThresholds !== undefined) return;
    void refresh();
  }, [initialThresholds, onLoad]);

  const add = async (): Promise<void> => {
    setErrorKey(null);
    const parsedWeight = optionalNumber(weight);
    const weightKg =
      parsedWeight !== null
        ? isImperial
          ? Math.round((parsedWeight / 2.20462262) * 10) / 10
          : parsedWeight
        : null;
    try {
      const created = await (onCreate ?? createThreshold)({
        effective_from: effectiveFrom,
        ftp_watts: optionalNumber(ftp),
        lthr_bpm: optionalNumber(lthr),
        hrmax_bpm: optionalNumber(hrmax),
        threshold_pace_s_per_km: optionalNumber(pace),
        weight_kg: weightKg,
        notes: notes.trim() || null,
      });
      setThresholds((current) => [created, ...current]);
      setFtp("");
      setLthr("");
      setHrmax("");
      setPace("");
      setWeight("");
      setNotes("");
      setStatusKey("settings.thresholds.saved");
      void athlete.refreshAthlete();
    } catch {
      setErrorKey("settings.thresholds.save_failed");
    }
  };

  const remove = async (id: string): Promise<void> => {
    try {
      await (onDelete ?? deleteThreshold)(id);
      setConfirmDeleteId(null);
      setThresholds((current) => current.filter((item) => item.id !== id));
      setStatusKey("settings.thresholds.deleted");
      void athlete.refreshAthlete();
    } catch {
      setErrorKey("settings.thresholds.save_failed");
    }
  };

  return (
    <section className="pc-card">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold text-[var(--pc-text)]">
          {t("settings.thresholds.title")}
        </h2>
        <button
          type="button"
          className="btn-secondary min-h-8 px-3 text-xs"
          onClick={() => void refresh()}
        >
          {t("common.refresh")}
        </button>
      </div>
      {statusKey ? (
        <p className="mt-3 text-sm text-[var(--pc-accent)]" role="status">
          {t(statusKey)}
        </p>
      ) : null}
      {errorKey ? (
        <p className="mt-3 text-sm text-[var(--pc-rust)]" role="alert">
          {t(errorKey)}
        </p>
      ) : null}
      <div className="mt-4 grid gap-3 sm:grid-cols-2">
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("settings.thresholds.effective_from")}
          </span>
          <input
            type="date"
            value={effectiveFrom}
            onChange={(event) => setEffectiveFrom(event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("settings.thresholds.ftp")}
          </span>
          <input
            type="number"
            value={ftp}
            onChange={(event) => setFtp(event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("settings.thresholds.lthr")}
          </span>
          <input
            type="number"
            value={lthr}
            onChange={(event) => setLthr(event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("settings.thresholds.hrmax")}
          </span>
          <input
            type="number"
            value={hrmax}
            onChange={(event) => setHrmax(event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("settings.thresholds.pace")}
          </span>
          <input
            type="number"
            value={pace}
            onChange={(event) => setPace(event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {isImperial
              ? t("settings.thresholds.weight_lb")
              : t("settings.thresholds.weight")}
          </span>
          <input
            type="number"
            step="0.1"
            value={weight}
            onChange={(event) => setWeight(event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <label className="grid gap-1 text-sm sm:col-span-2">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("settings.thresholds.notes")}
          </span>
          <input
            value={notes}
            onChange={(event) => setNotes(event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <button
          type="button"
          className="btn-primary min-h-10 justify-self-start px-4"
          onClick={() => void add()}
          disabled={loading}
        >
          {t("settings.thresholds.add")}
        </button>
      </div>

      {loading ? (
        <p className="mt-3 text-sm text-[var(--pc-muted)]">
          {t("common.loading")}
        </p>
      ) : (
        <div className="mt-4 grid gap-2">
          {thresholds.map((threshold) => (
            <article
              key={threshold.id}
              className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-[var(--pc-border)] p-3"
            >
              <p className="text-xs tabular-nums text-[var(--pc-text)]">
                <strong>{threshold.effective_from}</strong>
                {threshold.ftp_watts ? ` · FTP ${threshold.ftp_watts} W` : ""}
                {threshold.lthr_bpm ? ` · LTHR ${threshold.lthr_bpm}` : ""}
                {threshold.hrmax_bpm ? ` · HRmax ${threshold.hrmax_bpm}` : ""}
                {threshold.weight_kg
                  ? isImperial
                    ? ` · ${(threshold.weight_kg * 2.20462262).toFixed(1)} lb`
                    : ` · ${threshold.weight_kg.toFixed(1)} kg`
                  : ""}
              </p>
              {confirmDeleteId === threshold.id ? (
                <div className="flex gap-1.5">
                  <button
                    type="button"
                    className="btn-danger min-h-8 px-2 text-xs"
                    onClick={() => void remove(threshold.id)}
                  >
                    {t("settings.confirm_delete")}
                  </button>
                  <button
                    type="button"
                    className="btn-secondary min-h-8 px-2 text-xs"
                    onClick={() => setConfirmDeleteId(null)}
                  >
                    {t("common.cancel")}
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  className="min-h-8 rounded-lg border border-[var(--pc-rust)]/40 px-2 text-xs text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]"
                  onClick={() => setConfirmDeleteId(threshold.id)}
                >
                  {t("settings.thresholds.delete")}
                </button>
              )}
            </article>
          ))}
        </div>
      )}
    </section>
  );
}
