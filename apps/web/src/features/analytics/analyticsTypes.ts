export type UnitSystem = "metric" | "imperial";

export interface PmcPoint {
  day: string;
  total_tss?: number | null;
  ctl?: number | null;
  atl?: number | null;
  tsb?: number | null;
  ramp_rate_7d?: number | null;
}

export interface MmpPoint {
  duration_s: number;
  watts?: number | null;
  w_per_kg?: number | null;
}

export interface HrvPoint {
  day: string;
  hrv_rmssd_ms?: number | null;
  hrv_status?: string | null;
  source?: string | null;
}

export interface RideTimeseriesPoint {
  t_s: number;
  watts?: number | null;
  hr_bpm?: number | null;
  cadence_rpm?: number | null;
  speed_kph?: number | null;
  lat_deg?: number | null;
  lon_deg?: number | null;
  elevation_m?: number | null;
}

export interface RideTimeseriesResponse {
  ride_uuid?: string | null;
  name?: string | null;
  bucket_seconds?: number | null;
  raw_samples?: number | null;
  points: RideTimeseriesPoint[];
}

export interface RideRecord {
  ride_uuid: string;
  name?: string | null;
  sport?: string | null;
  ride_day?: string | null;
  started_at?: string | null;
  duration_s?: number | null;
  elapsed_s?: number | null;
  distance_m?: number | null;
  elevation_gain_m?: number | null;
  elevation_loss_m?: number | null;
  avg_power?: number | null;
  np_watts?: number | null;
  avg_hr?: number | null;
  max_hr?: number | null;
  avg_cadence?: number | null;
  tss?: number | null;
  rpe?: number | null;
  feel?: number | null;
  notes?: string | null;
  ftp_snapshot?: number | null;
  lthr_snapshot?: number | null;
  weight_kg_snapshot?: number | null;
  fit_bytes?: number | null;
  r2_fit_key?: string | null;
  strava_upload_status?: string | null;
  strava_error?: string | null;
  source?: string | null;
  [key: string]: unknown;
}

export interface RideDetailResponse {
  ride: RideRecord;
  intervals?: unknown[];
  peaks?: unknown[];
  laps?: unknown[];
  [key: string]: unknown;
}

export interface FitnessOverview {
  current_pmc?: PmcPoint | null;
  daily_pmc?: PmcPoint[] | null;
  weekly_rollups?: unknown[];
  mmp_42d?: MmpPoint[] | null;
  mmp_90d?: MmpPoint[] | null;
  cp_estimate_42d?: {
    cp_watts?: number | null;
    w_prime_j?: number | null;
  } | null;
}

export interface BiometricsResponse {
  summary?: {
    latest?: HrvPoint | null;
    hrv_7d_avg?: number | null;
  } | null;
  biometrics?: HrvPoint[] | null;
  days?: number | null;
}

export interface AthleteProfileResponse {
  profile?: {
    units?: UnitSystem | string | null;
  } | null;
  latest_thresholds?: {
    weight_kg?: number | null;
  } | null;
}
