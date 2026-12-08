import type { AppLanguage } from "../../lib/i18n";

export type WorkoutExportFormat = "fit" | "zwo" | "erg" | "mrc";

export type WorkoutFetchImplementation = (
  input: RequestInfo | URL,
  init?: RequestInit,
) => Promise<Response>;

export function getWorkoutExportUrl(
  workoutId: string,
  format: WorkoutExportFormat,
): string {
  return `/api/workouts/${encodeURIComponent(workoutId)}/export.${format}`;
}

export function sanitizeWorkoutFilename(name: string): string {
  const cleaned = name
    .replace(/[^A-Za-z0-9_-]+/gu, "_")
    .replace(/^_+|_+$/gu, "");
  return cleaned || "workout";
}

export async function downloadWorkoutExport(
  workoutId: string,
  name: string,
  format: WorkoutExportFormat,
  fetchImplementation: WorkoutFetchImplementation = globalThis.fetch,
): Promise<void> {
  const response = await fetchImplementation(getWorkoutExportUrl(workoutId, format));
  if (!response.ok) throw new Error("workouts.import_errors.export_failed");
  const blob = await response.blob();
  if (typeof URL.createObjectURL !== "function") {
    throw new Error("workouts.import_errors.download_unavailable");
  }
  const objectUrl = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = objectUrl;
  anchor.download = `${sanitizeWorkoutFilename(name)}.${format}`;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  URL.revokeObjectURL(objectUrl);
}
