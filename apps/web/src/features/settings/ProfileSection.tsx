import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { useAthlete } from "../../context/AthleteContext";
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

const SPORT_OPTIONS = ["cycling", "running", "strength"] as const;

export function ProfileSection({
  initialProfile,
  onLoad,
  onSave,
}: ProfileSectionProps) {
  const { t } = useTranslation();
  const athlete = useAthlete();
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
  const [primarySports, setPrimarySports] = useState<string[]>(
    initialProfile?.primary_sports.length
      ? [...initialProfile.primary_sports]
      : ["cycling"],
  );
  const [indoorTrainer, setIndoorTrainer] = useState<boolean>(
    initialProfile?.features?.indoor_trainer !== false,
  );
  const [loading, setLoading] = useState(initialProfile === undefined);
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);

  const applyProfile = (next: AthleteProfile): void => {
    setProfile(next);
    setDisplayName(next.display_name);
    setTimezone(next.timezone);
    setUnits(next.units);
    setPrimarySports(
      next.primary_sports.length > 0 ? [...next.primary_sports] : ["cycling"],
    );
    setIndoorTrainer(next.features?.indoor_trainer !== false);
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

  const toggleSport = (sport: string) => {
    setPrimarySports((current) => {
      if (current.includes(sport)) {
        const next = current.filter((item) => item !== sport);
        return next.length > 0 ? next : [sport];
      }
      return [...current, sport];
    });
  };

  const save = async (): Promise<void> => {
    setErrorKey(null);
    try {
      const next = await (onSave ?? saveProfile)({
        display_name: displayName,
        timezone,
        units,
        primary_sports: primarySports.length > 0 ? primarySports : ["cycling"],
        features: {
          ...(profile?.features ?? {}),
          indoor_trainer: indoorTrainer,
        },
      });
      applyProfile(next);
      setStatusKey("settings.profile.saved");
      void athlete.refreshAthlete();
    } catch {
      setErrorKey("settings.profile.save_failed");
    }
  };

  return (
    <section className="pc-card">
      <div className="flex items-center justify-between gap-3">
        <h2 className="text-base font-semibold text-[var(--pc-text)]">
          {t("settings.profile.title")}
        </h2>
        <button
          type="button"
          className="btn-secondary min-h-8 px-3 text-xs"
          onClick={() => void refresh()}
          disabled={loading}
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
      {loading ? (
        <p className="mt-3 text-sm text-[var(--pc-muted)]">
          {t("common.loading")}
        </p>
      ) : (
        <div className="mt-4 grid gap-3">
          <label className="grid gap-1 text-sm">
            <span className="text-xs text-[var(--pc-muted)]">
              {t("settings.profile.display_name")}
            </span>
            <input
              value={displayName}
              onChange={(event) => setDisplayName(event.target.value)}
              className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
            />
          </label>
          <div className="grid gap-3 sm:grid-cols-2">
            <label className="grid gap-1 text-sm">
              <span className="text-xs text-[var(--pc-muted)]">
                {t("settings.profile.timezone")}
              </span>
              <input
                value={timezone}
                onChange={(event) => setTimezone(event.target.value)}
                className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
              />
            </label>
            <label className="grid gap-1 text-sm">
              <span className="text-xs text-[var(--pc-muted)]">
                {t("settings.profile.units")}
              </span>
              <select
                value={units}
                onChange={(event) =>
                  setUnits(event.target.value as "metric" | "imperial")
                }
                className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
              >
                <option value="metric">{t("settings.profile.metric")}</option>
                <option value="imperial">
                  {t("settings.profile.imperial")}
                </option>
              </select>
            </label>
          </div>

          <fieldset className="grid gap-1.5">
            <legend className="text-xs text-[var(--pc-muted)]">
              {t("settings.profile.primary_sports")}
            </legend>
            <div className="flex flex-wrap gap-3">
              {SPORT_OPTIONS.map((sport) => (
                <label
                  key={sport}
                  className="flex items-center gap-1.5 text-sm"
                >
                  <input
                    type="checkbox"
                    checked={primarySports.includes(sport)}
                    onChange={() => toggleSport(sport)}
                  />
                  {t(`workouts.sports.${sport}`)}
                </label>
              ))}
            </div>
          </fieldset>

          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={indoorTrainer}
              onChange={(event) => setIndoorTrainer(event.target.checked)}
            />
            <span>{t("settings.profile.indoor_trainer")}</span>
          </label>

          <button
            type="button"
            className="btn-primary mt-1 min-h-10 self-start px-4"
            onClick={() => void save()}
          >
            {t("common.save")}
          </button>
        </div>
      )}
    </section>
  );
}
