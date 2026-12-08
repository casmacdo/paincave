import {
  createContext,
  useCallback,
  useContext,
  useMemo,
  type ReactNode,
} from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import { apiFetch } from "../lib/api";

export interface AthleteProfileData {
  display_name: string;
  timezone: string;
  units: "metric" | "imperial";
  primary_sports: string[];
  features: {
    indoor_trainer?: boolean;
  };
  default_route_id: string | null;
}

export interface AthleteThresholdData {
  id: string;
  effective_from: string;
  ftp_watts: number | null;
  threshold_pace_s_per_km: number | null;
  lthr_bpm: number | null;
  hrmax_bpm: number | null;
  hrrest_bpm: number | null;
  cp_watts: number | null;
  w_prime_j: number | null;
  weight_kg: number | null;
  notes: string | null;
}

interface ProfileResponse {
  profile?: AthleteProfileData;
}

interface ThresholdsResponse {
  thresholds?: AthleteThresholdData[];
}

export interface AthleteContextValue {
  profile: AthleteProfileData | null;
  thresholds: AthleteThresholdData[];
  latestThreshold: AthleteThresholdData | null;
  ftpWatts: number;
  weightKg: number;
  lthrBpm: number | null;
  hrmaxBpm: number | null;
  units: "metric" | "imperial";
  indoorTrainerEnabled: boolean;
  defaultRouteId: string | null;
  refreshAthlete: () => Promise<void>;
}

const DEFAULT_ATHLETE: AthleteContextValue = {
  profile: null,
  thresholds: [],
  latestThreshold: null,
  ftpWatts: 250,
  weightKg: 75,
  lthrBpm: null,
  hrmaxBpm: null,
  units: "metric",
  indoorTrainerEnabled: true,
  defaultRouteId: null,
  refreshAthlete: async () => undefined,
};

const AthleteContext = createContext<AthleteContextValue>(DEFAULT_ATHLETE);

export function AthleteProvider({ children }: { children: ReactNode }) {
  const queryClient = useQueryClient();

  const profileQuery = useQuery({
    queryKey: ["athlete", "profile"],
    queryFn: () => apiFetch<ProfileResponse>("/api/athlete/profile"),
    staleTime: 60_000,
  });

  const thresholdsQuery = useQuery({
    queryKey: ["athlete", "thresholds"],
    queryFn: () => apiFetch<ThresholdsResponse>("/api/athlete/thresholds"),
    staleTime: 60_000,
  });

  const refreshAthlete = useCallback(async () => {
    await Promise.all([
      queryClient.invalidateQueries({ queryKey: ["athlete", "profile"] }),
      queryClient.invalidateQueries({ queryKey: ["athlete", "thresholds"] }),
    ]);
  }, [queryClient]);

  const value = useMemo<AthleteContextValue>(() => {
    const profile = profileQuery.data?.profile ?? null;
    const thresholds = thresholdsQuery.data?.thresholds ?? [];
    const latestThreshold = thresholds[0] ?? null;
    const ftpWatts =
      typeof latestThreshold?.ftp_watts === "number" && latestThreshold.ftp_watts > 0
        ? latestThreshold.ftp_watts
        : 250;
    const weightKg =
      typeof latestThreshold?.weight_kg === "number" && latestThreshold.weight_kg > 0
        ? latestThreshold.weight_kg
        : 75;
    return {
      profile,
      thresholds,
      latestThreshold,
      ftpWatts,
      weightKg,
      lthrBpm: latestThreshold?.lthr_bpm ?? null,
      hrmaxBpm: latestThreshold?.hrmax_bpm ?? null,
      units: profile?.units === "imperial" ? "imperial" : "metric",
      indoorTrainerEnabled: profile?.features?.indoor_trainer !== false,
      defaultRouteId: profile?.default_route_id ?? null,
      refreshAthlete,
    };
  }, [profileQuery.data, thresholdsQuery.data, refreshAthlete]);

  return (
    <AthleteContext.Provider value={value}>
      {children}
    </AthleteContext.Provider>
  );
}

export function useAthlete(): AthleteContextValue {
  return useContext(AthleteContext);
}
