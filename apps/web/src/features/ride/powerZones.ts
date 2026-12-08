export type PowerZoneId = "Z1" | "Z2" | "Z3" | "Z4" | "Z5" | "Z6" | "Z7";

export interface PowerZoneInfo {
  id: PowerZoneId;
  color: string;
  fillTop: string;
  fillBottom: string;
}

const ZONES: readonly PowerZoneInfo[] = [
  { id: "Z1", color: "#8b857a", fillTop: "rgba(139,133,122,0.16)", fillBottom: "rgba(139,133,122,0.02)" },
  { id: "Z2", color: "#2e7d9b", fillTop: "rgba(46,125,155,0.18)", fillBottom: "rgba(46,125,155,0.02)" },
  { id: "Z3", color: "#2d8a5e", fillTop: "rgba(45,138,94,0.18)", fillBottom: "rgba(45,138,94,0.02)" },
  { id: "Z4", color: "#c9820a", fillTop: "rgba(201,130,10,0.18)", fillBottom: "rgba(201,130,10,0.02)" },
  { id: "Z5", color: "#d4502a", fillTop: "rgba(212,80,42,0.20)", fillBottom: "rgba(212,80,42,0.03)" },
  { id: "Z6", color: "#b83232", fillTop: "rgba(184,50,50,0.20)", fillBottom: "rgba(184,50,50,0.03)" },
  { id: "Z7", color: "#6e4499", fillTop: "rgba(110,68,153,0.22)", fillBottom: "rgba(110,68,153,0.03)" },
];

export function classifyPowerZone(
  watts: number | null | undefined,
  ftpWatts: number,
): PowerZoneInfo {
  const safeFtp = ftpWatts > 0 ? ftpWatts : 250;
  const pct = typeof watts === "number" && Number.isFinite(watts) ? watts / safeFtp : 0;
  if (pct < 0.55) return ZONES[0]!;
  if (pct <= 0.75) return ZONES[1]!;
  if (pct <= 0.90) return ZONES[2]!;
  if (pct <= 1.05) return ZONES[3]!;
  if (pct <= 1.20) return ZONES[4]!;
  if (pct <= 1.50) return ZONES[5]!;
  return ZONES[6]!;
}

export type CadenceFeedback = "spin_up" | "on_target" | "ease" | null;

export function evaluateCadenceFeedback(
  cadenceRpm: number | null | undefined,
  targetCadenceRpm: number | null | undefined,
): CadenceFeedback {
  if (
    typeof cadenceRpm !== "number" ||
    !Number.isFinite(cadenceRpm) ||
    cadenceRpm <= 0 ||
    typeof targetCadenceRpm !== "number" ||
    !Number.isFinite(targetCadenceRpm) ||
    targetCadenceRpm <= 0
  ) {
    return null;
  }
  const delta = cadenceRpm - targetCadenceRpm;
  if (delta < -5) return "spin_up";
  if (delta > 5) return "ease";
  return "on_target";
}

export function formatClock(seconds: number): string {
  const safe = Math.max(0, Math.round(seconds));
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const secs = safe % 60;
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
  }
  return `${minutes}:${String(secs).padStart(2, "0")}`;
}
