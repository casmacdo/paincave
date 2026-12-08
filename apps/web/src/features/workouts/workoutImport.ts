import i18next, { type AppLanguage } from "../../lib/i18n";
import type {
  CyclingCategory,
  CyclingWorkoutSpec,
  CyclingWorkoutStep,
  SteadyStep,
  RampStep,
  FreeRideStep,
} from "./workoutTree";

function translate(key: string, language?: AppLanguage): string {
  const value = language
    ? i18next.t(key, { lng: language })
    : i18next.t(key);
  return typeof value === "string" ? value : key;
}

function clamp(value: number, minimum: number, maximum: number): number {
  return Math.max(minimum, Math.min(maximum, value));
}

function stripExtension(filename: string): string {
  const base = filename.split(/[\\/]/u).pop() ?? filename;
  const dot = base.lastIndexOf(".");
  return dot > 0 ? base.slice(0, dot) : base;
}

function inferCategory(steps: CyclingWorkoutStep[]): CyclingCategory {
  let peak = 0;
  for (const step of steps) {
    if (step.type === "repeat") {
      for (const inner of step.steps) {
        if (inner.type === "steady") peak = Math.max(peak, inner.target_ftp ?? 0);
        if (inner.type === "ramp") {
          peak = Math.max(peak, inner.start_ftp ?? 0, inner.end_ftp ?? 0);
        }
      }
    } else if (step.type === "steady") {
      peak = Math.max(peak, step.target_ftp ?? 0);
    } else if (step.type === "ramp") {
      peak = Math.max(peak, step.start_ftp ?? 0, step.end_ftp ?? 0);
    }
  }
  if (peak >= 1.05) return "vo2max";
  if (peak >= 0.84) return "sweet_spot";
  if (peak >= 0.69) return "tempo";
  if (peak >= 0.5) return "endurance";
  return "recovery";
}

function parseAttributes(raw: string): Record<string, string> {
  const attributes: Record<string, string> = {};
  const expression = /([A-Za-z_][A-Za-z0-9_:.-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')/gu;
  for (const match of raw.matchAll(expression)) {
    const key = match[1]?.toLowerCase();
    const value = match[2] ?? match[3];
    if (key && value !== undefined) attributes[key] = value;
  }
  return attributes;
}

function positiveNumber(value: string | undefined): number | null {
  if (!value) return null;
  const parsed = Number.parseFloat(value);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
}

function positiveFtp(value: string | undefined): number | null {
  const parsed = positiveNumber(value);
  return parsed === null ? null : clamp(parsed, 0.05, 5);
}

function parseCadence(value: string | undefined): number | null {
  const parsed = positiveNumber(value);
  return parsed === null ? null : clamp(Math.round(parsed), 40, 140);
}

export function parseZwoXml(
  xmlText: string,
  fallbackName: string,
  language?: AppLanguage,
): CyclingWorkoutSpec {
  if (xmlText.length > 512 * 1024) {
    throw new Error("workouts.import_errors.file_too_large");
  }
  const workout = /<workout\b[^>]*>([\s\S]*?)<\/workout>/iu.exec(xmlText);
  if (!workout?.[1]) throw new Error("workouts.import_errors.invalid_zwo");
  const nameMatch = /<name\b[^>]*>([\s\S]*?)<\/name>/iu.exec(xmlText);
  const descriptionMatch =
    /<description\b[^>]*>([\s\S]*?)<\/description>/iu.exec(xmlText);
  const name =
    nameMatch?.[1]?.trim() ||
    stripExtension(fallbackName) ||
    translate("workouts.import_errors.default_name", language);
  const description = descriptionMatch?.[1]?.trim() ?? "";
  const warmup = translate("workouts.templates.steps.warmup", language);
  const cooldown = translate("workouts.templates.steps.cooldown", language);
  const work = translate("workouts.templates.steps.work", language);
  const recovery = translate("workouts.templates.steps.recovery", language);
  const steps: CyclingWorkoutStep[] = [];
  const expression =
    /<(SteadyState|Warmup|Cooldown|Ramp|IntervalsT|FreeRide)\b([^>]*?)\/?>/giu;

  for (const match of workout[1].matchAll(expression)) {
    const tag = match[1]?.toLowerCase();
    const attributes = parseAttributes(match[2] ?? "");
    if (!tag) continue;
    if (tag === "steadystate") {
      const duration = positiveNumber(attributes.duration);
      const ftp = positiveFtp(attributes.power);
      if (duration && ftp) {
        const step: SteadyStep = {
          type: "steady",
          duration_s: clamp(Math.round(duration), 5, 14400),
          target_ftp: ftp,
          target_watts: null,
          label: null,
          cadence_rpm: parseCadence(attributes.cadence),
          text_cue: null,
        };
        steps.push(step);
      }
    } else if (tag === "warmup" || tag === "cooldown" || tag === "ramp") {
      const duration = positiveNumber(attributes.duration);
      const low = positiveFtp(attributes.powerlow);
      const high = positiveFtp(attributes.powerhigh);
      if (duration && low && high) {
        const label =
          tag === "warmup" ? warmup : tag === "cooldown" ? cooldown : null;
        if (Math.abs(low - high) < 0.001) {
          steps.push({
            type: "steady",
            duration_s: clamp(Math.round(duration), 5, 14400),
            target_ftp: low,
            target_watts: null,
            label,
            cadence_rpm: parseCadence(attributes.cadence),
            text_cue: null,
          });
        } else {
          const step: RampStep = {
            type: "ramp",
            duration_s: clamp(Math.round(duration), 10, 7200),
            start_ftp: low,
            end_ftp: high,
            start_watts: null,
            end_watts: null,
            label,
            cadence_rpm: parseCadence(attributes.cadence),
            text_cue: null,
          };
          steps.push(step);
        }
      }
    } else if (tag === "intervalst") {
      const repeat = positiveNumber(attributes.repeat);
      const onDuration = positiveNumber(attributes.onduration);
      const onPower = positiveFtp(attributes.onpower);
      const offDuration = positiveNumber(attributes.offduration);
      const offPower = positiveFtp(attributes.offpower);
      if (!repeat || !onDuration || !onPower) continue;
      const intervalSteps: SteadyStep[] = [{
        type: "steady",
        duration_s: clamp(Math.round(onDuration), 5, 14400),
        target_ftp: onPower,
        target_watts: null,
        label: work,
        cadence_rpm: parseCadence(attributes.cadence),
        text_cue: null,
      }];
      if (offDuration && offPower) {
        intervalSteps.push({
          type: "steady",
          duration_s: clamp(Math.round(offDuration), 5, 14400),
          target_ftp: offPower,
          target_watts: null,
          label: recovery,
          cadence_rpm: parseCadence(attributes.cadenceresting),
          text_cue: null,
        });
      }
      if (repeat >= 2) {
        steps.push({ type: "repeat", count: clamp(Math.round(repeat), 2, 50), steps: intervalSteps });
      } else {
        intervalSteps.forEach((step) => steps.push(step));
      }
    } else if (tag === "freeride") {
      const duration = positiveNumber(attributes.duration);
      if (duration) {
        const step: FreeRideStep = {
          type: "free_ride",
          duration_s: clamp(Math.round(duration), 5, 14400),
          resistance_pct: null,
          label: translate("workouts.editor.free_ride", language),
          cadence_rpm: parseCadence(attributes.cadence),
          text_cue: null,
        };
        steps.push(step);
      }
    }
  }
  if (steps.length === 0) throw new Error("workouts.import_errors.no_steps");
  if (steps.length > 100) throw new Error("workouts.validation.step_limit");
  return {
    schema_version: 1,
    sport: "cycling",
    name: name.slice(0, 120),
    description: description.slice(0, 1000),
    category: inferCategory(steps),
    steps,
  };
}

export function parseErgOrMrcText(
  text: string,
  filename: string,
  fallbackFtpWatts = 250,
): CyclingWorkoutSpec {
  if (text.length > 512 * 1024) {
    throw new Error("workouts.import_errors.file_too_large");
  }
  let inHeader = false;
  let inData = false;
  let isPercent = filename.toLowerCase().endsWith(".mrc");
  let headerFtp = clamp(fallbackFtpWatts, 50, 600);
  let description = "";
  const points: Array<[number, number]> = [];
  for (const rawLine of text.split(/\r?\n/u)) {
    const line = rawLine.trim();
    if (!line) continue;
    const upper = line.toUpperCase();
    if (upper === "[COURSE HEADER]") {
      inHeader = true;
      inData = false;
      continue;
    }
    if (upper === "[END COURSE HEADER]") {
      inHeader = false;
      continue;
    }
    if (upper === "[COURSE DATA]") {
      inData = true;
      inHeader = false;
      continue;
    }
    if (upper === "[END COURSE DATA]") {
      inData = false;
      continue;
    }
    if (inHeader) {
      if (/^FTP\s*=/iu.test(line)) {
        const value = Number.parseFloat(line.split("=", 2)[1]?.trim() ?? "");
        if (Number.isFinite(value)) headerFtp = clamp(value, 50, 600);
      } else if (/^DESCRIPTION\s*=/iu.test(line)) {
        description = line.split("=", 2)[1]?.trim() ?? "";
      } else if (!line.includes("=") && upper.includes("MINUTES") && upper.includes("PERCENT")) {
        isPercent = true;
      } else if (!line.includes("=") && upper.includes("MINUTES") && upper.includes("WATTS")) {
        isPercent = false;
      }
    } else if (inData) {
      const parts = line.split(/\s+/u);
      const minute = parts[0] ? Number.parseFloat(parts[0]) : Number.NaN;
      const value = parts[1] ? Number.parseFloat(parts[1]) : Number.NaN;
      if (Number.isFinite(minute) && Number.isFinite(value) && minute >= 0 && value >= 0) {
        points.push([minute, value]);
      }
    }
  }
  if (points.length < 2) throw new Error("workouts.import_errors.no_course_data");
  const steps: CyclingWorkoutStep[] = [];
  for (let index = 1; index < points.length; index += 1) {
    const start = points[index - 1];
    const end = points[index];
    if (!start || !end) continue;
    const duration = Math.round((end[0] - start[0]) * 60);
    if (duration < 5) continue;
    const startFtp = isPercent
      ? clamp(start[1] / 100, 0.05, 5)
      : clamp(start[1] / headerFtp, 0.05, 5);
    const endFtp = isPercent
      ? clamp(end[1] / 100, 0.05, 5)
      : clamp(end[1] / headerFtp, 0.05, 5);
    if (Math.abs(startFtp - endFtp) < 0.005) {
      const previous = steps[steps.length - 1];
      if (
        previous?.type === "steady" &&
        previous.target_ftp !== null &&
        previous.target_ftp !== undefined &&
        Math.abs(previous.target_ftp - startFtp) < 0.005 &&
        previous.duration_s + duration <= 14400
      ) {
        previous.duration_s += duration;
      } else {
        steps.push({
          type: "steady",
          duration_s: clamp(duration, 5, 14400),
          target_ftp: startFtp,
          target_watts: null,
          label: null,
          cadence_rpm: null,
          text_cue: null,
        });
      }
    } else {
      steps.push({
        type: "ramp",
        duration_s: clamp(duration, 10, 7200),
        start_ftp: startFtp,
        end_ftp: endFtp,
        start_watts: null,
        end_watts: null,
        label: null,
        cadence_rpm: null,
        text_cue: null,
      });
    }
  }
  if (steps.length === 0) throw new Error("workouts.import_errors.no_steps");
  if (steps.length > 100) throw new Error("workouts.validation.step_limit");
  const name = stripExtension(filename) || description || "Imported Workout";
  return {
    schema_version: 1,
    sport: "cycling",
    name: name.slice(0, 120),
    description: description.slice(0, 1000),
    category: inferCategory(steps),
    steps,
  };
}

export function parseWorkoutImport(
  filename: string,
  text: string,
  fallbackFtpWatts = 250,
  language?: AppLanguage,
): CyclingWorkoutSpec {
  const lower = filename.toLowerCase();
  if (lower.endsWith(".zwo") || text.trimStart().startsWith("<")) {
    return parseZwoXml(text, filename, language);
  }
  if (lower.endsWith(".erg") || lower.endsWith(".mrc")) {
    return parseErgOrMrcText(text, filename, fallbackFtpWatts);
  }
  throw new Error("workouts.import_errors.unsupported_format");
}
