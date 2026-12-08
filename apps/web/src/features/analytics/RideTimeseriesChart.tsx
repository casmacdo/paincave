import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import uPlot from "uplot";

import { formatClock } from "../ride/powerZones";
import { getRideTimeseries } from "./analyticsApi";
import type {
  RideTimeseriesPoint,
  RideTimeseriesResponse,
} from "./analyticsTypes";
import { isHrOnlyRide, isTimeseriesResponseCurrent } from "./chartHelpers";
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
  onPointsLoaded?: (points: RideTimeseriesPoint[]) => void;
  onHoverIndex?: (index: number | null) => void;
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
  onPointsLoaded,
  onHoverIndex,
  testId = "ride-timeseries-chart",
}: RideTimeseriesChartProps) {
  const { t } = useTranslation();
  const resolvedRideUuid = rideUuid ?? ride_uuid ?? selectedRideUuid ?? "";
  const initialBucket = bucketSeconds ?? bucket_seconds ?? 15;
  const [bucket, setBucket] = useState(initialBucket);
  const [loadedPoints, setLoadedPoints] = useState<RideTimeseriesPoint[]>([]);
  const [loading, setLoading] = useState(false);
  const [hoverIdx, setHoverIdx] = useState<number | null>(null);
  const requestSequenceRef = useRef(0);
  const keyRef = useRef(rideTimeseriesQueryKey(resolvedRideUuid, bucket));

  useEffect(() => {
    const nextBucket = bucketSeconds ?? bucket_seconds;
    if (nextBucket !== undefined) {
      setBucket(nextBucket);
      keyRef.current = rideTimeseriesQueryKey(resolvedRideUuid, nextBucket);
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
          !isTimeseriesResponseCurrent(response, resolvedRideUuid, bucket)
        ) {
          return;
        }
        const nextPoints = [...response.points];
        setLoadedPoints(nextPoints);
        onPointsLoaded?.(nextPoints);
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
    onPointsLoaded,
    points,
    resolvedRideUuid,
  ]);

  const resolvedPoints = useMemo(() => {
    if (points !== undefined) return [...(points ?? [])];
    if (data !== undefined) return [...(data ?? [])];
    if (initialPoints !== undefined) return [...(initialPoints ?? [])];
    return [...loadedPoints];
  }, [data, initialPoints, loadedPoints, points]);

  const hoverRef = useRef(onHoverIndex);
  hoverRef.current = onHoverIndex;

  const { plotData, options, hidePower } = useMemo(() => {
    const hrOnly = isHrOnlyRide(sport, resolvedPoints);
    const maxTime = resolvedPoints.reduce(
      (maximum, point) => Math.max(maximum, point.t_s),
      1,
    );
    const hasHr = resolvedPoints.some((point) => typeof point.hr_bpm === "number");
    const hasCadence = resolvedPoints.some(
      (point) => typeof point.cadence_rpm === "number",
    );
    const hasSpeed = resolvedPoints.some(
      (point) => typeof point.speed_kph === "number",
    );

    const columns: Array<Array<number | null>> = [
      resolvedPoints.map((point) => point.t_s),
    ];
    const series: uPlot.Series[] = [{}];

    if (!hrOnly) {
      columns.push(resolvedPoints.map((point) => point.watts ?? null));
      series.push({
        label: t("analytics.power"),
        stroke: "#2f7657",
        fill: "rgba(47, 118, 87, 0.08)",
        width: 2,
      });
    }
    if (hasHr) {
      columns.push(resolvedPoints.map((point) => point.hr_bpm ?? null));
      series.push({
        label: t("analytics.heart_rate"),
        stroke: "#a63d3d",
        width: 1.8,
      });
    }
    if (hasCadence) {
      columns.push(resolvedPoints.map((point) => point.cadence_rpm ?? null));
      series.push({
        label: t("analytics.cadence"),
        stroke: "#2c6478",
        width: 1.6,
      });
    }
    if (hasSpeed) {
      columns.push(resolvedPoints.map((point) => point.speed_kph ?? null));
      series.push({
        label: t("analytics.speed"),
        stroke: "#745184",
        width: 1.6,
      });
    }

    const opts: uPlot.Options = {
      width: 720,
      height: 240,
      padding: [12, 12, 0, 12],
      legend: { show: false },
      scales: {
        x: { time: false, range: [0, Math.max(maxTime, 1)] },
        y: { range: (_plot, _min, max) => [0, Math.max(max, 10)] },
      },
      axes: [
        {
          stroke: "#8e8e93",
          grid: { stroke: "#e5e5ea", width: 1 },
          values: (_plot, ticks) => ticks.map((v) => formatClock(v)),
        },
        {
          stroke: "#8e8e93",
          grid: { stroke: "#e5e5ea", width: 1 },
          size: 52,
        },
      ],
      hooks: {
        setCursor: [
          (u) => {
            const idx = u.cursor.idx;
            const next = typeof idx === "number" ? idx : null;
            setHoverIdx(next);
            hoverRef.current?.(next);
          },
        ],
      },
      series,
    };

    return {
      plotData: columns as uPlot.AlignedData,
      options: opts,
      hidePower: hrOnly,
    };
  }, [resolvedPoints, sport, t]);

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

  const activePoint =
    hoverIdx !== null && resolvedPoints[hoverIdx]
      ? resolvedPoints[hoverIdx]
      : null;

  return (
    <div data-testid={testId}>
      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
        <div className="pc-segmented" role="group">
          {[5, 15, 30, 60].map((bucketOption) => (
            <button
              type="button"
              key={bucketOption}
              className={bucket === bucketOption ? "active" : ""}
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
        <div className="flex flex-wrap items-center gap-3 text-xs text-[var(--pc-muted)]">
          {!hidePower ? (
            <span className="flex items-center gap-1">
              <span className="h-2 w-2 rounded-full bg-[#2f7657]" />
              {t("analytics.power")}
            </span>
          ) : null}
          <span className="flex items-center gap-1">
            <span className="h-2 w-2 rounded-full bg-[#a63d3d]" />
            {t("analytics.heart_rate")}
          </span>
          <span className="flex items-center gap-1">
            <span className="h-2 w-2 rounded-full bg-[#2c6478]" />
            {t("analytics.cadence")}
          </span>
        </div>
      </div>

      <UPlotChart
        data={plotData}
        options={options}
        ariaLabel={t("analytics.timeseries")}
        resetKey={`${resolvedRideUuid}:${bucket}:${resolvedPoints.length}`}
        height={240}
      />

      <div className="pc-hover-bar mt-2">
        {activePoint ? (
          <span className="font-medium tabular-nums text-[var(--pc-text)]">
            {[
              formatClock(activePoint.t_s),
              !hidePower && typeof activePoint.watts === "number"
                ? `${Math.round(activePoint.watts)} W`
                : "",
              typeof activePoint.hr_bpm === "number"
                ? `${Math.round(activePoint.hr_bpm)} bpm`
                : "",
              typeof activePoint.cadence_rpm === "number"
                ? `${Math.round(activePoint.cadence_rpm)} rpm`
                : "",
              typeof activePoint.speed_kph === "number"
                ? `${activePoint.speed_kph.toFixed(1)} km/h`
                : "",
            ]
              .filter(Boolean)
              .join(" · ")}
          </span>
        ) : (
          <span>{t("ride.chart_hover_hint")}</span>
        )}
      </div>

      {hidePower ? (
        <p className="mt-1.5 text-xs text-[var(--pc-muted)]">
          {t("analytics.power_hidden")}
        </p>
      ) : null}
    </div>
  );
}
