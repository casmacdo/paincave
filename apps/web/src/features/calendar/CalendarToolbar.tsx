import { useTranslation } from "react-i18next";

import i18next from "../../lib/i18n";
import type { CalendarWeekRange } from "./calendarGrid";

export interface CalendarToolbarProps {
  range: CalendarWeekRange;
  onPrevious: () => void;
  onToday: () => void;
  onNext: () => void;
}

export function CalendarToolbar({
  range,
  onPrevious,
  onToday,
  onNext,
}: CalendarToolbarProps) {
  const { t } = useTranslation();
  const language =
    i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA";

  return (
    <section className="mb-4 flex flex-wrap items-center justify-between gap-3">
      <div className="flex gap-2">
        <button
          type="button"
          className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          onClick={onPrevious}
        >
          {t("calendar.navigation.previous")}
        </button>
        <button
          type="button"
          className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          onClick={onToday}
        >
          {t("calendar.navigation.today")}
        </button>
        <button
          type="button"
          className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          onClick={onNext}
        >
          {t("calendar.navigation.next")}
        </button>
      </div>
      <p className="text-sm text-[var(--pc-muted)]">
        {t("calendar.navigation.range", {
          start: range.start,
          end: range.end,
          lng: language,
        })}
      </p>
    </section>
  );
}
