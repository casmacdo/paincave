import { useTranslation } from "react-i18next";

export type DurationFilter = "all" | "short" | "medium" | "long";
export type IntensityFilter = "all" | "easy" | "moderate" | "hard";

export interface WorkoutFilterBarProps {
  query?: string;
  searchQuery?: string;
  sport?: string;
  sportFilter?: string;
  category?: string;
  categoryFilter?: string;
  duration?: DurationFilter;
  intensity?: IntensityFilter;
  sort?: string;
  sortBy?: string;
  resultCount?: number;
  totalCount?: number;
  onQueryChange?: (query: string) => void;
  onSearchChange?: (query: string) => void;
  onSportChange?: (sport: string) => void;
  onCategoryChange?: (category: string) => void;
  onDurationChange?: (duration: DurationFilter) => void;
  onIntensityChange?: (intensity: IntensityFilter) => void;
  onSortChange?: (sort: string) => void;
  onReset?: () => void;
  onFiltersChange?: (filters: {
    query: string;
    sport: string;
    category: string;
    sort: string;
  }) => void;
}

export function WorkoutFilterBar({
  query,
  searchQuery,
  sport,
  sportFilter,
  category,
  categoryFilter,
  duration = "all",
  intensity = "all",
  sort,
  sortBy,
  resultCount,
  totalCount,
  onQueryChange,
  onSearchChange,
  onSportChange,
  onCategoryChange,
  onDurationChange,
  onIntensityChange,
  onSortChange,
  onReset,
  onFiltersChange,
}: WorkoutFilterBarProps) {
  const { t } = useTranslation();
  const searchValue = query ?? searchQuery ?? "";
  const sportValue = sport ?? sportFilter ?? "all";
  const categoryValue = category ?? categoryFilter ?? "all";
  const sortValue = sort ?? sortBy ?? "recent";

  const hasActiveFilters =
    searchValue.trim().length > 0 ||
    sportValue !== "all" ||
    categoryValue !== "all" ||
    duration !== "all" ||
    intensity !== "all";

  const emit = (
    nextQuery: string,
    nextSport: string,
    nextCategory: string,
    nextSort: string,
  ) => {
    onFiltersChange?.({
      query: nextQuery,
      sport: nextSport,
      category: nextCategory,
      sort: nextSort,
    });
  };

  return (
    <section
      className="pc-card mb-4 grid gap-3"
      aria-label={t("workouts.filter.category")}
    >
      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-6">
        <label className="grid gap-1 text-sm sm:col-span-2">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("workouts.filter.search")}
          </span>
          <input
            type="search"
            value={searchValue}
            onChange={(event) => {
              onQueryChange?.(event.target.value);
              onSearchChange?.(event.target.value);
              emit(event.target.value, sportValue, categoryValue, sortValue);
            }}
            placeholder={t("workouts.search_placeholder")}
            className="min-h-10 w-full min-w-0 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
          />
        </label>

        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("workouts.filter.sport")}
          </span>
          <select
            value={sportValue}
            onChange={(event) => {
              onSportChange?.(event.target.value);
              emit(searchValue, event.target.value, categoryValue, sortValue);
            }}
            className="min-h-10 w-full min-w-0 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
          >
            <option value="all">{t("workouts.filter.all_sports")}</option>
            <option value="cycling">{t("workouts.sports.cycling")}</option>
            <option value="running">{t("workouts.sports.running")}</option>
            <option value="strength">{t("workouts.sports.strength")}</option>
          </select>
        </label>

        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("workouts.filter.category")}
          </span>
          <select
            value={categoryValue}
            onChange={(event) => {
              onCategoryChange?.(event.target.value);
              emit(searchValue, sportValue, event.target.value, sortValue);
            }}
            className="min-h-10 w-full min-w-0 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
          >
            <option value="all">{t("workouts.filter.all_categories")}</option>
            <option value="recovery">{t("workouts.categories.recovery")}</option>
            <option value="endurance">{t("workouts.categories.endurance")}</option>
            <option value="tempo">{t("workouts.categories.tempo")}</option>
            <option value="sweet_spot">{t("workouts.categories.sweet_spot")}</option>
            <option value="threshold">{t("workouts.categories.threshold")}</option>
            <option value="vo2max">{t("workouts.categories.vo2max")}</option>
            <option value="anaerobic">{t("workouts.categories.anaerobic")}</option>
            <option value="sprint">{t("workouts.categories.sprint")}</option>
            <option value="test">{t("workouts.categories.test")}</option>
            <option value="custom">{t("workouts.categories.custom")}</option>
            <option value="easy">{t("workouts.categories.easy")}</option>
            <option value="intervals">{t("workouts.categories.intervals")}</option>
            <option value="full_body">{t("workouts.categories.full_body")}</option>
          </select>
        </label>

        {onDurationChange ? (
          <label className="grid gap-1 text-sm">
            <span className="text-xs text-[var(--pc-muted)]">
              {t("workouts.filter.duration")}
            </span>
            <select
              value={duration}
              onChange={(event) =>
                onDurationChange(event.target.value as DurationFilter)
              }
              className="min-h-10 w-full min-w-0 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
            >
              <option value="all">{t("workouts.filter.all_durations")}</option>
              <option value="short">{t("workouts.filter.duration_short")}</option>
              <option value="medium">{t("workouts.filter.duration_medium")}</option>
              <option value="long">{t("workouts.filter.duration_long")}</option>
            </select>
          </label>
        ) : null}

        {onIntensityChange ? (
          <label className="grid gap-1 text-sm">
            <span className="text-xs text-[var(--pc-muted)]">
              {t("workouts.filter.intensity")}
            </span>
            <select
              value={intensity}
              onChange={(event) =>
                onIntensityChange(event.target.value as IntensityFilter)
              }
              className="min-h-10 w-full min-w-0 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm"
            >
              <option value="all">{t("workouts.filter.all_intensities")}</option>
              <option value="easy">{t("workouts.filter.intensity_easy")}</option>
              <option value="moderate">{t("workouts.filter.intensity_moderate")}</option>
              <option value="hard">{t("workouts.filter.intensity_hard")}</option>
            </select>
          </label>
        ) : null}
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--pc-border)] pt-2.5 text-xs">
        <div className="flex items-center gap-2">
          {typeof resultCount === "number" ? (
            <span className="pc-pill">
              {typeof totalCount === "number" && totalCount !== resultCount
                ? t("workouts.filter.count_filtered", {
                    shown: resultCount,
                    total: totalCount,
                  })
                : t("workouts.filter.count", { count: resultCount })}
            </span>
          ) : null}
          {hasActiveFilters && onReset ? (
            <button
              type="button"
              onClick={onReset}
              className="text-xs font-medium text-[var(--pc-accent)] hover:underline"
            >
              {t("workouts.filter.reset")}
            </button>
          ) : null}
        </div>

        <label className="flex items-center gap-2 text-xs text-[var(--pc-muted)]">
          <span>{t("workouts.filter.sort")}</span>
          <select
            value={sortValue}
            onChange={(event) => {
              onSortChange?.(event.target.value);
              emit(searchValue, sportValue, categoryValue, event.target.value);
            }}
            className="min-h-8 rounded-lg border border-[var(--pc-border)] bg-[var(--pc-card)] px-2 text-xs text-[var(--pc-text)]"
          >
            <option value="recent">{t("workouts.filter.recent")}</option>
            <option value="name">{t("workouts.filter.name")}</option>
            <option value="duration">{t("workouts.filter.duration")}</option>
          </select>
        </label>
      </div>
    </section>
  );
}

export default WorkoutFilterBar;
