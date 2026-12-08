import {
  parseFitAndComputeSummary as parseFitAndComputeSummaryRaw,
  parseGpxRoute as parseGpxRouteRaw,
  validateAndFlattenWorkout as validateAndFlattenWorkoutRaw,
} from "./pkg/paincave_core_wasm.js";

export function parseFitAndComputeSummary(
  bytes: Uint8Array,
  thresholdsJson: string,
): string {
  return parseFitAndComputeSummaryRaw(bytes, thresholdsJson);
}

export function parseGpxRoute(xml: string, fallbackName: string): string {
  return parseGpxRouteRaw(xml, fallbackName);
}

export function validateAndFlattenWorkout(
  specJson: string,
  ftpWatts: number,
): string {
  return validateAndFlattenWorkoutRaw(specJson, ftpWatts);
}
