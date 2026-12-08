import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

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
  const [thresholds, setThresholds] = useState<AthleteThreshold[]>(
    initialThresholds ? [...initialThresholds] : [],
  );
  const [effectiveFrom, setEffectiveFrom] = useState(localTodayIso());
  const [ftp, setFtp] = useState("");
  const [lthr, setLthr] = useState("");
  const [pace, setPace] = useState("");
  const [weight, setWeight] = useState("");
  const [notes, setNotes] = useState("");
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
    try {
      const created = await (onCreate ?? createThreshold)({
        effective_from: effectiveFrom,
        ftp_watts: optionalNumber(ftp),
        lthr_bpm: optionalNumber(lthr),
        threshold_pace_s_per_km: optionalNumber(pace),
        weight_kg: optionalNumber(weight),
        notes: notes.trim() || null,
      });
      setThresholds((current) => [created, ...current]);
      setStatusKey("settings.thresholds.saved");
    } catch {
      setErrorKey("settings.thresholds.save_failed");
    }
  };

  const remove = async (id: string): Promise<void> => {
    try {
      await (onDelete ?? deleteThreshold)(id);
      setThresholds((current) => current.filter((item) => item.id !== id));
      setStatusKey("settings.thresholds.deleted");
    } catch {
      setErrorKey("settings.thresholds.save_failed");
    }
  };

  return (
    <section className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold">{t("settings.thresholds.title")}</h2>
        <button type="button" className="min-h-9 rounded-lg border border-[var(--pc-border)] px-3 text-sm" onClick={() => void refresh()}>
          {t("common.refresh")}
        </button>
      </div>
      {statusKey ? <p className="mt-3 text-sm text-[var(--pc-green)]" role="status">{t(statusKey)}</p> : null}
      {errorKey ? <p className="mt-3 text-sm text-[var(--pc-rust)]" role="alert">{t(errorKey)}</p> : null}
      <div className="mt-4 grid gap-3 sm:grid-cols-2">
        <label className="grid gap-1 text-sm">
          <span>{t("settings.thresholds.effective_from")}</span>
          <input type="date" value={effectiveFrom} onChange={(event) => setEffectiveFrom(event.target.value)} className="min-h-11 rounded-xl border border-[var(--pc-border)] px-3" />
        </label>
        <label className="grid gap-1 text-sm">
          <span>{t("settings.thresholds.ftp")}</span>
          <input type="number" value={ftp} onChange={(event) => setFtp(event.target.value)} className="min-h-11 rounded-xl border border-[var(--pc-border)] px-3" />
        </label>
        <label className="grid gap-1 text-sm">
          <span>{t("settings.thresholds.lthr")}</span>
          <input type="number" value={lthr} onChange={(event) => setLthr(event.target.value)} className="min-h-11 rounded-xl border border-[var(--pc-border)] px-3" />
        </label>
        <label className="grid gap-1 text-sm">
          <span>{t("settings.thresholds.pace")}</span>
          <input type="number" value={pace} onChange={(event) => setPace(event.target.value)} className="min-h-11 rounded-xl border border-[var(--pc-border)] px-3" />
        </label>
        <label className="grid gap-1 text-sm">
          <span>{t("settings.thresholds.weight")}</span>
          <input type="number" value={weight} onChange={(event) => setWeight(event.target.value)} className="min-h-11 rounded-xl border border-[var(--pc-border)] px-3" />
        </label>
        <label className="grid gap-1 text-sm sm:col-span-2">
          <span>{t("settings.thresholds.notes")}</span>
          <input value={notes} onChange={(event) => setNotes(event.target.value)} className="min-h-11 rounded-xl border border-[var(--pc-border)] px-3" />
        </label>
        <button type="button" className="primary-button px-4" onClick={() => void add()} disabled={loading}>
          {t("settings.thresholds.add")}
        </button>
      </div>
      {loading ? (
        <p className="mt-3 text-sm text-[var(--pc-muted)]">{t("common.loading")}</p>
      ) : (
        <div className="mt-4 grid gap-2">
          {thresholds.map((threshold) => (
            <article key={threshold.id} className="flex items-center justify-between gap-3 rounded-xl border border-[var(--pc-border)] p-3">
              <p className="text-sm">
                {threshold.effective_from}
                {threshold.ftp_watts ? ` · FTP ${threshold.ftp_watts}` : ""}
                {threshold.lthr_bpm ? ` · LTHR ${threshold.lthr_bpm}` : ""}
              </p>
              <button type="button" className="min-h-9 rounded-lg border border-[var(--pc-rust)] px-2 text-xs text-[var(--pc-rust)]" onClick={() => void remove(threshold.id)}>
                {t("settings.thresholds.delete")}
              </button>
            </article>
          ))}
        </div>
      )}
    </section>
  );
}
