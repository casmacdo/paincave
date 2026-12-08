import type { FetchImplementation } from "../../lib/api";
import { apiPost } from "../../lib/api";
import type { LiveStreamKind } from "@paincave/contracts";

export interface HrvMeasurementStatusLike {
  phase: "idle" | "measuring" | "complete" | "cancelled" | "insufficient_data";
  elapsed_s?: number;
  remaining_s?: number;
  rr_count?: number;
  rmssd_ms?: number | null;
  average_hr_bpm?: number | null;
  started_at_utc?: string | null;
  recent_hr_bpm?: number[];
  recent_rr_ms?: number[];
  recent_ecg_uv?: number[];
  ecg_available?: boolean;
  ecg_running?: boolean;
}

export interface LiveStreamStatusLike {
  hr_running?: boolean;
  rr_running?: boolean;
  ecg_running?: boolean;
  acc_running?: boolean;
  battery_pct?: number | null;
  recent_hr_bpm?: number[];
  recent_rr_ms?: number[];
  recent_ecg_uv?: number[];
  recent_acc?: Array<{
    x_mg?: number;
    y_mg?: number;
    z_mg?: number;
  }>;
}

export interface PolarHrvSavePayload {
  day: null;
  hrv_rmssd_ms: number;
  average_hr_bpm: number | null;
  rr_count: number;
  duration_s: number;
}

export type PolarHrvAttemptKey = readonly [string, number];

export function createPolarHrvAttemptKey(
  startedAtUtc: string,
  rrCount: number,
): PolarHrvAttemptKey {
  return [startedAtUtc, rrCount];
}

export const buildPolarHrvAttemptKey = createPolarHrvAttemptKey;
export const polarHrvAttemptKey = createPolarHrvAttemptKey;
export const measurementAttemptKey = createPolarHrvAttemptKey;

export function samePolarHrvAttemptKey(
  left: PolarHrvAttemptKey,
  right: PolarHrvAttemptKey,
): boolean {
  return left[0] === right[0] && left[1] === right[1];
}

export function polarHrvAttemptKeyId(
  key: PolarHrvAttemptKey,
): string {
  return `${key[0]}:${key[1]}`;
}

export function buildPolarHrvPayload(
  statusOrRmssd:
    | HrvMeasurementStatusLike
    | number,
  averageHrBpm?: number | null,
  rrCount?: number,
  durationS?: number,
): PolarHrvSavePayload {
  if (typeof statusOrRmssd === "number") {
    return {
      day: null,
      hrv_rmssd_ms: statusOrRmssd,
      average_hr_bpm: averageHrBpm ?? null,
      rr_count: rrCount ?? 0,
      duration_s: durationS ?? 0,
    };
  }
  return {
    day: null,
    hrv_rmssd_ms: statusOrRmssd.rmssd_ms ?? 0,
    average_hr_bpm: statusOrRmssd.average_hr_bpm ?? null,
    rr_count: statusOrRmssd.rr_count ?? 0,
    duration_s: statusOrRmssd.elapsed_s ?? 0,
  };
}

export const createPolarHrvSavePayload = buildPolarHrvPayload;

export interface LiveStreamSelection {
  heartRate: boolean;
  rrIntervals: boolean;
  ecg: boolean;
  accelerometer: boolean;
}

export function canStartLiveStreams(
  selection: LiveStreamSelection,
): boolean {
  return (
    selection.heartRate ||
    selection.rrIntervals ||
    selection.ecg ||
    selection.accelerometer
  );
}

export function selectedLiveStreamKinds(
  selection: LiveStreamSelection,
): LiveStreamKind[] {
  const streams: LiveStreamKind[] = [];
  if (selection.heartRate) streams.push("heart_rate");
  if (selection.rrIntervals) streams.push("rr_intervals");
  if (selection.ecg) streams.push("ecg");
  if (selection.accelerometer) streams.push("accelerometer");
  return streams;
}

export async function savePolarHrv(
  payload: PolarHrvSavePayload,
  fetchImplementation?: FetchImplementation,
): Promise<{ ok: boolean }> {
  return apiPost<{ ok: boolean }>(
    "/api/fitness/biometrics/polar",
    payload,
    fetchImplementation,
  );
}

export const savePolarHrvMeasurement = savePolarHrv;
