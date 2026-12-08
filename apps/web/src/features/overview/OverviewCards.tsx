import { useTranslation } from "react-i18next";

import { SafeLink } from "../../components/SafeLink";
import { localTodayIso } from "../../lib/dates";
import i18next from "../../lib/i18n";
import { addIsoDays } from "../calendar/calendarGrid";
import { HrvSparkline } from "./HrvSparkline";
import type {
  ActivityRecord,
  BiometricsDay,
  ComingUpSession,
  PmcSummary,
  ReadinessSummary,
  ThresholdRecord,
} from "./overviewApi";
import {
  formatActivityDistance,
  formatActivityDuration,
  formatPmcValue,
} from "./overviewHelpers";

export interface OverviewCardsProps {
  pmc: PmcSummary | null;
  readiness: ReadinessSummary | null;
  biometrics?: readonly BiometricsDay[];
  activities: readonly ActivityRecord[];
  comingUp: readonly ComingUpSession[];
  threshold: ThresholdRecord | null;
  units?: "metric" | "imperial";
  indoorTrainerEnabled?: boolean;
  onOpenActivity?: (rideUuid: string) => void;
  onLaunchWorkout?: (session: ComingUpSession) => void;
}

function activeLocale(): string {
  return i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA";
}

function formatLocalActivityDate(value: string | null | undefined): string {
  if (!value) return "";
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!parts) return value;
  const date = new Date(
    Number(parts[1]),
    Number(parts[2]) - 1,
    Number(parts[3]),
    12,
  );
  return new Intl.DateTimeFormat(activeLocale(), {
    month: "short",
    day: "numeric",
  }).format(date);
}

function formatMiniDayLabel(iso: string): { weekday: string; dayNum: string } {
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!parts) return { weekday: "", dayNum: iso };
  const date = new Date(
    Number(parts[1]),
    Number(parts[2]) - 1,
    Number(parts[3]),
    12,
  );
  const weekday = new Intl.DateTimeFormat(activeLocale(), {
    weekday: "short",
  })
    .format(date)
    .replace(/\.$/, "");
  return { weekday, dayNum: String(Number(parts[3])) };
}

function formatMetric(
  value: number | null | undefined,
  suffix: string,
): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "—";
  }
  return `${value.toFixed(value % 1 === 0 ? 0 : 1)}${suffix ? ` ${suffix}` : ""}`;
}

function tsbToneClass(tsb: number | null | undefined): string {
  if (tsb === null || tsb === undefined || !Number.isFinite(tsb)) {
    return "text-[var(--pc-text)]";
  }
  if (tsb >= 5) return "text-[var(--pc-accent)]";
  if (tsb <= -20) return "text-[var(--pc-rust)]";
  if (tsb < -10) return "text-[var(--pc-ochre)]";
  return "text-[var(--pc-text)]";
}

export function OverviewCards({
  pmc,
  readiness,
  biometrics = [],
  activities,
  comingUp,
  threshold,
  units = "metric",
  indoorTrainerEnabled = true,
  onOpenActivity,
  onLaunchWorkout,
}: OverviewCardsProps) {
  const { t } = useTranslation();
  const notAvailable = t("common.not_available");
  const todayIso = localTodayIso();

  const todaySession =
    comingUp.find((s) => s.scheduled_date === todayIso) ?? null;
  const heroSession = todaySession ?? comingUp[0] ?? null;

  const latestBodyBattery =
    readiness?.latest?.body_battery_high ?? readiness?.body_battery_7d_avg;
  const hrvDelta = readiness?.hrv_delta_pct;

  const weekDays = Array.from({ length: 7 }, (_, i) => {
    const iso = addIsoDays(todayIso, i);
    const sessions = comingUp.filter((s) => s.scheduled_date === iso);
    const hasRide = activities.some((a) => a.ride_day === iso);
    return { iso, isToday: i === 0, sessions, hasRide, ...formatMiniDayLabel(iso) };
  });

  const formatDist = (meters: number | null | undefined): string | null => {
    const km = formatActivityDistance(meters);
    if (km === null) return null;
    if (units === "imperial") {
      return `${(km * 0.621371).toFixed(1)} mi`;
    }
    return `${km.toFixed(1)} ${t("overview.units.kilometers")}`;
  };

  return (
    <div className="grid gap-4">
      {/* Trunk Hero: Current session + Direct Destinations */}
      <div className="grid gap-4 lg:grid-cols-3">
        <section
          className="pc-card flex flex-col justify-between gap-4 lg:col-span-2"
          data-testid="overview-hero"
          aria-label={t("overview.hero.title")}
        >
          <div>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="text-xs font-semibold uppercase tracking-wide text-[var(--pc-accent)]">
                {todaySession
                  ? t("overview.hero.today_session")
                  : heroSession
                    ? t("overview.hero.next_session")
                    : t("overview.hero.open_day")}
              </p>
              {heroSession?.workout_category ? (
                <span className="pc-pill">
                  {t(`workouts.categories.${heroSession.workout_category}`, {
                    defaultValue: t("workouts.categories.custom"),
                  })}
                </span>
              ) : null}
            </div>

            {heroSession ? (
              <>
                <h2 className="mt-1.5 text-xl font-semibold text-[var(--pc-text)]">
                  {heroSession.workout_name ?? t("overview.coming_up.session")}
                </h2>
                <p className="mt-1 text-sm text-[var(--pc-muted)]">
                  {formatLocalActivityDate(heroSession.scheduled_date)}
                  {heroSession.duration_s
                    ? ` · ${formatActivityDuration(heroSession.duration_s)}`
                    : ""}
                  {heroSession.predicted_tss
                    ? ` · ${Math.round(heroSession.predicted_tss)} TSS`
                    : ""}
                </p>
                {heroSession.coach_rationale ? (
                  <p className="mt-2 line-clamp-2 text-sm text-[var(--pc-text-secondary)]">
                    {heroSession.coach_rationale}
                  </p>
                ) : null}
              </>
            ) : (
              <>
                <h2 className="mt-1.5 text-xl font-semibold text-[var(--pc-text)]">
                  {t("overview.hero.no_session_title")}
                </h2>
                <p className="mt-1 text-sm text-[var(--pc-muted)]">
                  {t("overview.hero.no_session_body")}
                </p>
              </>
            )}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {indoorTrainerEnabled ? (
              heroSession?.workout_id && onLaunchWorkout ? (
                <button
                  type="button"
                  className="btn-primary min-h-[40px]"
                  onClick={() => onLaunchWorkout(heroSession)}
                  data-testid="overview-train-now"
                >
                  {t("overview.hero.train_now")}
                </button>
              ) : (
                <SafeLink
                  to="/trainer/ride"
                  className="btn-primary inline-flex min-h-[40px] items-center no-underline"
                  data-testid="overview-train-now"
                >
                  {t("overview.hero.train_now")}
                </SafeLink>
              )
            ) : null}
            <SafeLink
              to="/workouts"
              className="btn-secondary inline-flex min-h-[40px] items-center no-underline"
            >
              {t("overview.hero.browse_workouts")}
            </SafeLink>
          </div>
        </section>

        <div className="grid gap-3">
          <SafeLink
            to="/measurements"
            className="pc-card flex flex-col justify-between gap-2 no-underline transition hover:border-[var(--pc-accent)]"
            data-testid="overview-action-hrv"
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-sm font-semibold text-[var(--pc-text)]">
                {t("overview.actions.take_hrv")}
              </span>
              <span className="text-xs text-[var(--pc-accent)]" aria-hidden="true">
                →
              </span>
            </div>
            <p className="text-xs text-[var(--pc-muted)]">
              {readiness?.hrv_7d_avg
                ? t("overview.actions.hrv_hint_value", {
                    hrv: Math.round(readiness.hrv_7d_avg),
                  })
                : t("overview.actions.hrv_hint_empty")}
            </p>
          </SafeLink>

          <SafeLink
            to="/calendar"
            className="pc-card flex flex-col justify-between gap-2 no-underline transition hover:border-[var(--pc-accent)]"
            data-testid="overview-action-calendar"
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-sm font-semibold text-[var(--pc-text)]">
                {t("overview.actions.open_calendar")}
              </span>
              <span className="text-xs text-[var(--pc-accent)]" aria-hidden="true">
                →
              </span>
            </div>
            <p className="text-xs text-[var(--pc-muted)]">
              {comingUp.length > 0
                ? t("overview.actions.calendar_hint_count", {
                    count: comingUp.length,
                  })
                : t("overview.actions.calendar_hint_empty")}
            </p>
          </SafeLink>
        </div>
      </div>

      {/* Main 2-column grid */}
      <div className="grid gap-4 lg:grid-cols-2">
        {/* Readiness Card */}
        <section
          className="pc-card"
          data-testid="overview-readiness"
          aria-label={t("overview.readiness.title")}
        >
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {t("overview.readiness.title")}
            </h2>
            <SafeLink
              to="/trends"
              className="text-xs font-medium text-[var(--pc-accent)] no-underline hover:underline"
            >
              {t("nav.trends")} →
            </SafeLink>
          </div>

          <div className="mt-3 grid grid-cols-2 gap-2">
            <div className="rounded-xl bg-[var(--pc-inset)] p-3">
              <div className="flex items-center justify-between gap-1">
                <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                  {t("overview.readiness.hrv")}
                </p>
                {typeof hrvDelta === "number" && Number.isFinite(hrvDelta) ? (
                  <span
                    className={`rounded-full px-1.5 py-0.5 text-[10px] font-semibold ${
                      hrvDelta >= 0
                        ? "bg-[var(--pc-accent-soft)] text-[var(--pc-accent)]"
                        : "bg-[var(--pc-rust-soft)] text-[var(--pc-rust)]"
                    }`}
                  >
                    {hrvDelta >= 0 ? "+" : ""}
                    {hrvDelta.toFixed(0)}%
                  </span>
                ) : null}
              </div>
              <p className="mt-1 text-xl font-semibold tabular-nums">
                {formatMetric(readiness?.hrv_7d_avg, "ms")}
              </p>
            </div>

            <div className="rounded-xl bg-[var(--pc-inset)] p-3">
              <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                {t("overview.readiness.resting_hr")}
              </p>
              <p className="mt-1 text-xl font-semibold tabular-nums">
                {formatMetric(readiness?.resting_hr_7d_avg, t("common.bpm"))}
              </p>
            </div>

            <div className="rounded-xl bg-[var(--pc-inset)] p-3">
              <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                {t("overview.readiness.sleep")}
              </p>
              <p className="mt-1 text-xl font-semibold tabular-nums">
                {formatMetric(readiness?.sleep_hours_7d_avg, t("common.hours"))}
              </p>
            </div>

            <div className="rounded-xl bg-[var(--pc-inset)] p-3">
              <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                {t("overview.readiness.body_battery")}
              </p>
              <p className="mt-1 text-xl font-semibold tabular-nums">
                {formatMetric(latestBodyBattery, "")}
              </p>
            </div>
          </div>

          {biometrics.length >= 2 ? (
            <HrvSparkline
              biometrics={biometrics}
              baselineAvg={readiness?.hrv_baseline_avg}
            />
          ) : !readiness?.hrv_7d_avg ? (
            <div className="mt-3 flex items-center justify-between rounded-xl bg-[var(--pc-inset)] px-3 py-2 text-xs text-[var(--pc-muted)]">
              <span>{t("overview.readiness.empty_hint")}</span>
              <SafeLink
                to="/measurements"
                className="font-medium text-[var(--pc-accent)] no-underline hover:underline"
              >
                {t("overview.actions.take_hrv")} →
              </SafeLink>
            </div>
          ) : null}
        </section>

        {/* Unified Training Load & Thresholds Card */}
        <section
          className="pc-card flex flex-col justify-between"
          data-testid="overview-pmc"
          aria-label={t("overview.pmc.title")}
        >
          <div>
            <div className="flex items-center justify-between gap-2">
              <h2 className="text-base font-semibold text-[var(--pc-text)]">
                {t("overview.pmc.title")}
              </h2>
              <SafeLink
                to="/trends"
                className="text-xs font-medium text-[var(--pc-accent)] no-underline hover:underline"
              >
                {t("nav.trends")} →
              </SafeLink>
            </div>

            <dl className="mt-3 grid grid-cols-3 gap-2">
              <div className="rounded-xl bg-[var(--pc-inset)] p-3">
                <dt className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                  {t("overview.pmc.ctl")}
                </dt>
                <dd className="mt-1 text-xl font-semibold tabular-nums">
                  {pmc ? formatPmcValue(pmc.ctl) : notAvailable}
                </dd>
              </div>
              <div className="rounded-xl bg-[var(--pc-inset)] p-3">
                <dt className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                  {t("overview.pmc.atl")}
                </dt>
                <dd className="mt-1 text-xl font-semibold tabular-nums">
                  {pmc ? formatPmcValue(pmc.atl) : notAvailable}
                </dd>
              </div>
              <div className="rounded-xl bg-[var(--pc-inset)] p-3">
                <dt className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                  {t("overview.pmc.tsb")}
                </dt>
                <dd
                  className={`mt-1 text-xl font-semibold tabular-nums ${tsbToneClass(pmc?.tsb)}`}
                >
                  {pmc ? formatPmcValue(pmc.tsb) : notAvailable}
                </dd>
              </div>
            </dl>
          </div>

          <div
            className="mt-3 grid grid-cols-3 gap-2"
            data-testid="overview-thresholds"
            aria-label={t("overview.thresholds.title")}
          >
            <div className="rounded-xl bg-[var(--pc-inset)] p-3">
              <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                {t("overview.thresholds.ftp")}
              </p>
              <p className="mt-1 text-lg font-semibold tabular-nums">
                {threshold?.ftp_watts
                  ? `${threshold.ftp_watts} W`
                  : notAvailable}
              </p>
            </div>
            <div className="rounded-xl bg-[var(--pc-inset)] p-3">
              <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                {t("overview.thresholds.lthr")}
              </p>
              <p className="mt-1 text-lg font-semibold tabular-nums">
                {threshold?.lthr_bpm
                  ? `${threshold.lthr_bpm} ${t("common.bpm")}`
                  : notAvailable}
              </p>
            </div>
            <div className="rounded-xl bg-[var(--pc-inset)] p-3">
              <p className="text-[11px] font-medium uppercase tracking-wide text-[var(--pc-muted)]">
                {t("overview.pmc.ramp")}
              </p>
              <p className="mt-1 text-lg font-semibold tabular-nums">
                {pmc ? formatPmcValue(pmc.ramp_rate_7d) : notAvailable}
              </p>
            </div>
          </div>
        </section>

        {/* Recent Rides Card */}
        <section
          className="pc-card"
          data-testid="overview-recent"
          aria-label={t("overview.recent.title")}
        >
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {t("overview.recent.title")}
            </h2>
            <SafeLink
              to="/trends"
              className="text-xs font-medium text-[var(--pc-accent)] no-underline hover:underline"
            >
              {t("overview.recent.view_all")} →
            </SafeLink>
          </div>
          {activities.length === 0 ? (
            <p className="mt-3 text-sm text-[var(--pc-muted)]">
              {t("overview.recent.empty")}
            </p>
          ) : (
            <ul className="mt-3 grid gap-2">
              {activities.map((activity) => {
                const sport = activity.sport;
                const sportLabel =
                  sport === "cycling" ||
                  sport === "running" ||
                  sport === "strength"
                    ? t(`workouts.sports.${sport}`)
                    : notAvailable;
                const distLabel = formatDist(activity.distance_m);
                return (
                  <li
                    key={activity.ride_uuid}
                    data-testid={`recent-${activity.ride_uuid}`}
                  >
                    <button
                      type="button"
                      onClick={() => onOpenActivity?.(activity.ride_uuid)}
                      className="w-full rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3 text-left transition hover:border-[var(--pc-accent)] hover:bg-[var(--pc-inset)]"
                    >
                      <div className="flex items-start justify-between gap-3">
                        <div className="min-w-0">
                          <p className="truncate text-sm font-medium text-[var(--pc-text)]">
                            {activity.name?.trim() ||
                              t("overview.recent.activity")}
                          </p>
                          <p className="mt-0.5 text-xs text-[var(--pc-muted)]">
                            {sportLabel}
                            {activity.ride_day
                              ? ` · ${formatLocalActivityDate(activity.ride_day)}`
                              : ""}
                            {activity.tss
                              ? ` · ${Math.round(activity.tss)} TSS`
                              : ""}
                          </p>
                        </div>
                        <div className="shrink-0 text-right text-xs tabular-nums text-[var(--pc-muted)]">
                          <p className="font-medium text-[var(--pc-text)]">
                            {formatActivityDuration(activity.duration_s)}
                          </p>
                          {distLabel ? <p>{distLabel}</p> : null}
                        </div>
                      </div>
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        {/* This Week & Upcoming Card */}
        <section
          className="pc-card"
          data-testid="overview-coming-up"
          aria-label={t("overview.coming_up.title")}
        >
          <div className="flex items-center justify-between gap-2">
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {t("overview.coming_up.title")}
            </h2>
            <SafeLink
              to="/calendar"
              className="text-xs font-medium text-[var(--pc-accent)] no-underline hover:underline"
            >
              {t("overview.actions.open_calendar")} →
            </SafeLink>
          </div>

          {/* 7-day compact week strip */}
          <div className="mt-3 grid grid-cols-7 gap-1.5" aria-label={t("overview.coming_up.week_strip")}>
            {weekDays.map((day) => (
              <SafeLink
                key={day.iso}
                to="/calendar"
                className={`flex flex-col items-center rounded-xl border px-1 py-2 text-center no-underline transition ${
                  day.isToday
                    ? "border-[var(--pc-accent)] bg-[var(--pc-accent-soft)]"
                    : "border-[var(--pc-border)] bg-[var(--pc-inset)] hover:border-[var(--pc-border-strong)]"
                }`}
              >
                <span className="text-[10px] font-medium uppercase text-[var(--pc-muted)]">
                  {day.weekday}
                </span>
                <span className="mt-0.5 text-sm font-semibold tabular-nums text-[var(--pc-text)]">
                  {day.dayNum}
                </span>
                <span className="mt-1 flex h-1.5 items-center gap-0.5">
                  {day.hasRide ? (
                    <span
                      className="h-1.5 w-1.5 rounded-full bg-[var(--pc-accent)]"
                      title={t("calendar.completed")}
                    />
                  ) : null}
                  {day.sessions.length > 0 ? (
                    <span
                      className="h-1.5 w-1.5 rounded-full bg-[var(--pc-river)]"
                      title={t("calendar.planned")}
                    />
                  ) : null}
                </span>
              </SafeLink>
            ))}
          </div>

          {comingUp.length === 0 ? (
            <p className="mt-3 text-sm text-[var(--pc-muted)]">
              {t("overview.coming_up.empty")}
            </p>
          ) : (
            <ul className="mt-3 grid gap-2">
              {comingUp.slice(0, 5).map((session) => {
                const sport = session.workout_sport;
                const sportLabel =
                  sport === "cycling" ||
                  sport === "running" ||
                  sport === "strength"
                    ? t(`workouts.sports.${sport}`)
                    : notAvailable;
                return (
                  <li
                    key={session.id}
                    className="rounded-xl border border-[var(--pc-border)] p-3"
                    data-testid={`coming-up-${session.id}`}
                  >
                    <div className="flex items-start justify-between gap-3">
                      <div className="min-w-0">
                        <p className="truncate text-sm font-medium text-[var(--pc-text)]">
                          {session.workout_name ??
                            t("overview.coming_up.session")}
                        </p>
                        <p className="mt-0.5 text-xs text-[var(--pc-muted)]">
                          {formatLocalActivityDate(session.scheduled_date)}
                          {" · "}
                          {sportLabel}
                          {session.duration_s
                            ? ` · ${formatActivityDuration(session.duration_s)}`
                            : ""}
                        </p>
                      </div>
                      <div className="flex shrink-0 items-center gap-1.5">
                        {session.workout_category ? (
                          <span className="pc-pill">
                            {t(
                              `workouts.categories.${session.workout_category}`,
                              {
                                defaultValue: t("workouts.categories.custom"),
                              },
                            )}
                          </span>
                        ) : null}
                        {indoorTrainerEnabled &&
                        session.workout_id &&
                        onLaunchWorkout ? (
                          <button
                            type="button"
                            className="btn-secondary px-2.5 py-1 text-xs"
                            onClick={() => onLaunchWorkout(session)}
                          >
                            {t("overview.coming_up.load_trainer")}
                          </button>
                        ) : null}
                      </div>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </section>
      </div>
    </div>
  );
}
