import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { ActivityDetailModal } from "../../components/ActivityDetailModal";
import { HrvChart } from "./HrvChart";
import { MmpChart } from "./MmpChart";
import { PmcChart } from "./PmcChart";
import { RideTimeseriesChart } from "./RideTimeseriesChart";
import {
  getBiometricsHistory,
  getFitnessOverview,
  getRidesPage,
} from "./analyticsApi";
import type {
  BiometricsResponse,
  FitnessOverview,
  RideRecord,
} from "./analyticsTypes";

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
  ) => Promise<{ ride_uuid?: string; bucket_seconds?: number; points: Array<{ t_s: number; watts?: number | null; hr_bpm?: number | null; cadence_rpm?: number | null; speed_kph?: number | null }> }>;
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

export function AnalyticsPage({
  initialFitness,
  fitness,
  initialBiometrics,
  biometrics,
  initialRides,
  rides,
  units,
  athlete,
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
  const [days, setDays] = useState(42);
  const [fitnessState, setFitnessState] =
    useState<FitnessOverview | null>(
      initialFitness ?? fitness ?? null,
    );
  const [biometricsState, setBiometricsState] =
    useState<BiometricsResponse | null>(
      initialBiometrics ?? biometrics ?? null,
    );
  const [ridesState, setRidesState] = useState<RideRecord[]>(
    initialRides ? [...initialRides] :
      rides ? [...rides] : [],
  );
  const [selectedRideUuid, setSelectedRideUuid] =
    useState<string | null>(null);
  const [modalOpen, setModalOpen] = useState(false);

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
    if (initialRides !== undefined || rides !== undefined) return;
    let mounted = true;
    const loader =
      onLoadRides ??
      onLoadActivities ??
      ((limit?: number, offset?: number) =>
        getRidesPage(limit, offset));
    void loader(20, 0)
      .then((value) => {
        if (mounted) setRidesState([...value.rides]);
      })
      .catch(() => undefined);
    return () => {
      mounted = false;
    };
  }, [
    initialRides,
    onLoadActivities,
    onLoadRides,
    rides,
  ]);

  useEffect(() => {
    if (!selectedRideUuid && ridesState[0]) {
      setSelectedRideUuid(ridesState[0].ride_uuid);
    }
  }, [ridesState, selectedRideUuid]);

  const selectedRide =
    ridesState.find((ride) => ride.ride_uuid === selectedRideUuid);
  const sport = selectedRide?.sport ?? "cycling";

  return (
    <main className="destination" data-testid="analytics-page">
      <header className="destination-header">
        <p className="eyebrow">{t("app.name")}</p>
        <h1>{t("analytics.title")}</h1>
        <p>{t("analytics.subtitle")}</p>
      </header>
      <div className="mb-4 flex flex-wrap gap-2">
        {[30, 42, 90, 180, 365].map((option) => (
          <button
            type="button"
            key={option}
            className={
              days === option
                ? "rounded-lg bg-[var(--pc-green)] px-3 py-2 text-sm text-white"
                : "rounded-lg border border-[var(--pc-border)] px-3 py-2 text-sm"
            }
            aria-pressed={days === option}
            onClick={() => setDays(option)}
          >
            {option} {t("analytics.days")}
          </button>
        ))}
      </div>
      <div className="grid gap-4 lg:grid-cols-2">
        <section className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
          <h2 className="mb-2 text-base font-semibold">
            {t("analytics.pmc")}
          </h2>
          <PmcChart
            points={fitnessState?.daily_pmc ?? []}
          />
        </section>
        <section className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
          <h2 className="mb-2 text-base font-semibold">
            {t("analytics.mmp")}
          </h2>
          <MmpChart
            mmp42d={fitnessState?.mmp_42d ?? []}
            mmp90d={fitnessState?.mmp_90d ?? []}
          />
        </section>
      </div>
      <section className="mt-4 rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
        <h2 className="mb-2 text-base font-semibold">
          {t("analytics.hrv")}
        </h2>
        <HrvChart points={biometricsState?.biometrics ?? []} />
      </section>
      {selectedRideUuid ? (
        <section className="mt-4 rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4">
          <h2 className="mb-2 text-base font-semibold">
            {t("analytics.timeseries")}
          </h2>
          <RideTimeseriesChart
            rideUuid={selectedRideUuid}
            sport={sport}
            onLoadTimeseries={onLoadTimeseries}
          />
        </section>
      ) : null}
      {ridesState.length > 0 ? (
        <section className="mt-4">
          <h2 className="mb-2 text-base font-semibold">
            {t("analytics.activities")}
          </h2>
          <div className="grid gap-2">
            {ridesState.map((ride) => (
              <button
                type="button"
                key={ride.ride_uuid}
                className="rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 py-2 text-left"
                onClick={() => {
                  setSelectedRideUuid(ride.ride_uuid);
                  setModalOpen(true);
                }}
                data-testid={`activity-${ride.ride_uuid}`}
              >
                <strong>{ride.name || ride.ride_uuid}</strong>
                {ride.ride_day ? (
                  <span className="ml-2 text-sm text-[var(--pc-muted)]">
                    {ride.ride_day}
                  </span>
                ) : null}
              </button>
            ))}
          </div>
        </section>
      ) : null}
      {modalOpen && selectedRideUuid ? (
        <ActivityDetailModal
          rideUuid={selectedRideUuid}
          units={
            units ??
            athlete?.units ??
            "metric"
          }
          onClose={() => setModalOpen(false)}
          onChanged={() => undefined}
          onPatch={onPatchRide}
          onDelete={onDeleteRide}
          onRetryStrava={onRetryStrava}
          onExtractRoute={onExtractRoute}
        />
      ) : null}
    </main>
  );
}
