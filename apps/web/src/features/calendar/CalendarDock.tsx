import { useState } from "react";
import { useTranslation } from "react-i18next";

import { useAthlete } from "../../context/AthleteContext";
import { LiveWorkoutChart } from "../ride/LiveWorkoutChart";
import { flattenCyclingSpec } from "../workouts/flattenWorkoutSpec";
import { QuickWorkoutBuilder } from "../workouts/QuickWorkoutBuilder";
import type { QuickWorkoutSpec } from "../workouts/quickTemplates";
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
  onCreateTemplate?: (spec: QuickWorkoutSpec) => Promise<void>;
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
  onCreateTemplate,
}: CalendarDockProps) {
  const { t } = useTranslation();
  const athlete = useAthlete();
  const [collapsed, setCollapsed] = useState(false);
  const [activeTab, setActiveTab] = useState<"library" | "templates">("library");
  const [search, setSearch] = useState("");
  const [sportFilter, setSportFilter] = useState("all");

  // Fix 1-workout bug: always render the full workouts list when provided.
  const listProvided = workouts ?? initialWorkouts;
  const resolvedWorkouts =
    listProvided !== undefined
      ? listProvided
      : workout
        ? [workout]
        : selectedWorkout
          ? [selectedWorkout]
          : session
            ? [workoutFromSession(session)]
            : [];

  const filtered = resolvedWorkouts.filter((item) => {
    if (sportFilter !== "all" && item.sport !== sportFilter) return false;
    const needle = search.trim().toLowerCase();
    if (!needle) return true;
    return (
      item.name.toLowerCase().includes(needle) ||
      (item.category ?? "").toLowerCase().includes(needle)
    );
  });

  if (resolvedWorkouts.length === 0 && !onCreateTemplate) {
    return (
      <aside className="pc-card" data-testid="calendar-dock">
        <p className="text-sm text-[var(--pc-muted)]">
          {t("calendar.dock.no_workouts")}
        </p>
      </aside>
    );
  }

  return (
    <aside
      className="pc-card"
      data-testid="calendar-dock"
      aria-label={t("calendar.dock.title")}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <h2 className="text-sm font-semibold text-[var(--pc-text)]">
            {t("calendar.dock.title")}
          </h2>
          <span className="pc-pill">{resolvedWorkouts.length}</span>
        </div>

        <div className="flex items-center gap-2">
          {onCreateTemplate ? (
            <div className="pc-segmented" role="tablist">
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "library"}
                className={activeTab === "library" ? "active" : ""}
                onClick={() => {
                  setActiveTab("library");
                  setCollapsed(false);
                }}
              >
                {t("calendar.dock.tab_library")}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === "templates"}
                className={activeTab === "templates" ? "active" : ""}
                onClick={() => {
                  setActiveTab("templates");
                  setCollapsed(false);
                }}
              >
                {t("workouts.actions.quick_templates")}
              </button>
            </div>
          ) : null}

          <button
            type="button"
            onClick={() => setCollapsed((c) => !c)}
            className="btn-secondary px-2.5 py-1 text-xs"
            aria-expanded={!collapsed}
            data-testid="calendar-dock-toggle"
          >
            {collapsed ? t("calendar.dock.expand") : t("calendar.dock.collapse")}
          </button>
        </div>
      </div>

      {!collapsed ? (
        activeTab === "templates" && onCreateTemplate ? (
          <div className="mt-3">
            <QuickWorkoutBuilder
              onCreate={onCreateTemplate}
              ftpWatts={athlete.ftpWatts}
            />
          </div>
        ) : (
          <>
            <div className="mt-3 flex flex-wrap items-center gap-2">
              <input
                type="search"
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                placeholder={t("workouts.search_placeholder")}
                className="min-h-9 flex-1 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
              />
              <select
                value={sportFilter}
                onChange={(event) => setSportFilter(event.target.value)}
                className="min-h-9 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
                aria-label={t("workouts.filter.sport")}
              >
                <option value="all">{t("workouts.filter.all_sports")}</option>
                <option value="cycling">{t("workouts.sports.cycling")}</option>
                <option value="running">{t("workouts.sports.running")}</option>
                <option value="strength">{t("workouts.sports.strength")}</option>
              </select>
            </div>

            {filtered.length === 0 ? (
              <p className="mt-3 text-sm text-[var(--pc-muted)]">
                {t("calendar.dock.no_workouts")}
              </p>
            ) : (
              <div className="mt-3 grid gap-2.5 md:grid-cols-2 lg:grid-cols-3">
                {filtered.map((item) => {
                  const active =
                    selectedWorkoutId !== undefined
                      ? item.id === selectedWorkoutId
                      : selectedWorkout?.id === item.id;
                  const steps = flattenCyclingSpec(item.spec, athlete.ftpWatts);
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
                      className={`cursor-grab rounded-xl border p-3 transition ${
                        active
                          ? "border-[var(--pc-accent)] bg-[var(--pc-inset)]"
                          : "border-[var(--pc-border)] bg-[var(--pc-card)] hover:border-[var(--pc-border-strong)]"
                      }`}
                      data-testid={`calendar-dock-workout-${item.id}`}
                      onClick={() => onSelectWorkout?.(item)}
                    >
                      <div className="flex items-start justify-between gap-2">
                        <div className="min-w-0">
                          <p className="truncate text-sm font-medium text-[var(--pc-text)]">
                            {item.name}
                          </p>
                          <p className="mt-0.5 text-xs text-[var(--pc-muted)]">
                            {[
                              item.category
                                ? t(`workouts.categories.${item.category}`, {
                                    defaultValue: t("workouts.categories.custom"),
                                  })
                                : "",
                              item.duration_s
                                ? `${Math.max(1, Math.round(item.duration_s / 60))} min`
                                : "",
                            ]
                              .filter(Boolean)
                              .join(" · ")}
                          </p>
                        </div>
                        {item.sport === "cycling" ? (
                          <button
                            type="button"
                            className="btn-primary shrink-0 px-2.5 py-1.5 text-xs"
                            data-testid={`load-trainer-${item.id}`}
                            onClick={(event) => {
                              event.stopPropagation();
                              (onLoadTrainer ?? onLoadOnTrainer)?.(item);
                            }}
                          >
                            {t("calendar.dock.load_trainer")}
                          </button>
                        ) : null}
                      </div>

                      {steps.length > 0 ? (
                        <div className="mt-2">
                          <LiveWorkoutChart
                            steps={steps}
                            ftpWatts={athlete.ftpWatts}
                            compact={true}
                          />
                        </div>
                      ) : null}
                    </article>
                  );
                })}
              </div>
            )}
          </>
        )
      ) : null}
    </aside>
  );
}
