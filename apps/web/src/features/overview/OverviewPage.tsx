import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { localTodayIso } from "../../lib/dates";
import { addIsoDays } from "../calendar/calendarGrid";
import {
  getComingUpSessions,
  getFitnessOverview,
  getReadinessOverview,
  getRecentActivities,
  getThresholdOverview,
  type ActivityRecord,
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
  const [activitiesState, setActivitiesState] =
    useState<ActivityRecord[]>(activitiesInitial ? [...activitiesInitial] : []);
  const [comingUpState, setComingUpState] =
    useState<ComingUpSession[]>(comingUpSessions(comingUpInitial));
  const [threshold, setThreshold] =
    useState<ThresholdRecord | null>(
      normalizeThreshold(thresholdsInitial),
    );

  const bundleLoader = onLoad ?? onLoadAll;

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
    void (loader ? loader(7) : getReadinessOverview(7))
      .then((value) => {
        if (mounted) setReadinessState(normalizeReadiness(value));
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

  return (
    <main className="destination" data-testid="overview-page">
      <header className="destination-header">
        <p className="eyebrow">{t("app.name")}</p>
        <h1>{t("pages.overview.title")}</h1>
        <p>{t("pages.overview.subtitle")}</p>
      </header>
      <OverviewCards
        pmc={pmc}
        readiness={readinessState}
        activities={activitiesState}
        comingUp={comingUpSessions(comingUpState)}
        threshold={threshold}
      />
    </main>
  );
}

export {
  comingUpSessions,
  normalizePmc,
  normalizeReadiness,
  normalizeThreshold,
} from "./overviewHelpers";
export default OverviewPage;
