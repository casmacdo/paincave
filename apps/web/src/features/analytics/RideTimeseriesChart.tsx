import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import uPlot from "uplot";

import type {
  RideTimeseriesPoint,
  RideTimeseriesResponse,
} from "./analyticsTypes";
import { getRideTimeseries } from "./analyticsApi";
import {
  isHrOnlyRide,
  isTimeseriesResponseCurrent,
} from "./chartHelpers";
import { UPlotChart } from "./UPlotChart";

type TimeseriesLoader = (
  rideUuid: string,
  bucketSeconds: number,
) => Promise<RideTimeseriesResponse>;

export interface RideTimeseriesChartProps {
  rideUuid?: string | null;
  ride_uuid?: string | null;
  selectedRideUuid?: string | null;
  bucketSeconds?: number;
  bucket_seconds?: number;
  sport?: string | null;
  points?: readonly RideTimeseriesPoint[] | null;
  initialPoints?: readonly RideTimeseriesPoint[] | null;
  data?: readonly RideTimeseriesPoint[] | null;
  onLoadTimeseries?: TimeseriesLoader;
  onLoad?: TimeseriesLoader;
  onBucketChange?: (bucketSeconds: number) => void;
  testId?: string;
}

export function rideTimeseriesQueryKey(
  rideUuid: string,
  bucketSeconds: number,
): readonly [string, string, number] {
  return ["ride-timeseries", rideUuid, bucketSeconds];
}

export function RideTimeseriesChart({
  rideUuid,
  ride_uuid,
  selectedRideUuid,
  bucketSeconds,
  bucket_seconds,
  sport,
  points,
  initialPoints,
  data,
  onLoadTimeseries,
  onLoad,
  onBucketChange,
  testId = "ride-timeseries-chart",
}: RideTimeseriesChartProps) {
  const { t } = useTranslation();
  const resolvedRideUuid =
    rideUuid ?? ride_uuid ?? selectedRideUuid ?? "";
  const initialBucket =
    bucketSeconds ?? bucket_seconds ?? 15;
  const [bucket, setBucket] = useState(initialBucket);
  const [loadedPoints, setLoadedPoints] =
    useState<RideTimeseriesPoint[]>([]);
  const [loading, setLoading] = useState(false);
  const requestSequenceRef = useRef(0);
  const keyRef = useRef(
    rideTimeseriesQueryKey(resolvedRideUuid, bucket),
  );

  useEffect(() => {
    const nextBucket = bucketSeconds ?? bucket_seconds;
    if (nextBucket !== undefined) {
      setBucket(nextBucket);
      keyRef.current = rideTimeseriesQueryKey(
        resolvedRideUuid,
        nextBucket,
      );
    }
  }, [bucketSeconds, bucket_seconds, resolvedRideUuid]);

  useEffect(() => {
    const nextKey = rideTimeseriesQueryKey(resolvedRideUuid, bucket);
    keyRef.current = nextKey;
    if (points !== undefined || data !== undefined) {
      setLoadedPoints([]);
      setLoading(false);
      return;
    }
    if (!resolvedRideUuid) {
      setLoadedPoints([]);
      setLoading(false);
      return;
    }

    const requestSequence = ++requestSequenceRef.current;
    setLoading(true);
    const loader = onLoadTimeseries ?? onLoad ?? getRideTimeseries;
    void loader(resolvedRideUuid, bucket)
      .then((response) => {
        if (
          requestSequence !== requestSequenceRef.current ||
          keyRef.current[1] !== resolvedRideUuid ||
          keyRef.current[2] !== bucket ||
          !isTimeseriesResponseCurrent(
            response,
            resolvedRideUuid,
            bucket,
          )
        ) {
          return;
        }
        setLoadedPoints([...response.points]);
      })
      .catch(() => {
        if (requestSequence === requestSequenceRef.current) {
          setLoadedPoints([]);
        }
      })
      .finally(() => {
        if (requestSequence === requestSequenceRef.current) {
          setLoading(false);
        }
      });
  }, [
    bucket,
    data,
    onLoad,
    onLoadTimeseries,
    points,
    resolvedRideUuid,
  ]);

  const resolvedPoints = useMemo(() => {
    if (points !== undefined) return [...(points ?? [])];
    if (data !== undefined) return [...(data ?? [])];
    if (initialPoints !== undefined) return [...(initialPoints ?? [])];
    return [...loadedPoints];
  }, [data, initialPoints, loadedPoints, points]);

  if (loading && resolvedPoints.length === 0) {
    return (
      <p className="text-sm text-[var(--pc-muted)]" data-testid={testId}>
        {t("common.loading")}
      </p>
    );
  }
  if (resolvedPoints.length < 2) {
    return (
      <p className="text-sm text-[var(--pc-muted)]" data-testid={testId}>
        {t("analytics.no_timeseries")}
      </p>
    );
  }

  const hidePower = isHrOnlyRide(sport, resolvedPoints);
  const maxTime = resolvedPoints.reduce(
    (maximum, point) => Math.max(maximum, point.t_s),
    1,
  );
  const hasHr = resolvedPoints.some(
    (point) => typeof point.hr_bpm === "number",
  );
  const hasCadence = resolvedPoints.some(
    (point) => typeof point.cadence_rpm === "number",
  );
  const hasSpeed = resolvedPoints.some(
    (point) => typeof point.speed_kph === "number",
  );
  const powerValues = hidePower
    ? resolvedPoints.map(() => null)
    : resolvedPoints.map((point) => point.watts ?? null);
  const hrValues = resolvedPoints.map((point) => point.hr_bpm ?? null);
  const cadenceValues = resolvedPoints.map(
    (point) => point.cadence_rpm ?? null,
  );
  const speedValues = resolvedPoints.map(
    (point) => point.speed_kph ?? null,
  );
  const plotData: uPlot.AlignedData = [
    resolvedPoints.map((point) => point.t_s),
    powerValues,
    hrValues,
    cadenceValues,
    speedValues,
  ];
  const series: uPlot.Series[] = [
    {},
    {
      label: t("analytics.power"),
      stroke: "#55705a",
      width: 2,
      show: !hidePower,
    },
  ];
  if (hasHr) {
    series.push({
      label: t("analytics.heart_rate"),
      stroke: "#a75f4f",
      width: 2,
    });
  }
  if (hasCadence) {
    series.push({
      label: t("analytics.cadence"),
      stroke: "#58768a",
      width: 2,
    });
  }
  if (hasSpeed) {
    series.push({
      label: t("analytics.speed"),
      stroke: "#7c6c82",
      width: 2,
    });
  }
  const options: uPlot.Options = {
    width: 720,
    height: 260,
    padding: [12, 12, 0, 12],
    scales: {
      x: { range: [0, Math.max(maxTime, 1)] },
      y: { range: (_plot, min, max) => [0, Math.max(max, 10)] },
    },
    axes: [
      { stroke: "#6f7468", grid: { stroke: "#ddd5c5" } },
      {
        stroke: "#6f7468",
        grid: { stroke: "#ddd5c5" },
        size: 56,
      },
    ],
    series,
  };

  return (
    <div data-testid={testId}>
      <div className="mb-2 flex flex-wrap items-center gap-2">
        {[5, 15, 30, 60].map((bucketOption) => (
          <button
            type="button"
            key={bucketOption}
            className={
              bucket === bucketOption
                ? "rounded-lg bg-[var(--pc-green)] px-3 py-1 text-xs text-white"
                : "rounded-lg border border-[var(--pc-border)] px-3 py-1 text-xs"
            }
            aria-pressed={bucket === bucketOption}
            onClick={() => {
              setBucket(bucketOption);
              onBucketChange?.(bucketOption);
            }}
            data-testid={`ride-timeseries-bucket-${bucketOption}`}
          >
            {bucketOption}s
          </button>
        ))}
      </div>
      <UPlotChart
        data={plotData}
        options={options}
        ariaLabel={t("analytics.timeseries")}
        resetKey={`${resolvedRideUuid}:${bucket}`}
        height={260}
      />
      {hidePower ? (
        <p className="mt-2 text-xs text-[var(--pc-muted)]">
          {t("analytics.power_hidden")}
        </p>
      ) : null}
    </div>
  );
}
