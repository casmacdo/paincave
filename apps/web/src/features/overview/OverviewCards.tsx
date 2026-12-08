import { useTranslation } from "react-i18next";

import i18next from "../../lib/i18n";
import type {
  ActivityRecord,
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
  activities: readonly ActivityRecord[];
  comingUp: readonly ComingUpSession[];
  threshold: ThresholdRecord | null;
}

function formatLocalActivityDate(
  value: string | null | undefined,
): string {
  if (!value) return "";
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!parts) return value;
  const date = new Date(
    Number(parts[1]),
    Number(parts[2]) - 1,
    Number(parts[3]),
    12,
  );
  return new Intl.DateTimeFormat(
    i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA",
    { month: "short", day: "numeric" },
  ).format(date);
}

function formatMetric(
  value: number | null | undefined,
  suffix: string,
): string {
  if (value === null || value === undefined || !Number.isFinite(value)) {
    return "-";
  }
  return `${value.toFixed(value % 1 === 0 ? 0 : 1)}${suffix ? ` ${suffix}` : ""}`;
}

export function OverviewCards({
  pmc,
  readiness,
  activities,
  comingUp,
  threshold,
}: OverviewCardsProps) {
  const { t } = useTranslation();
  const notAvailable = t("common.not_available");

  return (
    <div className="grid gap-3 lg:grid-cols-2">
      <section
        className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
        data-testid="overview-readiness"
        aria-label={t("overview.readiness.title")}
      >
        <h2 className="text-lg font-semibold">
          {t("overview.readiness.title")}
        </h2>
        <div className="mt-3 grid grid-cols-2 gap-2">
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <p className="text-xs text-[var(--pc-muted)]">
              {t("overview.readiness.hrv")}
            </p>
            <p className="mt-1 text-xl font-semibold">
              {formatMetric(readiness?.hrv_7d_avg, "ms")}
            </p>
          </div>
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <p className="text-xs text-[var(--pc-muted)]">
              {t("overview.readiness.resting_hr")}
            </p>
            <p className="mt-1 text-xl font-semibold">
              {formatMetric(
                readiness?.resting_hr_7d_avg,
                t("common.bpm"),
              )}
            </p>
          </div>
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <p className="text-xs text-[var(--pc-muted)]">
              {t("overview.readiness.sleep")}
            </p>
            <p className="mt-1 text-xl font-semibold">
              {formatMetric(
                readiness?.sleep_hours_7d_avg,
                t("common.hours"),
              )}
            </p>
          </div>
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <p className="text-xs text-[var(--pc-muted)]">
              {t("overview.readiness.body_battery")}
            </p>
            <p className="mt-1 text-xl font-semibold">
              {formatMetric(readiness?.body_battery_7d_avg, "")}
            </p>
          </div>
        </div>
      </section>

      <section
        className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
        data-testid="overview-pmc"
        aria-label={t("overview.pmc.title")}
      >
        <h2 className="text-lg font-semibold">
          {t("overview.pmc.title")}
        </h2>
        <dl className="mt-3 grid grid-cols-2 gap-2">
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <dt className="text-xs text-[var(--pc-muted)]">
              {t("overview.pmc.ctl")}
            </dt>
            <dd className="mt-1 text-xl font-semibold">
              {pmc ? formatPmcValue(pmc.ctl) : notAvailable}
            </dd>
          </div>
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <dt className="text-xs text-[var(--pc-muted)]">
              {t("overview.pmc.atl")}
            </dt>
            <dd className="mt-1 text-xl font-semibold">
              {pmc ? formatPmcValue(pmc.atl) : notAvailable}
            </dd>
          </div>
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <dt className="text-xs text-[var(--pc-muted)]">
              {t("overview.pmc.tsb")}
            </dt>
            <dd className="mt-1 text-xl font-semibold">
              {pmc ? formatPmcValue(pmc.tsb) : notAvailable}
            </dd>
          </div>
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <dt className="text-xs text-[var(--pc-muted)]">
              {t("overview.pmc.ramp")}
            </dt>
            <dd className="mt-1 text-xl font-semibold">
              {pmc
                ? formatPmcValue(pmc.ramp_rate_7d)
                : notAvailable}
            </dd>
          </div>
        </dl>
      </section>

      <section
        className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
        data-testid="overview-thresholds"
        aria-label={t("overview.thresholds.title")}
      >
        <h2 className="text-lg font-semibold">
          {t("overview.thresholds.title")}
        </h2>
        <div className="mt-3 grid grid-cols-2 gap-2">
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <p className="text-xs text-[var(--pc-muted)]">
              {t("overview.thresholds.ftp")}
            </p>
            <p className="mt-1 text-xl font-semibold">
              {threshold?.ftp_watts
                ? `${threshold.ftp_watts} W`
                : notAvailable}
            </p>
          </div>
          <div className="rounded-xl bg-[var(--pc-inset)] p-3">
            <p className="text-xs text-[var(--pc-muted)]">
              {t("overview.thresholds.lthr")}
            </p>
            <p className="mt-1 text-xl font-semibold">
              {threshold?.lthr_bpm
                ? `${threshold.lthr_bpm} ${t("common.bpm")}`
                : notAvailable}
            </p>
          </div>
        </div>
      </section>

      <section
        className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
        data-testid="overview-recent"
        aria-label={t("overview.recent.title")}
      >
        <h2 className="text-lg font-semibold">
          {t("overview.recent.title")}
        </h2>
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
              const distance =
                formatActivityDistance(activity.distance_m);
              return (
                <li
                  key={activity.ride_uuid}
                  className="rounded-xl border border-[var(--pc-border)] p-3"
                  data-testid={`recent-${activity.ride_uuid}`}
                >
                  <div className="flex items-start justify-between gap-3">
                    <div>
                      <p className="font-medium">
                        {activity.name?.trim() ||
                          t("overview.recent.activity")}
                      </p>
                      <p className="mt-1 text-xs text-[var(--pc-muted)]">
                        {sportLabel}
                        {activity.ride_day
                          ? ` · ${formatLocalActivityDate(activity.ride_day)}`
                          : ""}
                      </p>
                    </div>
                    <div className="text-right text-xs text-[var(--pc-muted)]">
                      <p>{formatActivityDuration(activity.duration_s)}</p>
                      {distance !== null ? (
                        <p>
                          {distance.toFixed(1)}{" "}
                          {t("overview.units.kilometers")}
                        </p>
                      ) : null}
                    </div>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <section
        className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4 lg:col-span-2"
        data-testid="overview-coming-up"
        aria-label={t("overview.coming_up.title")}
      >
        <h2 className="text-lg font-semibold">
          {t("overview.coming_up.title")}
        </h2>
        {comingUp.length === 0 ? (
          <p className="mt-3 text-sm text-[var(--pc-muted)]">
            {t("overview.coming_up.empty")}
          </p>
        ) : (
          <ul className="mt-3 grid gap-2 md:grid-cols-2">
            {comingUp.map((session) => {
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
                    <div>
                      <p className="font-medium">
                        {session.workout_name ??
                          t("overview.coming_up.session")}
                      </p>
                      <p className="mt-1 text-xs text-[var(--pc-muted)]">
                        {formatLocalActivityDate(session.scheduled_date)}
                        {" · "}
                        {sportLabel}
                      </p>
                    </div>
                    {session.workout_category ? (
                      <span className="rounded-full bg-[var(--pc-inset)] px-2 py-1 text-[11px]">
                        {t(
                          `workouts.categories.${session.workout_category}`,
                          {
                            defaultValue: t("workouts.categories.custom"),
                          },
                        )}
                      </span>
                    ) : null}
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </section>
    </div>
  );
}

