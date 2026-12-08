import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { useOptionalSharedBridge } from "../../bridge/BridgeContext";
import { ActivityDetailModal } from "../../components/ActivityDetailModal";
import { SafeLink } from "../../components/SafeLink";
import { useAthlete } from "../../context/AthleteContext";
import { apiClient } from "../../lib/api";
import { localTodayIso } from "../../lib/dates";
import i18next from "../../lib/i18n";
import { addIsoDays } from "../calendar/calendarGrid";
import {
  getComingUpSessions,
  getFitnessOverview,
  getReadinessOverview,
  getRecentActivities,
  getThresholdOverview,
  type ActivityRecord,
  type BiometricsDay,
  type ComingUpSession,
  type FitnessOverview,
  type PmcSummary,
  type ReadinessData,
  type ReadinessSummary,
  type ThresholdData,
  type ThresholdRecord,
} from "./overviewApi";
import {
  comingUpSessions,
  normalizeBiometricsDays,
  normalizePmc,
  normalizeReadiness,
  normalizeThreshold,
} from "./overviewHelpers";
import { OverviewCards } from "./OverviewCards";

export interface OverviewLoadBundle {
  fitness?: FitnessOverview | PmcSummary;
  overview?: FitnessOverview | PmcSummary;
  readiness?: ReadinessData | ReadinessSummary;
  biometrics?: ReadinessData | ReadinessSummary;
  activities?: ActivityRecord[];
  recentActivities?: ActivityRecord[];
  comingUp?: ComingUpSession[];
  upcoming?: ComingUpSession[];
  thresholds?: ThresholdData | ThresholdRecord[] | ThresholdRecord;
  profile?: ThresholdData;
}

export interface OverviewPageProps {
  initialFitness?: FitnessOverview | PmcSummary;
  initialOverview?: FitnessOverview | PmcSummary;
  initialPmc?: PmcSummary;
  fitness?: FitnessOverview | PmcSummary;
  fitnessOverview?: FitnessOverview | PmcSummary;
  overview?: FitnessOverview | PmcSummary;
  initialReadiness?: ReadinessData | ReadinessSummary;
  initialBiometrics?: ReadinessData | ReadinessSummary;
  readiness?: ReadinessData | ReadinessSummary;
  readinessSummary?: ReadinessData | ReadinessSummary;
  initialActivities?: ActivityRecord[];
  initialRecentActivities?: ActivityRecord[];
  recentActivities?: ActivityRecord[];
  activities?: ActivityRecord[];
  initialComingUp?: ComingUpSession[];
  initialUpcoming?: ComingUpSession[];
  comingUp?: ComingUpSession[];
  upcoming?: ComingUpSession[];
  plannedSessions?: ComingUpSession[];
  upcomingSessions?: ComingUpSession[];
  sessions?: ComingUpSession[];
  initialSessions?: ComingUpSession[];
  initialCalendar?: { planned_sessions?: ComingUpSession[] };
  calendar?: { planned_sessions?: ComingUpSession[] };
  initialThresholds?: ThresholdData | ThresholdRecord[] | ThresholdRecord;
  thresholds?: ThresholdData | ThresholdRecord[] | ThresholdRecord;
  onLoadFitness?: (days?: number) => Promise<FitnessOverview>;
  onLoadOverview?: (days?: number) => Promise<FitnessOverview>;
  onLoadReadiness?: (days?: number) => Promise<ReadinessData>;
  onLoadBiometrics?: (days?: number) => Promise<ReadinessData>;
  onLoadActivities?: (limit?: number) => Promise<ActivityRecord[]>;
  onLoadRecentActivities?: (limit?: number) => Promise<ActivityRecord[]>;
  onLoadComingUp?: (
    start?: string,
    end?: string,
  ) => Promise<ComingUpSession[]>;
  onLoadUpcoming?: (
    start?: string,
    end?: string,
  ) => Promise<ComingUpSession[]>;
  onLoadThresholds?: () => Promise<ThresholdData | ThresholdRecord[]>;
  onLoad?: () => Promise<OverviewLoadBundle>;
  onLoadAll?: () => Promise<OverviewLoadBundle>;
}

function formatTodayKicker(): string {
  const today = localTodayIso();
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(today);
  if (!parts) return today;
  const date = new Date(
    Number(parts[1]),
    Number(parts[2]) - 1,
    Number(parts[3]),
    12,
  );
  const locale = i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA";
  return new Intl.DateTimeFormat(locale, {
    weekday: "long",
    month: "long",
    day: "numeric",
  }).format(date);
}

export function OverviewPage({
  initialFitness,
  initialOverview,
  initialPmc,
  fitness,
  fitnessOverview,
  overview,
  initialReadiness,
  initialBiometrics,
  readiness,
  readinessSummary,
  initialActivities,
  initialRecentActivities,
  recentActivities,
  activities,
  initialComingUp,
  initialUpcoming,
  comingUp,
  upcoming,
  plannedSessions,
  upcomingSessions,
  sessions,
  initialSessions,
  initialCalendar,
  calendar,
  initialThresholds,
  thresholds,
  onLoadFitness,
  onLoadOverview,
  onLoadReadiness,
  onLoadBiometrics,
  onLoadActivities,
  onLoadRecentActivities,
  onLoadComingUp,
  onLoadUpcoming,
  onLoadThresholds,
  onLoad,
  onLoadAll,
}: OverviewPageProps) {
  const { t } = useTranslation();
  const bridge = useOptionalSharedBridge();
  const athlete = useAthlete();

  const fitnessInitial =
    initialFitness ??
    initialOverview ??
    initialPmc ??
    fitness ??
    fitnessOverview ??
    overview;
  const readinessInitial =
    initialReadiness ??
    initialBiometrics ??
    readiness ??
    readinessSummary;
  const activitiesInitial =
    initialActivities ??
    initialRecentActivities ??
    recentActivities ??
    activities;
  const calendarSessions =
    initialCalendar?.planned_sessions ?? calendar?.planned_sessions;
  const comingUpInitial =
    initialComingUp ??
    initialUpcoming ??
    comingUp ??
    upcoming ??
    plannedSessions ??
    upcomingSessions ??
    sessions ??
    initialSessions ??
    calendarSessions;
  const thresholdsInitial = initialThresholds ?? thresholds;

  const [pmc, setPmc] = useState<PmcSummary | null>(
    normalizePmc(fitnessInitial),
  );
  const [readinessState, setReadinessState] =
    useState<ReadinessSummary | null>(
      normalizeReadiness(readinessInitial),
    );
  const [biometricsDays, setBiometricsDays] = useState<BiometricsDay[]>(
    normalizeBiometricsDays(readinessInitial),
  );
  const [activitiesState, setActivitiesState] =
    useState<ActivityRecord[]>(activitiesInitial ? [...activitiesInitial] : []);
  const [comingUpState, setComingUpState] =
    useState<ComingUpSession[]>(comingUpSessions(comingUpInitial));
  const [threshold, setThreshold] =
    useState<ThresholdRecord | null>(
      normalizeThreshold(thresholdsInitial),
    );
  const [selectedRideUuid, setSelectedRideUuid] = useState<string | null>(null);
  const [signingOut, setSigningOut] = useState(false);

  const bundleLoader = onLoad ?? onLoadAll;

  const reloadRecent = useCallback(() => {
    if (activitiesInitial !== undefined || bundleLoader) return;
    const loader = onLoadActivities ?? onLoadRecentActivities;
    void (loader ? loader(5) : getRecentActivities(5))
      .then((value) => setActivitiesState([...value]))
      .catch(() => undefined);
  }, [
    activitiesInitial,
    bundleLoader,
    onLoadActivities,
    onLoadRecentActivities,
  ]);

  useEffect(() => {
    if (!bundleLoader) return;
    let mounted = true;
    void bundleLoader()
      .then((bundle) => {
        if (!mounted) return;
        const fitnessValue = bundle.fitness ?? bundle.overview;
        if (fitnessValue !== undefined) setPmc(normalizePmc(fitnessValue));
        const readinessValue = bundle.readiness ?? bundle.biometrics;
        if (readinessValue !== undefined) {
          setReadinessState(normalizeReadiness(readinessValue));
          setBiometricsDays(normalizeBiometricsDays(readinessValue));
        }
        const activityValue =
          bundle.activities ?? bundle.recentActivities;
        if (activityValue !== undefined) {
          setActivitiesState([...activityValue]);
        }
        const comingValue = bundle.comingUp ?? bundle.upcoming;
        if (comingValue !== undefined) {
          setComingUpState(comingUpSessions(comingValue));
        }
        const thresholdValue = bundle.thresholds ?? bundle.profile;
        if (thresholdValue !== undefined) {
          setThreshold(normalizeThreshold(thresholdValue));
        }
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [bundleLoader]);

  useEffect(() => {
    if (fitnessInitial !== undefined || bundleLoader) return;
    let mounted = true;
    const loader = onLoadFitness ?? onLoadOverview;
    void (loader ? loader(42) : getFitnessOverview(42))
      .then((value) => {
        if (mounted) setPmc(normalizePmc(value));
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [fitnessInitial, bundleLoader, onLoadFitness, onLoadOverview]);

  useEffect(() => {
    if (readinessInitial !== undefined || bundleLoader) return;
    let mounted = true;
    const loader = onLoadReadiness ?? onLoadBiometrics;
    void (loader ? loader(30) : getReadinessOverview(30))
      .then((value) => {
        if (mounted) {
          setReadinessState(normalizeReadiness(value));
          setBiometricsDays(normalizeBiometricsDays(value));
        }
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [
    readinessInitial,
    bundleLoader,
    onLoadReadiness,
    onLoadBiometrics,
  ]);

  useEffect(() => {
    if (activitiesInitial !== undefined || bundleLoader) return;
    let mounted = true;
    const loader = onLoadActivities ?? onLoadRecentActivities;
    void (loader ? loader(5) : getRecentActivities(5))
      .then((value) => {
        if (mounted) setActivitiesState([...value]);
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [
    activitiesInitial,
    bundleLoader,
    onLoadActivities,
    onLoadRecentActivities,
  ]);

  useEffect(() => {
    if (comingUpInitial !== undefined || bundleLoader) return;
    let mounted = true;
    const start = localTodayIso();
    const end = addIsoDays(start, 7);
    const loader = onLoadComingUp ?? onLoadUpcoming;
    void (loader ? loader(start, end) : getComingUpSessions(start, end))
      .then((value) => {
        if (mounted) setComingUpState(comingUpSessions(value));
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [
    comingUpInitial,
    bundleLoader,
    onLoadComingUp,
    onLoadUpcoming,
  ]);

  useEffect(() => {
    if (thresholdsInitial !== undefined || bundleLoader) return;
    let mounted = true;
    const request = onLoadThresholds
      ? onLoadThresholds()
      : getThresholdOverview();
    void request
      .then((value) => {
        if (mounted) setThreshold(normalizeThreshold(value));
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [thresholdsInitial, bundleLoader, onLoadThresholds]);

  const effectiveThreshold: ThresholdRecord | null = threshold ??
    (athlete.latestThreshold
      ? {
          ftp_watts: athlete.latestThreshold.ftp_watts,
          lthr_bpm: athlete.latestThreshold.lthr_bpm,
          hrmax_bpm: athlete.latestThreshold.hrmax_bpm,
        }
      : null);

  const handleLaunchWorkout = (session: ComingUpSession) => {
    if (!session.workout_id || !bridge) return;
    void bridge.launchWorkoutOnTrainer(session.workout_id, {
      plannedSessionId: session.id,
      workoutName: session.workout_name ?? undefined,
    });
  };

  const handleSignOut = async () => {
    setSigningOut(true);
    try {
      await apiClient.logout();
      window.location.reload();
    } catch {
      setSigningOut(false);
    }
  };

  return (
    <main className="destination" data-testid="overview-page">
      <header className="mb-5 flex flex-wrap items-end justify-between gap-3">
        <div>
          <p className="text-xs font-medium capitalize text-[var(--pc-muted)]">
            {formatTodayKicker()}
          </p>
          <h1 className="mt-0.5 text-2xl font-semibold tracking-tight text-[var(--pc-text)]">
            {t("pages.overview.title")}
          </h1>
        </div>
        <p className="text-sm text-[var(--pc-muted)]">
          {t("pages.overview.subtitle")}
        </p>
      </header>

      <OverviewCards
        pmc={pmc}
        readiness={readinessState}
        biometrics={biometricsDays}
        activities={activitiesState}
        comingUp={comingUpSessions(comingUpState)}
        threshold={effectiveThreshold}
        units={athlete.units}
        indoorTrainerEnabled={athlete.indoorTrainerEnabled}
        onOpenActivity={(rideUuid) => setSelectedRideUuid(rideUuid)}
        onLaunchWorkout={bridge ? handleLaunchWorkout : undefined}
      />

      {/* Discreet Trunk Footer (Style Guide §3: Settings & Account near Overview surface) */}
      <footer
        className="mt-6 flex flex-wrap items-center justify-between gap-3 border-t border-[var(--pc-border)] pt-4 text-xs text-[var(--pc-muted)]"
        data-testid="overview-footer"
      >
        <nav className="flex flex-wrap items-center gap-4" aria-label={t("overview.footer.destinations")}>
          <SafeLink
            to="/workouts"
            className="text-[var(--pc-text-secondary)] no-underline hover:text-[var(--pc-text)] hover:underline"
          >
            {t("nav.workouts")}
          </SafeLink>
          {athlete.indoorTrainerEnabled ? (
            <SafeLink
              to="/trainer/routes"
              className="text-[var(--pc-text-secondary)] no-underline hover:text-[var(--pc-text)] hover:underline"
            >
              {t("nav.routes")}
            </SafeLink>
          ) : null}
          <SafeLink
            to="/trends"
            className="text-[var(--pc-text-secondary)] no-underline hover:text-[var(--pc-text)] hover:underline"
          >
            {t("nav.trends")}
          </SafeLink>
          <SafeLink
            to="/settings"
            className="text-[var(--pc-text-secondary)] no-underline hover:text-[var(--pc-text)] hover:underline"
            data-testid="overview-settings-link"
          >
            {t("nav.settings")}
          </SafeLink>
        </nav>

        <button
          type="button"
          className="text-xs font-medium text-[var(--pc-muted)] hover:text-[var(--pc-rust)]"
          onClick={() => void handleSignOut()}
          disabled={signingOut}
          data-testid="overview-sign-out"
        >
          {t("auth.sign_out")}
        </button>
      </footer>

      {selectedRideUuid ? (
        <ActivityDetailModal
          rideUuid={selectedRideUuid}
          open={true}
          units={athlete.units}
          onClose={() => setSelectedRideUuid(null)}
          onChanged={() => reloadRecent()}
          onDeleted={() => {
            setSelectedRideUuid(null);
            reloadRecent();
          }}
        />
      ) : null}
    </main>
  );
}

export {
  comingUpSessions,
  normalizeBiometricsDays,
  normalizePmc,
  normalizeReadiness,
  normalizeThreshold,
} from "./overviewHelpers";
export default OverviewPage;
