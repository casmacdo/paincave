import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";

import { listRoutes, type RouteRecord } from "../routes/routesApi";
import { listWorkouts, type WorkoutRecord } from "../workouts/workoutApi";
import { formatClock } from "./powerZones";

export interface WorkoutInlinePickerProps {
  open: boolean;
  loading?: boolean;
  onSelect: (workout: WorkoutRecord) => void;
  onClose: () => void;
}

export function WorkoutInlinePicker({
  open,
  loading = false,
  onSelect,
  onClose,
}: WorkoutInlinePickerProps) {
  const { t } = useTranslation();
  const [search, setSearch] = useState("");
  const [category, setCategory] = useState("all");

  const workoutsQuery = useQuery({
    queryKey: ["workouts", "picker"],
    queryFn: () => listWorkouts(),
    enabled: open,
    staleTime: 30_000,
  });

  const filtered = useMemo(() => {
    const all = (workoutsQuery.data ?? []).filter(
      (item) => !item.archived && item.sport === "cycling",
    );
    const term = search.trim().toLowerCase();
    return all.filter((item) => {
      if (category !== "all" && item.category !== category) return false;
      if (term && !item.name.toLowerCase().includes(term)) return false;
      return true;
    });
  }, [workoutsQuery.data, search, category]);

  if (!open) return null;

  return (
    <section
      className="pc-card grid gap-3"
      data-testid="workout-inline-picker"
      aria-label={t("ride.workout_picker")}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="pc-h2 m-0">{t("ride.workout_picker")}</h2>
        <button type="button" className="pc-btn pc-btn-sm" onClick={onClose}>
          {t("common.cancel")}
        </button>
      </div>

      <div className="flex flex-wrap items-center gap-2">
        <input
          type="search"
          value={search}
          placeholder={t("workouts.search_placeholder")}
          onChange={(event) => setSearch(event.currentTarget.value)}
          className="min-w-[200px] flex-1 rounded-lg border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 py-1.5 text-sm"
        />
        <select
          value={category}
          aria-label={t("workouts.filter.category")}
          onChange={(event) => setCategory(event.currentTarget.value)}
          className="rounded-lg border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 py-1.5 text-sm"
        >
          <option value="all">{t("workouts.filter.all_categories")}</option>
          {(["recovery", "endurance", "tempo", "sweet_spot", "threshold", "vo2max", "anaerobic", "sprint", "test", "custom"] as const).map(
            (cat) => (
              <option key={cat} value={cat}>
                {t(`workouts.categories.${cat}`)}
              </option>
            ),
          )}
        </select>
      </div>

      {workoutsQuery.isPending ? (
        <p className="text-sm text-[var(--pc-text-muted)]">{t("common.loading")}</p>
      ) : filtered.length === 0 ? (
        <p className="text-sm text-[var(--pc-text-muted)]">{t("ride.no_workouts")}</p>
      ) : (
        <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
          {filtered.map((workout) => (
            <button
              key={workout.id}
              type="button"
              disabled={loading}
              className="pc-inset flex flex-col gap-1 text-left transition-colors hover:bg-[var(--pc-hover)]"
              onClick={() => onSelect(workout)}
            >
              <strong className="truncate text-sm text-[var(--pc-text)]">
                {workout.name}
              </strong>
              <span className="text-xs text-[var(--pc-text-muted)] tabular-nums">
                {formatClock(workout.duration_s)}
                {workout.predicted_tss ? ` · ${Math.round(workout.predicted_tss)} TSS` : ""}
              </span>
            </button>
          ))}
        </div>
      )}
    </section>
  );
}

export interface RouteInlinePickerProps {
  open: boolean;
  loading?: boolean;
  onSelect: (route: RouteRecord) => void;
  onClose: () => void;
}

export function RouteInlinePicker({
  open,
  loading = false,
  onSelect,
  onClose,
}: RouteInlinePickerProps) {
  const { t } = useTranslation();
  const routesQuery = useQuery({
    queryKey: ["routes", "picker"],
    queryFn: () => listRoutes(),
    enabled: open,
    staleTime: 30_000,
  });

  if (!open) return null;

  const routes = routesQuery.data ?? [];

  return (
    <section
      className="pc-card grid gap-3"
      data-testid="route-inline-picker"
      aria-label={t("ride.route_picker")}
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 className="pc-h2 m-0">{t("ride.route_picker")}</h2>
        <button type="button" className="pc-btn pc-btn-sm" onClick={onClose}>
          {t("common.cancel")}
        </button>
      </div>

      {routesQuery.isPending ? (
        <p className="text-sm text-[var(--pc-text-muted)]">{t("common.loading")}</p>
      ) : routes.length === 0 ? (
        <p className="text-sm text-[var(--pc-text-muted)]">{t("ride.no_routes")}</p>
      ) : (
        <div className="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
          {routes.map((item) => (
            <button
              key={item.id}
              type="button"
              disabled={loading}
              className="pc-inset flex flex-col gap-1 text-left transition-colors hover:bg-[var(--pc-hover)]"
              onClick={() => onSelect(item)}
            >
              <div className="flex items-center justify-between gap-2">
                <strong className="truncate text-sm text-[var(--pc-text)]">
                  {item.name}
                </strong>
                {item.is_default ? (
                  <span className="pc-pill pc-pill-green text-[11px]">
                    {t("routes.default_badge")}
                  </span>
                ) : null}
              </div>
              <span className="text-xs text-[var(--pc-text-muted)] tabular-nums">
                {(item.distance_m / 1000).toFixed(1)} km · +{Math.round(item.total_ascent_m ?? 0)} m
              </span>
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
