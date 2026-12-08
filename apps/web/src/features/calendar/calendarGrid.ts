import { localTodayIso } from "../../lib/dates";
import i18next from "../../lib/i18n";

export interface CalendarWeekRange {
  start: string;
  end: string;
}

export function parseLocalIso(iso: string): Date | null {
  const match =
    /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso.trim());
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  if (
    !Number.isInteger(year) ||
    !Number.isInteger(month) ||
    !Number.isInteger(day)
  ) {
    return null;
  }
  const date = new Date(year, month - 1, day, 12, 0, 0, 0);
  if (
    date.getFullYear() !== year ||
    date.getMonth() !== month - 1 ||
    date.getDate() !== day
  ) {
    return null;
  }
  return date;
}

export function toLocalIso(date: Date): string {
  const year = date.getFullYear();
  const month = String(date.getMonth() + 1).padStart(2, "0");
  const day = String(date.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

export function addLocalDays(date: Date, count: number): Date {
  const next = new Date(date);
  next.setHours(12, 0, 0, 0);
  next.setDate(next.getDate() + count);
  return next;
}

export function startOfLocalWeek(
  anchor: Date | string = new Date(),
): Date {
  const date =
    typeof anchor === "string"
      ? (parseLocalIso(anchor) ?? new Date())
      : new Date(anchor);
  date.setHours(12, 0, 0, 0);
  const day = date.getDay();
  const mondayOffset = day === 0 ? -6 : 1 - day;
  return addLocalDays(date, mondayOffset);
}

export function getWeekDates(anchor: Date | string = new Date()): string[] {
  const start = startOfLocalWeek(anchor);
  return Array.from({ length: 7 }, (_, index) =>
    toLocalIso(addLocalDays(start, index)),
  );
}

export function getCalendarWeekRange(
  anchor: Date | string = new Date(),
): CalendarWeekRange {
  const dates = getWeekDates(anchor);
  return {
    start: dates[0] ?? toLocalIso(new Date()),
    end: dates[6] ?? toLocalIso(new Date()),
  };
}

export function getMultiWeekDates(
  anchor: Date | string = new Date(),
  weekCount = 4,
): string[][] {
  const start = startOfLocalWeek(anchor);
  return Array.from({ length: weekCount }, (_, weekIdx) =>
    Array.from({ length: 7 }, (_, dayIdx) =>
      toLocalIso(addLocalDays(start, weekIdx * 7 + dayIdx)),
    ),
  );
}

export function getCalendarMultiWeekRange(
  anchor: Date | string = new Date(),
  weekCount = 4,
): CalendarWeekRange {
  const weeks = getMultiWeekDates(anchor, weekCount);
  const firstWeek = weeks[0];
  const lastWeek = weeks[weeks.length - 1];
  return {
    start: firstWeek?.[0] ?? toLocalIso(new Date()),
    end: lastWeek?.[6] ?? toLocalIso(new Date()),
  };
}

export function addIsoDays(iso: string, count: number): string {
  const date = parseLocalIso(iso);
  if (!date) return iso;
  return toLocalIso(addLocalDays(date, count));
}

export function shiftWeek(iso: string, weekCount: number): string {
  return addIsoDays(iso, weekCount * 7);
}

export function isLocalToday(iso: string, now: Date = new Date()): boolean {
  return iso === localTodayIso(now);
}

export function formatLocalWeekday(
  iso: string,
  locale: "fr-CA" | "en" = "fr-CA",
): string {
  const date = parseLocalIso(iso);
  if (!date) return iso;
  return new Intl.DateTimeFormat(locale, { weekday: "short" }).format(date);
}

export function formatLocalDayNumber(iso: string): string {
  const date = parseLocalIso(iso);
  return date ? String(date.getDate()) : iso;
}

export function localizedCategoryName(
  category: string | null | undefined,
  locale: "fr-CA" | "en" =
    i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA",
): string {
  if (!category) return i18next.t("workouts.categories.custom", { lng: locale });
  return i18next.t(`workouts.categories.${category}`, {
    lng: locale,
    defaultValue: i18next.t("workouts.categories.custom", { lng: locale }),
  });
}

export const weekGrid = getWeekDates;
export const calendarWeekRange = getCalendarWeekRange;
export const getWeekStart = startOfLocalWeek;
export const getWeekStartIso = startOfLocalWeek;
export const buildWeekGrid = getWeekDates;

