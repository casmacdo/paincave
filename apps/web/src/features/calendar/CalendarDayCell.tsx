import { useState, type DragEvent } from "react";
import { useTranslation } from "react-i18next";

import { localTodayIso } from "../../lib/dates";
import i18next from "../../lib/i18n";
import type { CalendarCompletedRide, CalendarSession } from "./calendarApi";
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
  completedRides?: readonly CalendarCompletedRide[];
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
  onSelectRide?: (rideUuid: string) => void;
  onDeleteSession?: (session: CalendarSession) => void;
}

function readDragSessionId(event: DragEvent<HTMLElement>): string | null {
  const custom = event.dataTransfer.getData("application/x-paincave-session");
  if (custom) return custom;
  const plain = event.dataTransfer.getData("text/plain");
  return plain || null;
}

function formatDurationMinutes(seconds: number | null | undefined): string {
  if (!seconds || !Number.isFinite(seconds)) return "";
  const mins = Math.max(1, Math.round(seconds / 60));
  if (mins >= 60) {
    const h = Math.floor(mins / 60);
    const m = mins % 60;
    return `${h}h${String(m).padStart(2, "0")}`;
  }
  return `${mins}m`;
}

export function CalendarDayCell({
  date,
  iso,
  day,
  sessions,
  items,
  plannedSessions,
  completedRides = [],
  isToday,
  onSessionDrop,
  onDropSession,
  onWorkoutDrop,
  onDropWorkout,
  onSelectSession,
  onSelectRide,
  onDeleteSession,
}: CalendarDayCellProps) {
  const { t } = useTranslation();
  const [isDragOver, setIsDragOver] = useState(false);
  const resolvedDate = date ?? iso ?? day ?? localTodayIso();
  const resolvedSessions = sessions ?? items ?? plannedSessions ?? [];
  const today = isToday ?? isLocalToday(resolvedDate);
  const language = i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA";

  const borderClasses = isDragOver
    ? "border-2 border-dashed border-[var(--pc-accent)] bg-[var(--pc-accent-soft)]"
    : today
      ? "border-2 border-[var(--pc-accent)] bg-[var(--pc-card)]"
      : "border border-[var(--pc-border)] bg-[var(--pc-card)]";

  return (
    <section
      className={`min-h-[132px] rounded-2xl p-2.5 transition-colors ${borderClasses}`}
      data-testid={`calendar-day-${resolvedDate}`}
      data-today={today ? "true" : "false"}
      onDragOver={(event) => {
        event.preventDefault();
        if (!isDragOver) setIsDragOver(true);
        event.dataTransfer.dropEffect =
          event.altKey || event.ctrlKey || event.metaKey ? "copy" : "move";
      }}
      onDragLeave={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
          setIsDragOver(false);
        }
      }}
      onDrop={(event) => {
        event.preventDefault();
        setIsDragOver(false);
        const copy = event.altKey || event.ctrlKey || event.metaKey;
        const workoutId = event.dataTransfer.getData(
          "application/x-paincave-workout",
        );
        if (workoutId) {
          (onWorkoutDrop ?? onDropWorkout)?.(workoutId, resolvedDate);
          return;
        }
        const sessionId = readDragSessionId(event);
        if (sessionId) {
          (onSessionDrop ?? onDropSession)?.(sessionId, resolvedDate, copy);
        }
      }}
    >
      <header className="flex items-center justify-between gap-1">
        <span className="text-[11px] font-semibold uppercase text-[var(--pc-muted)]">
          {formatLocalWeekday(resolvedDate, language)}
        </span>
        <span
          className={
            today
              ? "grid h-6 w-6 place-items-center rounded-full bg-[var(--pc-accent)] text-xs font-semibold text-white"
              : "text-xs font-semibold tabular-nums text-[var(--pc-text)]"
          }
        >
          {formatLocalDayNumber(resolvedDate)}
        </span>
      </header>

      <div className="mt-2 grid gap-1.5">
        {completedRides.map((ride) => (
          <button
            key={ride.ride_uuid}
            type="button"
            onClick={() => onSelectRide?.(ride.ride_uuid)}
            className="w-full rounded-xl border border-[var(--pc-accent)]/35 bg-[var(--pc-accent-soft)] px-2 py-1.5 text-left transition hover:border-[var(--pc-accent)]"
            data-testid={`calendar-ride-${ride.ride_uuid}`}
          >
            <p className="truncate text-xs font-semibold text-[var(--pc-accent)]">
              {ride.name?.trim() || t("overview.recent.activity")}
            </p>
            <p className="mt-0.5 text-[10px] tabular-nums text-[var(--pc-text-secondary)]">
              {[
                formatDurationMinutes(ride.duration_s),
                ride.tss ? `${Math.round(ride.tss)} TSS` : "",
              ]
                .filter(Boolean)
                .join(" · ")}
            </p>
          </button>
        ))}

        {resolvedSessions.map((session) => {
          const name = session.workout_name ?? t("calendar.day.session");
          const category = session.workout_category;
          const skipped = session.status === "skipped";
          const completed = session.status === "completed";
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
              className={`cursor-grab rounded-xl border p-2 transition hover:border-[var(--pc-accent)] ${
                skipped
                  ? "border-[var(--pc-border)] bg-[var(--pc-inset)]/60 opacity-65"
                  : completed
                    ? "border-[var(--pc-accent)]/40 bg-[var(--pc-inset)]"
                    : "border-[var(--pc-border)] bg-[var(--pc-inset)]"
              }`}
              data-testid={`calendar-session-${session.id}`}
            >
              <p
                className={`truncate text-xs font-medium text-[var(--pc-text)] ${
                  skipped ? "line-through" : ""
                }`}
              >
                {name}
              </p>
              <p className="mt-0.5 truncate text-[10px] text-[var(--pc-muted)]">
                {[
                  category
                    ? t(`workouts.categories.${category}`, {
                        defaultValue: t("workouts.categories.custom"),
                      })
                    : "",
                  formatDurationMinutes(session.workout_duration_s),
                  session.workout_predicted_tss
                    ? `${Math.round(session.workout_predicted_tss)} TSS`
                    : "",
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </p>
              {onDeleteSession ? (
                <button
                  type="button"
                  className="mt-1.5 min-h-7 rounded-lg border border-[var(--pc-rust)] px-2 text-[11px] text-[var(--pc-rust)]"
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
        })}

        {resolvedSessions.length === 0 && completedRides.length === 0 ? (
          <p className="py-2 text-[11px] text-[var(--pc-muted)]">
            {t("calendar.day.empty")}
          </p>
        ) : null}
      </div>
    </section>
  );
}
