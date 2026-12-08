import type {
  MmpPoint,
  PmcPoint,
  RideTimeseriesPoint,
  RideTimeseriesResponse,
} from "./analyticsTypes";

export function finiteNumber(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

export function sortPmcPoints(points: readonly PmcPoint[]): PmcPoint[] {
  return [...points].sort((left, right) =>
    left.day.localeCompare(right.day),
  );
}

export function unionMmpDurations(
  mmp42d: readonly MmpPoint[],
  mmp90d: readonly MmpPoint[],
): number[] {
  const durations = new Set<number>();
  for (const point of mmp42d) {
    if (finiteNumber(point.duration_s) !== null) {
      durations.add(point.duration_s);
    }
  }
  for (const point of mmp90d) {
    if (finiteNumber(point.duration_s) !== null) {
      durations.add(point.duration_s);
    }
  }
  return [...durations].sort((left, right) => left - right);
}

export interface UnionMmpData {
  durations: number[];
  watts42d: Array<number | null>;
  watts90d: Array<number | null>;
}

export function buildUnionMmpData(
  mmp42d: readonly MmpPoint[],
  mmp90d: readonly MmpPoint[],
): UnionMmpData {
  const durations = unionMmpDurations(mmp42d, mmp90d);
  const watts42d = new Map<number, number>();
  const watts90d = new Map<number, number>();
  for (const point of mmp42d) {
    const watts = finiteNumber(point.watts);
    if (watts !== null) watts42d.set(point.duration_s, watts);
  }
  for (const point of mmp90d) {
    const watts = finiteNumber(point.watts);
    if (watts !== null) watts90d.set(point.duration_s, watts);
  }
  return {
    durations,
    watts42d: durations.map((duration) => watts42d.get(duration) ?? null),
    watts90d: durations.map((duration) => watts90d.get(duration) ?? null),
  };
}

export const unionMmpPoints = buildUnionMmpData;
export const buildMmpUnionData = buildUnionMmpData;

export function isHrOnlyRide(
  sport: string | null | undefined,
  points: readonly RideTimeseriesPoint[],
): boolean {
  if (sport?.trim().toLowerCase() === "running") return true;
  return !points.some((point) => finiteNumber(point.watts) !== null);
}

export const shouldHidePowerAxis = isHrOnlyRide;

export function isTimeseriesResponseCurrent(
  response: RideTimeseriesResponse,
  rideUuid: string,
  bucketSeconds: number,
): boolean {
  if (
    response.ride_uuid &&
    response.ride_uuid !== rideUuid
  ) {
    return false;
  }
  if (
    response.bucket_seconds !== null &&
    response.bucket_seconds !== undefined &&
    response.bucket_seconds !== bucketSeconds
  ) {
    return false;
  }
  return true;
}

export const isStaleBucketResponse = (
  response: RideTimeseriesResponse,
  rideUuid: string,
  bucketSeconds: number,
): boolean =>
  !isTimeseriesResponseCurrent(response, rideUuid, bucketSeconds);

export function formatMmpDuration(durationSeconds: number): string {
  if (durationSeconds >= 3600) {
    const hours = durationSeconds / 3600;
    return `${hours.toFixed(hours % 1 === 0 ? 0 : 1)} h`;
  }
  if (durationSeconds >= 60) {
    const minutes = durationSeconds / 60;
    return `${minutes.toFixed(minutes % 1 === 0 ? 0 : 1)} min`;
  }
  return `${durationSeconds} s`;
}
