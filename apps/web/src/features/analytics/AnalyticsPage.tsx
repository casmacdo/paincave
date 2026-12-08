import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { ActivityDetailModal } from "../../components/ActivityDetailModal";
import { PageHeader } from "../../components/PageHeader";
import { useAthlete } from "../../context/AthleteContext";
import { formatClock } from "../ride/powerZones";
import { formatActivityDistance } from "./activityFormatting";
import {
  getBiometricsHistory,
  getFitnessOverview,
  getRidesPage,
} from "./analyticsApi";
import type {
  BiometricsResponse,
  FitnessOverview,
  RideRecord,
  RideTimeseriesResponse,
} from "./analyticsTypes";
import { HrvChart } from "./HrvChart";
import { MmpChart } from "./MmpChart";
import { PmcChart } from "./PmcChart";
import { RideTimeseriesChart } from "./RideTimeseriesChart";

export interface AnalyticsPageProps {
  initialFitness?: FitnessOverview | null;
  fitness?: FitnessOverview | null;
  initialBiometrics?: BiometricsResponse | null;
  biometrics?: BiometricsResponse | null;
  initialRides?: readonly RideRecord[] | null;
  rides?: readonly RideRecord[] | null;
  units?: "metric" | "imperial";
  athlete?: { units?: "metric" | "imperial" | string | null } | null;
  onLoadFitness?: (days?: number) => Promise<FitnessOverview>;
  onLoadBiometrics?: (days?: number) => Promise<BiometricsResponse>;
  onLoadRides?: (
    limit?: number,
    offset?: number,
  ) => Promise<{ rides: RideRecord[]; total: number }>;
  onLoadActivities?: (
    limit?: number,
    offset?: number,
  ) => Promise<{ rides: RideRecord[]; total: number }>;
  onLoadTimeseries?: (
    rideUuid: string,
    bucketSeconds: number,
  ) => Promise<RideTimeseriesResponse>;
  onPatchRide?: (
    rideUuid: string,
    payload: {
      name?: string;
      notes?: string;
      rpe?: number | null;
      feel?: number | null;
    },
  ) => Promise<unknown>;
  onDeleteRide?: (rideUuid: string) => Promise<unknown>;
  onRetryStrava?: (rideUuid: string) => Promise<unknown>;
  onExtractRoute?: (rideUuid: string) => Promise<unknown>;
}

const PAGE_SIZE = 20;

export function AnalyticsPage({
  initialFitness,
  fitness,
  initialBiometrics,
  biometrics,
  initialRides,
  rides,
  units,
  athlete: athleteProp,
  onLoadFitness,
  onLoadBiometrics,
  onLoadRides,
  onLoadActivities,
  onLoadTimeseries,
  onPatchRide,
  onDeleteRide,
  onRetryStrava,
  onExtractRoute,
}: AnalyticsPageProps) {
  const { t } = useTranslation();
  const athleteCtx = useAthlete();
  const resolvedUnits: "metric" | "imperial" =
    units ??
    (athleteProp?.units === "imperial" ? "imperial" : undefined) ??
    athleteCtx.units;

  const [days, setDays] = useState(42);
  const [fitnessState, setFitnessState] = useState<FitnessOverview | null>(
    initialFitness ?? fitness ?? null,
  );
  const [biometricsState, setBiometricsState] =
    useState<BiometricsResponse | null>(
      initialBiometrics ?? biometrics ?? null,
    );
  const [ridesState, setRidesState] = useState<RideRecord[]>(
    initialRides ? [...initialRides] : rides ? [...rides] : [],
  );
  const [totalRides, setTotalRides] = useState(
    initialRides?.length ?? rides?.length ?? 0,
  );
  const [sportFilter, setSportFilter] = useState("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [offset, setOffset] = useState(0);
  const [selectedRideUuid, setSelectedRideUuid] = useState<string | null>(null);
  const [modalOpen, setModalOpen] = useState(false);

  const loadRidesList = useCallback(
    (nextOffset: number, nextSport: string, nextQuery: string) => {
      if (initialRides !== undefined || rides !== undefined) return;
      const customLoader = onLoadRides ?? onLoadActivities;
      const req = customLoader
        ? customLoader(PAGE_SIZE, nextOffset)
        : getRidesPage(PAGE_SIZE, nextOffset, nextSport, nextQuery);
      void req
        .then((value) => {
          setRidesState([...value.rides]);
          setTotalRides(value.total);
        })
        .catch(() => undefined);
    },
    [initialRides, onLoadActivities, onLoadRides, rides],
  );

  useEffect(() => {
    if (initialFitness !== undefined || fitness !== undefined) return;
    let mounted = true;
    const loader = onLoadFitness ?? getFitnessOverview;
    void loader(days)
      .then((value) => {
        if (mounted) setFitnessState(value);
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [days, fitness, initialFitness, onLoadFitness]);

  useEffect(() => {
    if (initialBiometrics !== undefined || biometrics !== undefined) return;
    let mounted = true;
    const loader = onLoadBiometrics ?? getBiometricsHistory;
    void loader(days)
      .then((value) => {
        if (mounted) setBiometricsState(value);
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [biometrics, days, initialBiometrics, onLoadBiometrics]);

  useEffect(() => {
    loadRidesList(offset, sportFilter, searchQuery);
  }, [loadRidesList, offset, sportFilter, searchQuery]);

  useEffect(() => {
    if (!selectedRideUuid && ridesState[0]) {
      setSelectedRideUuid(ridesState[0].ride_uuid);
    }
  }, [ridesState, selectedRideUuid]);

  const selectedRide = ridesState.find(
    (ride) => ride.ride_uuid === selectedRideUuid,
  );
  const sport = selectedRide?.sport ?? "cycling";
  const cp = fitnessState?.cp_estimate_42d;

  return (
    <main className="destination" data-testid="analytics-page">
      <PageHeader
        title={t("analytics.title")}
        subtitle={t("analytics.subtitle")}
        actions={
          <div className="pc-segmented" role="group" aria-label={t("analytics.range_label")}>
            {[30, 42, 90, 180, 365].map((option) => (
              <button
                type="button"
                key={option}
                className={days === option ? "active" : ""}
                aria-pressed={days === option}
                onClick={() => setDays(option)}
              >
                {option}
                {t("analytics.days")}
              </button>
            ))}
          </div>
        }
      />

      {/* Primary Charts Grid */}
      <div className="grid gap-4 lg:grid-cols-2">
        <section className="pc-card">
          <div className="mb-2 flex items-center justify-between gap-2">
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {t("analytics.pmc")}
            </h2>
            {fitnessState?.current_pmc ? (
              <span className="pc-pill tabular-nums">
                CTL {Math.round(fitnessState.current_pmc.ctl ?? 0)} · ATL{" "}
                {Math.round(fitnessState.current_pmc.atl ?? 0)} · TSB{" "}
                {Math.round(fitnessState.current_pmc.tsb ?? 0)}
              </span>
            ) : null}
          </div>
          <PmcChart points={fitnessState?.daily_pmc ?? []} />
        </section>

        <section className="pc-card">
          <div className="mb-2 flex items-center justify-between gap-2">
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {t("analytics.mmp")}
            </h2>
            {cp?.cp_watts ? (
              <span className="pc-pill tabular-nums">
                CP {Math.round(cp.cp_watts)} W
                {cp.w_prime_j ? ` · W' ${(cp.w_prime_j / 1000).toFixed(1)} kJ` : ""}
              </span>
            ) : null}
          </div>
          <MmpChart
            mmp42d={fitnessState?.mmp_42d ?? []}
            mmp90d={fitnessState?.mmp_90d ?? []}
          />
        </section>
      </div>

      {/* HRV Biometrics Card */}
      <section className="pc-card mt-4">
        <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-base font-semibold text-[var(--pc-text)]">
            {t("analytics.hrv")}
          </h2>
          {biometricsState?.summary?.hrv_7d_avg ? (
            <span className="pc-pill tabular-nums">
              7d {Math.round(biometricsState.summary.hrv_7d_avg)} ms
            </span>
          ) : null}
        </div>
        <HrvChart points={biometricsState?.biometrics ?? []} />
      </section>

      {/* Selected Activity Timeseries */}
      {selectedRideUuid ? (
        <section className="pc-card mt-4">
          <div className="mb-2 flex items-center justify-between gap-2">
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {t("analytics.timeseries")}
              {selectedRide?.name ? ` — ${selectedRide.name}` : ""}
            </h2>
            <button
              type="button"
              className="btn-secondary min-h-8 px-2.5 text-xs"
              onClick={() => setModalOpen(true)}
            >
              {t("activity.review_title")}
            </button>
          </div>
          <RideTimeseriesChart
            rideUuid={selectedRideUuid}
            sport={sport}
            onLoadTimeseries={onLoadTimeseries}
          />
        </section>
      ) : null}

      {/* Filterable, Searchable, Paginated Activities List */}
      <section className="pc-card mt-4">
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-base font-semibold text-[var(--pc-text)]">
            {t("analytics.activities")}
          </h2>
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="search"
              value={searchQuery}
              onChange={(event) => {
                setSearchQuery(event.target.value);
                setOffset(0);
              }}
              placeholder={t("analytics.search_activities")}
              className="min-h-9 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
            />
            <select
              value={sportFilter}
              onChange={(event) => {
                setSportFilter(event.target.value);
                setOffset(0);
              }}
              className="min-h-9 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
              aria-label={t("workouts.filter.sport")}
            >
              <option value="all">{t("workouts.filter.all_sports")}</option>
              <option value="cycling">{t("workouts.sports.cycling")}</option>
              <option value="running">{t("workouts.sports.running")}</option>
              <option value="strength">{t("workouts.sports.strength")}</option>
            </select>
          </div>
        </div>

        {ridesState.length === 0 ? (
          <p className="text-sm text-[var(--pc-muted)]">
            {t("overview.recent.empty")}
          </p>
        ) : (
          <div className="grid gap-2">
            {ridesState.map((ride) => (
              <button
                type="button"
                key={ride.ride_uuid}
                className={`flex w-full items-center justify-between gap-3 rounded-xl border px-3 py-2.5 text-left transition ${
                  selectedRideUuid === ride.ride_uuid
                    ? "border-[var(--pc-accent)] bg-[var(--pc-inset)]"
                    : "border-[var(--pc-border)] bg-[var(--pc-card)] hover:bg-[var(--pc-inset)]"
                }`}
                onClick={() => {
                  setSelectedRideUuid(ride.ride_uuid);
                  setModalOpen(true);
                }}
                data-testid={`activity-${ride.ride_uuid}`}
              >
                <div className="min-w-0">
                  <p className="truncate text-sm font-medium text-[var(--pc-text)]">
                    {ride.name || ride.ride_uuid}
                  </p>
                  <p className="mt-0.5 text-xs text-[var(--pc-muted)]">
                    {[
                      ride.ride_day,
                      ride.sport
                        ? t(`workouts.sports.${ride.sport}`, {
                            defaultValue: ride.sport,
                          })
                        : "",
                      typeof ride.tss === "number"
                        ? `${Math.round(ride.tss)} TSS`
                        : "",
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </p>
                </div>
                <div className="shrink-0 text-right text-xs tabular-nums text-[var(--pc-muted)]">
                  <p className="font-medium text-[var(--pc-text)]">
                    {typeof ride.duration_s === "number"
                      ? formatClock(ride.duration_s)
                      : "—"}
                  </p>
                  {typeof ride.distance_m === "number" ? (
                    <p>{formatActivityDistance(ride.distance_m, resolvedUnits)}</p>
                  ) : null}
                </div>
              </button>
            ))}
          </div>
        )}

        {totalRides > PAGE_SIZE ? (
          <div className="mt-3 flex items-center justify-between border-t border-[var(--pc-border)] pt-3 text-xs text-[var(--pc-muted)]">
            <button
              type="button"
              disabled={offset === 0}
              onClick={() => setOffset((o) => Math.max(0, o - PAGE_SIZE))}
              className="btn-secondary min-h-8 px-3 text-xs disabled:opacity-40"
            >
              ← {t("analytics.prev_page")}
            </button>
            <span className="tabular-nums">
              {offset + 1}–{Math.min(offset + PAGE_SIZE, totalRides)} /{" "}
              {totalRides}
            </span>
            <button
              type="button"
              disabled={offset + PAGE_SIZE >= totalRides}
              onClick={() => setOffset((o) => o + PAGE_SIZE)}
              className="btn-secondary min-h-8 px-3 text-xs disabled:opacity-40"
            >
              {t("analytics.next_page")} →
            </button>
          </div>
        ) : null}
      </section>

      {modalOpen && selectedRideUuid ? (
        <ActivityDetailModal
          rideUuid={selectedRideUuid}
          units={resolvedUnits}
          onClose={() => setModalOpen(false)}
          onChanged={() => loadRidesList(offset, sportFilter, searchQuery)}
          onDeleted={() => {
            setModalOpen(false);
            loadRidesList(offset, sportFilter, searchQuery);
          }}
          onPatch={onPatchRide}
          onDelete={onDeleteRide}
          onRetryStrava={onRetryStrava}
          onExtractRoute={onExtractRoute}
        />
      ) : null}
    </main>
  );
}
