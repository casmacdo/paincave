import { useTranslation } from "react-i18next";

import i18next from "../../lib/i18n";
import type { CalendarWeekRange } from "./calendarGrid";

export interface CalendarToolbarProps {
  range: CalendarWeekRange;
  weeksCount?: 1 | 4;
  onWeeksCountChange?: (count: 1 | 4) => void;
  onPrevious: () => void;
  onToday: () => void;
  onNext: () => void;
}

export function CalendarToolbar({
  range,
  weeksCount = 4,
  onWeeksCountChange,
  onPrevious,
  onToday,
  onNext,
}: CalendarToolbarProps) {
  const { t } = useTranslation();
  const language = i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA";

  return (
    <section className="mb-4 flex flex-wrap items-center justify-between gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          className="btn-secondary min-h-9 px-3 text-sm"
          onClick={onPrevious}
        >
          ← {t("calendar.navigation.previous")}
        </button>
        <button
          type="button"
          className="btn-secondary min-h-9 px-3 text-sm"
          onClick={onToday}
        >
          {t("calendar.navigation.today")}
        </button>
        <button
          type="button"
          className="btn-secondary min-h-9 px-3 text-sm"
          onClick={onNext}
        >
          {t("calendar.navigation.next")} →
        </button>
      </div>

      <div className="flex flex-wrap items-center gap-3">
        <p className="text-sm font-medium text-[var(--pc-muted)]">
          {t("calendar.navigation.range", {
            start: range.start,
            end: range.end,
            lng: language,
          })}
        </p>
        {onWeeksCountChange ? (
          <div className="pc-segmented" role="group" aria-label={t("calendar.navigation.view_mode")}>
            <button
              type="button"
              className={weeksCount === 1 ? "active" : ""}
              onClick={() => onWeeksCountChange(1)}
            >
              {t("calendar.navigation.one_week")}
            </button>
            <button
              type="button"
              className={weeksCount === 4 ? "active" : ""}
              onClick={() => onWeeksCountChange(4)}
            >
              {t("calendar.navigation.four_weeks")}
            </button>
          </div>
        ) : null}
      </div>
    </section>
  );
}
