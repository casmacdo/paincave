import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import {
  getProfile,
  saveProfile,
  type AthleteProfile,
  type ProfilePayload,
} from "./settingsApi";

export interface ProfileSectionProps {
  initialProfile?: AthleteProfile;
  onLoad?: () => Promise<AthleteProfile>;
  onSave?: (payload: ProfilePayload) => Promise<AthleteProfile>;
}

export function ProfileSection({
  initialProfile,
  onLoad,
  onSave,
}: ProfileSectionProps) {
  const { t } = useTranslation();
  const [profile, setProfile] = useState<AthleteProfile | null>(
    initialProfile ?? null,
  );
  const [displayName, setDisplayName] = useState(
    initialProfile?.display_name ?? "",
  );
  const [timezone, setTimezone] = useState(
    initialProfile?.timezone ?? "UTC",
  );
  const [units, setUnits] = useState<"metric" | "imperial">(
    initialProfile?.units ?? "metric",
  );
  const [primarySports, setPrimarySports] = useState(
    initialProfile?.primary_sports.join(", ") ?? "cycling",
  );
  const [loading, setLoading] = useState(initialProfile === undefined);
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);

  const applyProfile = (next: AthleteProfile): void => {
    setProfile(next);
    setDisplayName(next.display_name);
    setTimezone(next.timezone);
    setUnits(next.units);
    setPrimarySports(next.primary_sports.join(", "));
  };

  const refresh = async (): Promise<void> => {
    setLoading(true);
    setErrorKey(null);
    try {
      const next = await (onLoad ?? getProfile)();
      applyProfile(next);
    } catch {
      setErrorKey("settings.profile.load_failed");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (initialProfile) return;
    void refresh();
  }, [initialProfile, onLoad]);

  const save = async (): Promise<void> => {
    setErrorKey(null);
    const sports = primarySports
      .split(",")
      .map((sport) => sport.trim())
      .filter((sport) => sport.length > 0);
    try {
      const next = await (onSave ?? saveProfile)({
        display_name: displayName,
        timezone,
        units,
        primary_sports: sports.length > 0 ? sports : ["cycling"],
        features: profile?.features,
      });
      applyProfile(next);
      setStatusKey("settings.profile.saved");
    } catch {
      setErrorKey("settings.profile.save_failed");
    }
  };

  return (
    <section className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold">{t("settings.profile.title")}</h2>
        <button
          type="button"
          className="min-h-9 rounded-lg border border-[var(--pc-border)] px-3 text-sm"
          onClick={() => void refresh()}
          disabled={loading}
        >
          {t("common.refresh")}
        </button>
      </div>
      {statusKey ? <p className="mt-3 text-sm text-[var(--pc-green)]" role="status">{t(statusKey)}</p> : null}
      {errorKey ? <p className="mt-3 text-sm text-[var(--pc-rust)]" role="alert">{t(errorKey)}</p> : null}
      {loading ? (
        <p className="mt-3 text-sm text-[var(--pc-muted)]">{t("common.loading")}</p>
      ) : (
        <div className="mt-4 grid gap-3">
          <label className="grid gap-1 text-sm">
            <span>{t("settings.profile.display_name")}</span>
            <input
              value={displayName}
              onChange={(event) => setDisplayName(event.target.value)}
              className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-white px-3"
            />
          </label>
          <label className="grid gap-1 text-sm">
            <span>{t("settings.profile.timezone")}</span>
            <input
              value={timezone}
              onChange={(event) => setTimezone(event.target.value)}
              className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-white px-3"
            />
          </label>
          <label className="grid gap-1 text-sm">
            <span>{t("settings.profile.units")}</span>
            <select
              value={units}
              onChange={(event) => setUnits(event.target.value as "metric" | "imperial")}
              className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-white px-3"
            >
              <option value="metric">{t("settings.profile.metric")}</option>
              <option value="imperial">{t("settings.profile.imperial")}</option>
            </select>
          </label>
          <label className="grid gap-1 text-sm">
            <span>{t("settings.profile.primary_sports")}</span>
            <input
              value={primarySports}
              onChange={(event) => setPrimarySports(event.target.value)}
              className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-white px-3"
            />
          </label>
          <button type="button" className="primary-button mt-1 px-4" onClick={() => void save()}>
            {t("common.save")}
          </button>
        </div>
      )}
    </section>
  );
}
