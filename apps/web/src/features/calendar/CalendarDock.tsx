import { useTranslation } from "react-i18next";

import type { CalendarSession, CalendarWorkout } from "./calendarApi";

export interface CalendarDockProps {
  workouts?: readonly CalendarWorkout[];
  initialWorkouts?: readonly CalendarWorkout[];
  workout?: CalendarWorkout;
  selectedWorkout?: CalendarWorkout;
  selectedWorkoutId?: string;
  session?: CalendarSession;
  onSelectWorkout?: (workout: CalendarWorkout) => void;
  onLoadTrainer?: (workout: CalendarWorkout) => void;
  onLoadOnTrainer?: (workout: CalendarWorkout) => void;
}

function workoutFromSession(session: CalendarSession): CalendarWorkout {
  return {
    id: session.workout_id,
    name: session.workout_name ?? session.workout_id,
    sport: session.workout_sport ?? "",
    category: session.workout_category,
    duration_s: session.workout_duration_s,
  };
}

export function CalendarDock({
  workouts,
  initialWorkouts,
  workout,
  selectedWorkout,
  selectedWorkoutId,
  session,
  onSelectWorkout,
  onLoadTrainer,
  onLoadOnTrainer,
}: CalendarDockProps) {
  const { t } = useTranslation();
  const resolvedWorkouts =
    workout
      ? [workout]
      : selectedWorkout
        ? [selectedWorkout]
        : session
          ? [workoutFromSession(session)]
          : (workouts ?? initialWorkouts ?? []);

  if (resolvedWorkouts.length === 0) {
    return (
      <aside
        className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
        data-testid="calendar-dock"
      >
        <p className="text-sm text-[var(--pc-muted)]">
          {t("calendar.dock.no_workouts")}
        </p>
      </aside>
    );
  }

  return (
    <aside
      className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
      data-testid="calendar-dock"
      aria-label={t("calendar.dock.title")}
    >
      <h2 className="text-sm font-semibold">{t("calendar.dock.title")}</h2>
      <div className="mt-3 grid gap-2 md:grid-cols-2">
        {resolvedWorkouts.map((item) => {
          const active =
            selectedWorkoutId !== undefined
              ? item.id === selectedWorkoutId
              : selectedWorkout?.id === item.id;
          return (
            <article
              key={item.id}
              draggable
              onDragStart={(event) => {
                event.dataTransfer.effectAllowed = "copyMove";
                event.dataTransfer.setData(
                  "application/x-paincave-workout",
                  item.id,
                );
                event.dataTransfer.setData("text/plain", item.id);
              }}
              className={
                active
                  ? "rounded-xl border border-[var(--pc-green)] bg-[var(--pc-inset)] p-3"
                  : "rounded-xl border border-[var(--pc-border)] p-3"
              }
              data-testid={`calendar-dock-workout-${item.id}`}
              onClick={() => onSelectWorkout?.(item)}
            >
              <div className="flex items-start justify-between gap-2">
                <div>
                  <p className="font-medium">{item.name}</p>
                  {item.category ? (
                    <p className="mt-1 text-xs text-[var(--pc-muted)]">
                      {t(`workouts.categories.${item.category}`, {
                        defaultValue: t("workouts.categories.custom"),
                      })}
                    </p>
                  ) : null}
                </div>
              </div>
              {item.sport === "cycling" ? (
                <button
                  type="button"
                  className="mt-3 min-h-10 rounded-xl bg-[var(--pc-green)] px-3 text-sm text-white"
                  data-testid={`load-trainer-${item.id}`}
                  onClick={(event) => {
                    event.stopPropagation();
                    (onLoadTrainer ?? onLoadOnTrainer)?.(item);
                  }}
                >
                  {t("calendar.dock.load_trainer")}
                </button>
              ) : null}
            </article>
          );
        })}
      </div>
    </aside>
  );
}

