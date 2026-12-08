import type { DragEvent } from "react";
import { useTranslation } from "react-i18next";

import i18next from "../../lib/i18n";
import { localTodayIso } from "../../lib/dates";
import type { CalendarSession } from "./calendarApi";
import {
  formatLocalDayNumber,
  formatLocalWeekday,
  isLocalToday,
} from "./calendarGrid";

export interface CalendarDayCellProps {
  date?: string;
  iso?: string;
  day?: string;
  sessions?: readonly CalendarSession[];
  items?: readonly CalendarSession[];
  plannedSessions?: readonly CalendarSession[];
  isToday?: boolean;
  onSessionDrop?: (
    sessionId: string,
    targetDate: string,
    copy: boolean,
  ) => void;
  onDropSession?: (
    sessionId: string,
    targetDate: string,
    copy: boolean,
  ) => void;
  onWorkoutDrop?: (workoutId: string, targetDate: string) => void;
  onDropWorkout?: (workoutId: string, targetDate: string) => void;
  onSelectSession?: (session: CalendarSession) => void;
  onDeleteSession?: (session: CalendarSession) => void;
}

function readDragSessionId(event: DragEvent<HTMLElement>): string | null {
  const custom = event.dataTransfer.getData(
    "application/x-paincave-session",
  );
  if (custom) return custom;
  const plain = event.dataTransfer.getData("text/plain");
  return plain || null;
}

export function CalendarDayCell({
  date,
  iso,
  day,
  sessions,
  items,
  plannedSessions,
  isToday,
  onSessionDrop,
  onDropSession,
  onWorkoutDrop,
  onDropWorkout,
  onSelectSession,
  onDeleteSession,
}: CalendarDayCellProps) {
  const { t } = useTranslation();
  const resolvedDate = date ?? iso ?? day ?? localTodayIso();
  const resolvedSessions =
    sessions ?? items ?? plannedSessions ?? [];
  const today =
    isToday ?? isLocalToday(resolvedDate);
  const language =
    i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA";

  return (
    <section
      className={
        today
          ? "min-h-36 rounded-2xl border-2 border-[var(--pc-green)] bg-[var(--pc-card)] p-3"
          : "min-h-36 rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3"
      }
      data-testid={`calendar-day-${resolvedDate}`}
      data-today={today ? "true" : "false"}
      onDragOver={(event) => {
        event.preventDefault();
        event.dataTransfer.dropEffect =
          event.altKey || event.ctrlKey || event.metaKey
            ? "copy"
            : "move";
      }}
      onDrop={(event) => {
        event.preventDefault();
        const copy =
          event.altKey || event.ctrlKey || event.metaKey;
        const workoutId = event.dataTransfer.getData(
          "application/x-paincave-workout",
        );
        if (workoutId) {
          (onWorkoutDrop ?? onDropWorkout)?.(
            workoutId,
            resolvedDate,
          );
          return;
        }
        const sessionId = readDragSessionId(event);
        if (sessionId) {
          (onSessionDrop ?? onDropSession)?.(
            sessionId,
            resolvedDate,
            copy,
          );
        }
      }}
    >
      <header className="flex items-baseline justify-between">
        <span className="text-xs font-semibold uppercase text-[var(--pc-muted)]">
          {formatLocalWeekday(resolvedDate, language)}
        </span>
        <span
          className={
            today
              ? "grid h-7 w-7 place-items-center rounded-full bg-[var(--pc-green)] text-sm font-semibold text-white"
              : "text-sm font-semibold"
          }
        >
          {formatLocalDayNumber(resolvedDate)}
        </span>
      </header>
      <div className="mt-3 grid gap-2">
        {resolvedSessions.length === 0 ? (
          <p className="text-xs text-[var(--pc-muted)]">
            {t("calendar.day.empty")}
          </p>
        ) : (
          resolvedSessions.map((session) => {
            const name =
              session.workout_name ?? t("calendar.day.session");
            const category = session.workout_category;
            return (
              <article
                key={session.id}
                draggable
                onDragStart={(event) => {
                  event.dataTransfer.effectAllowed = "copyMove";
                  event.dataTransfer.setData(
                    "application/x-paincave-session",
                    session.id,
                  );
                  event.dataTransfer.setData("text/plain", session.id);
                }}
                onClick={() => onSelectSession?.(session)}
                className="cursor-grab rounded-xl border border-[var(--pc-border)] bg-[var(--pc-inset)] p-2"
                data-testid={`calendar-session-${session.id}`}
              >
                <p className="truncate text-sm font-medium">{name}</p>
                {category ? (
                  <p className="mt-1 text-[11px] text-[var(--pc-muted)]">
                    {t(`workouts.categories.${category}`, {
                      defaultValue: t("workouts.categories.custom"),
                    })}
                  </p>
                ) : null}
                {session.workout_sport ? (
                  <p className="mt-1 text-[11px] text-[var(--pc-muted)]">
                    {t(
                      `workouts.sports.${session.workout_sport}`,
                      {
                        defaultValue: t("common.not_available"),
                      },
                    )}
                  </p>
                ) : null}
                {onDeleteSession ? (
                  <button
                    type="button"
                    className="mt-2 min-h-8 rounded-lg border border-[var(--pc-rust)] px-2 text-xs text-[var(--pc-rust)]"
                    onClick={(event) => {
                      event.stopPropagation();
                      onDeleteSession(session);
                    }}
                    data-testid={`delete-calendar-session-${session.id}`}
                  >
                    {t("calendar.actions.delete")}
                  </button>
                ) : null}
              </article>
            );
          })
        )}
      </div>
    </section>
  );
}

