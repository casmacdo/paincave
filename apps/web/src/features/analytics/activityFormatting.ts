import type { UnitSystem } from "./analyticsTypes";

export function resolveUnitSystem(
  units: UnitSystem | string | null | undefined,
): UnitSystem {
  return units?.trim().toLowerCase() === "imperial"
    ? "imperial"
    : "metric";
}

export function isImperialUnits(
  units: UnitSystem | string | null | undefined,
): boolean {
  return resolveUnitSystem(units) === "imperial";
}

export function formatActivityDistance(
  distanceM: number | null | undefined,
  units: UnitSystem | string | null | undefined,
): string {
  if (typeof distanceM !== "number" || !Number.isFinite(distanceM)) {
    return "--";
  }
  if (isImperialUnits(units)) {
    return `${(distanceM / 1609.344).toFixed(1)} mi`;
  }
  return `${(distanceM / 1000).toFixed(1)} km`;
}

export function formatActivityElevation(
  elevationM: number | null | undefined,
  units: UnitSystem | string | null | undefined,
): string {
  if (typeof elevationM !== "number" || !Number.isFinite(elevationM)) {
    return "--";
  }
  if (isImperialUnits(units)) {
    return `${Math.round(elevationM * 3.280839895)} ft`;
  }
  return `${Math.round(elevationM)} m`;
}

export function formatActivityWeight(
  weightKg: number | null | undefined,
  units: UnitSystem | string | null | undefined,
): string {
  if (typeof weightKg !== "number" || !Number.isFinite(weightKg)) {
    return "--";
  }
  if (isImperialUnits(units)) {
    return `${(weightKg * 2.2046226218).toFixed(1)} lb`;
  }
  return `${weightKg.toFixed(1)} kg`;
}

export function formatActivityPace(
  paceSecondsPerKm: number | null | undefined,
  units: UnitSystem | string | null | undefined,
): string {
  if (
    typeof paceSecondsPerKm !== "number" ||
    !Number.isFinite(paceSecondsPerKm)
  ) {
    return "--";
  }
  const pace =
    isImperialUnits(units)
      ? paceSecondsPerKm * 1.609344
      : paceSecondsPerKm;
  const minutes = Math.floor(pace / 60);
  const seconds = Math.round(pace - minutes * 60);
  const normalizedMinutes =
    seconds === 60 ? minutes + 1 : minutes;
  const normalizedSeconds = seconds === 60 ? 0 : seconds;
  return `${normalizedMinutes}:${normalizedSeconds.toString().padStart(2, "0")}${isImperialUnits(units) ? "/mi" : "/km"}`;
}

export function formatActivitySpeed(
  speedKph: number | null | undefined,
  units: UnitSystem | string | null | undefined,
): string {
  if (typeof speedKph !== "number" || !Number.isFinite(speedKph)) {
    return "--";
  }
  if (isImperialUnits(units)) {
    return `${(speedKph * 0.6213711922).toFixed(1)} mph`;
  }
  return `${speedKph.toFixed(1)} km/h`;
}
