import { useTranslation } from "react-i18next";

export interface WorkoutFilterBarProps {
  query?: string;
  searchQuery?: string;
  sport?: string;
  sportFilter?: string;
  category?: string;
  categoryFilter?: string;
  sort?: string;
  sortBy?: string;
  onQueryChange?: (query: string) => void;
  onSearchChange?: (query: string) => void;
  onSportChange?: (sport: string) => void;
  onCategoryChange?: (category: string) => void;
  onSortChange?: (sort: string) => void;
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
  sort,
  sortBy,
  onQueryChange,
  onSearchChange,
  onSportChange,
  onCategoryChange,
  onSortChange,
  onFiltersChange,
}: WorkoutFilterBarProps) {
  const { t } = useTranslation();
  const searchValue = query ?? searchQuery ?? "";
  const sportValue = sport ?? sportFilter ?? "all";
  const categoryValue = category ?? categoryFilter ?? "all";
  const sortValue = sort ?? sortBy ?? "recent";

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
      className="mb-4 grid gap-3 rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3 md:grid-cols-[minmax(180px,1fr)_160px_160px_140px]"
      aria-label={t("workouts.filter.category")}
    >
      <label className="grid gap-1 text-sm">
        <span className="text-[var(--pc-muted)]">
          {t("workouts.filter.search")}
        </span>
        <input
          type="search"
          value={searchValue}
          onChange={(event) => {
            onQueryChange?.(event.target.value);
            onSearchChange?.(event.target.value);
            emit(
              event.target.value,
              sportValue,
              categoryValue,
              sortValue,
            );
          }}
          placeholder={t("workouts.search_placeholder")}
          className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
        />
      </label>
      <label className="grid gap-1 text-sm">
        <span className="text-[var(--pc-muted)]">
          {t("workouts.filter.sport")}
        </span>
        <select
          value={sportValue}
          onChange={(event) => {
            onSportChange?.(event.target.value);
            emit(
              searchValue,
              event.target.value,
              categoryValue,
              sortValue,
            );
          }}
          className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
        >
          <option value="all">{t("workouts.filter.all_sports")}</option>
          <option value="cycling">{t("workouts.sports.cycling")}</option>
          <option value="running">{t("workouts.sports.running")}</option>
          <option value="strength">{t("workouts.sports.strength")}</option>
        </select>
      </label>
      <label className="grid gap-1 text-sm">
        <span className="text-[var(--pc-muted)]">
          {t("workouts.filter.category")}
        </span>
        <select
          value={categoryValue}
          onChange={(event) => {
            onCategoryChange?.(event.target.value);
            emit(
              searchValue,
              sportValue,
              event.target.value,
              sortValue,
            );
          }}
          className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
        >
          <option value="all">
            {t("workouts.filter.all_categories")}
          </option>
          <option value="recovery">
            {t("workouts.categories.recovery")}
          </option>
          <option value="endurance">
            {t("workouts.categories.endurance")}
          </option>
          <option value="tempo">
            {t("workouts.categories.tempo")}
          </option>
          <option value="sweet_spot">
            {t("workouts.categories.sweet_spot")}
          </option>
          <option value="threshold">
            {t("workouts.categories.threshold")}
          </option>
          <option value="vo2max">
            {t("workouts.categories.vo2max")}
          </option>
          <option value="anaerobic">
            {t("workouts.categories.anaerobic")}
          </option>
          <option value="sprint">
            {t("workouts.categories.sprint")}
          </option>
          <option value="test">{t("workouts.categories.test")}</option>
          <option value="custom">
            {t("workouts.categories.custom")}
          </option>
          <option value="easy">{t("workouts.categories.easy")}</option>
          <option value="intervals">
            {t("workouts.categories.intervals")}
          </option>
          <option value="full_body">
            {t("workouts.categories.full_body")}
          </option>
        </select>
      </label>
      <label className="grid gap-1 text-sm">
        <span className="text-[var(--pc-muted)]">
          {t("workouts.filter.sort")}
        </span>
        <select
          value={sortValue}
          onChange={(event) => {
            onSortChange?.(event.target.value);
            emit(
              searchValue,
              sportValue,
              categoryValue,
              event.target.value,
            );
          }}
          className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
        >
          <option value="recent">{t("workouts.filter.recent")}</option>
          <option value="name">{t("workouts.filter.name")}</option>
          <option value="duration">{t("workouts.filter.duration")}</option>
        </select>
      </label>
    </section>
  );
}

export default WorkoutFilterBar;
