import {
  apiDelete,
  apiGet,
  apiPatch,
  apiPost,
} from "../../lib/api";
import type {
  AthleteProfileResponse,
  BiometricsResponse,
  FitnessOverview,
  RideDetailResponse,
  RideRecord,
  RideTimeseriesResponse,
} from "./analyticsTypes";

export async function getFitnessOverview(
  days = 42,
): Promise<FitnessOverview> {
  return apiGet<FitnessOverview>(
    `/api/fitness/overview?days=${encodeURIComponent(String(days))}`,
  );
}

export async function getBiometricsHistory(
  days = 30,
): Promise<BiometricsResponse> {
  return apiGet<BiometricsResponse>(
    `/api/fitness/biometrics?days=${encodeURIComponent(String(days))}`,
  );
}

export async function getRideDetail(
  rideUuid: string,
): Promise<RideDetailResponse> {
  return apiGet<RideDetailResponse>(
    `/api/rides/${encodeURIComponent(rideUuid)}`,
  );
}

export async function getRideTimeseries(
  rideUuid: string,
  bucketSeconds = 15,
): Promise<RideTimeseriesResponse> {
  return apiGet<RideTimeseriesResponse>(
    `/api/rides/${encodeURIComponent(rideUuid)}/timeseries?bucket_seconds=${encodeURIComponent(String(bucketSeconds))}`,
  );
}

export async function getRidesPage(
  limit = 20,
  offset = 0,
  sport?: string,
  query?: string,
): Promise<{ rides: RideRecord[]; total: number }> {
  const parameters = new URLSearchParams();
  parameters.set("limit", String(limit));
  parameters.set("offset", String(offset));
  if (sport && sport !== "all") parameters.set("sport", sport);
  if (query?.trim()) parameters.set("q", query.trim());
  return apiGet<{ rides: RideRecord[]; total: number }>(
    `/api/rides?${parameters.toString()}`,
  );
}

export async function getAthleteProfile(): Promise<AthleteProfileResponse> {
  return apiGet<AthleteProfileResponse>("/api/athlete/profile");
}

export async function retryStravaUpload(
  rideUuid: string,
): Promise<{ ride_uuid: string; status: string; error?: string | null }> {
  return apiPost(
    `/api/strava/retry/${encodeURIComponent(rideUuid)}`,
  );
}

export async function extractRouteFromRide(
  rideUuid: string,
): Promise<{ route: { id: string; name: string } }> {
  return apiPost(
    `/api/rides/${encodeURIComponent(rideUuid)}/extract-route`,
  );
}

export async function deleteRide(
  rideUuid: string,
): Promise<{ ok: boolean }> {
  return apiDelete(
    `/api/rides/${encodeURIComponent(rideUuid)}`,
  );
}

export async function patchRideRecord(
  rideUuid: string,
  payload: {
    name?: string;
    notes?: string;
    rpe?: number | null;
    feel?: number | null;
  },
): Promise<RideDetailResponse> {
  return apiPatch<RideDetailResponse>(
    `/api/rides/${encodeURIComponent(rideUuid)}`,
    payload,
  );
}

export function rideFitDownloadUrl(rideUuid: string): string {
  return `/api/rides/${encodeURIComponent(rideUuid)}/fit`;
}

export const loadFitnessOverview = getFitnessOverview;
export const loadBiometricsHistory = getBiometricsHistory;
export const loadRideDetail = getRideDetail;
export const loadRideTimeseries = getRideTimeseries;
export const loadRides = getRidesPage;
