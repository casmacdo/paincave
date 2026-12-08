import i18next, { type AppLanguage } from "../../lib/i18n";

export type QuickTemplateSport = "cycling" | "running" | "strength";

export interface QuickTemplate {
  id: string;
  sport: QuickTemplateSport;
  category: string;
  nameKey: string;
  descriptionKey: string;
  defaultNameKey: string;
  defaultMinutes: number;
  defaultTargetPct: number;
  defaultIntervals: number;
}

export const QUICK_TEMPLATES: readonly QuickTemplate[] = [
  {
    id: "sweet_spot",
    sport: "cycling",
    category: "sweet_spot",
    nameKey: "workouts.templates.sweet_spot.name",
    descriptionKey: "workouts.templates.sweet_spot.description",
    defaultNameKey: "workouts.templates.sweet_spot.default_name",
    defaultMinutes: 60,
    defaultTargetPct: 88,
    defaultIntervals: 3,
  },
  {
    id: "vo2max",
    sport: "cycling",
    category: "vo2max",
    nameKey: "workouts.templates.vo2max.name",
    descriptionKey: "workouts.templates.vo2max.description",
    defaultNameKey: "workouts.templates.vo2max.default_name",
    defaultMinutes: 60,
    defaultTargetPct: 112,
    defaultIntervals: 5,
  },
  {
    id: "endurance",
    sport: "cycling",
    category: "endurance",
    nameKey: "workouts.templates.endurance.name",
    descriptionKey: "workouts.templates.endurance.description",
    defaultNameKey: "workouts.templates.endurance.default_name",
    defaultMinutes: 90,
    defaultTargetPct: 65,
    defaultIntervals: 1,
  },
  {
    id: "easy_run",
    sport: "running",
    category: "easy",
    nameKey: "workouts.templates.easy_run.name",
    descriptionKey: "workouts.templates.easy_run.description",
    defaultNameKey: "workouts.templates.easy_run.default_name",
    defaultMinutes: 45,
    defaultTargetPct: 75,
    defaultIntervals: 1,
  },
  {
    id: "running_intervals",
    sport: "running",
    category: "intervals",
    nameKey: "workouts.templates.running_intervals.name",
    descriptionKey: "workouts.templates.running_intervals.description",
    defaultNameKey: "workouts.templates.running_intervals.default_name",
    defaultMinutes: 50,
    defaultTargetPct: 95,
    defaultIntervals: 5,
  },
  {
    id: "full_body",
    sport: "strength",
    category: "full_body",
    nameKey: "workouts.templates.full_body.name",
    descriptionKey: "workouts.templates.full_body.description",
    defaultNameKey: "workouts.templates.full_body.default_name",
    defaultMinutes: 45,
    defaultTargetPct: 75,
    defaultIntervals: 1,
  },
] as const;

export const quickTemplates = QUICK_TEMPLATES;

export function translateTemplateText(
  key: string,
  language?: AppLanguage,
): string {
  const translated = language
    ? i18next.t(key, { lng: language })
    : i18next.t(key);
  return typeof translated === "string" ? translated : key;
}

export function getQuickTemplate(id: string): QuickTemplate | undefined {
  return QUICK_TEMPLATES.find((template) => template.id === id);
}

export function getLocalizedTemplateName(
  template: QuickTemplate,
  language?: AppLanguage,
): string {
  return translateTemplateText(template.nameKey, language);
}

export function getLocalizedTemplateDescription(
  template: QuickTemplate,
  language?: AppLanguage,
): string {
  return translateTemplateText(template.descriptionKey, language);
}
