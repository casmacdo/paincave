import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { useOptionalSharedBridge } from "../../bridge/BridgeContext";
import { PageHeader } from "../../components/PageHeader";
import { useAthlete } from "../../context/AthleteContext";
import i18next from "../../lib/i18n";
import { scheduleCalendarSession } from "../calendar/calendarApi";
import { QuickWorkoutBuilder } from "./QuickWorkoutBuilder";
import { WorkoutCard } from "./WorkoutCard";
import {
  WorkoutFilterBar,
  type DurationFilter,
  type IntensityFilter,
} from "./WorkoutFilterBar";
import {
  archiveWorkout,
  createWorkout,
  listWorkouts,
  updateWorkout,
  type WorkoutRecord,
} from "./workoutApi";
import {
  downloadWorkoutExport,
  parseWorkoutImport,
  type WorkoutExportFormat,
} from "./workoutFormats";
import type { QuickWorkoutSpec } from "./quickTemplates";
import {
  isCyclingWorkoutSpec,
  validateCyclingSpec,
  type CyclingCategory,
  type CyclingWorkoutSpec,
} from "./workoutTree";

export {
  archiveWorkout,
  createWorkout,
  duplicateWorkoutRecord,
  listWorkouts,
  updateWorkout,
  type WorkoutRecord,
} from "./workoutApi";

export interface WorkoutsPageProps {
  initialWorkouts?: WorkoutRecord[];
  onLoad?: () => Promise<WorkoutRecord[]>;
  onCreate?: (spec: unknown) => Promise<WorkoutRecord>;
  onUpdate?: (id: string, spec: unknown) => Promise<WorkoutRecord>;
  onArchive?: (id: string) => Promise<void>;
  ftpWatts?: number;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function cloneSpecWithName(spec: unknown, name: string): unknown {
  return isRecord(spec) ? { ...spec, name } : spec;
}

function language(): "fr-CA" | "en" {
  return i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA";
}

function matchesDuration(durationS: number, filter: DurationFilter): boolean {
  if (filter === "all") return true;
  const mins = durationS / 60;
  if (filter === "short") return mins <= 45;
  if (filter === "medium") return mins > 45 && mins <= 75;
  return mins > 75;
}

function matchesIntensity(
  category: string,
  filter: IntensityFilter,
): boolean {
  if (filter === "all") return true;
  if (filter === "easy") {
    return category === "recovery" || category === "endurance" || category === "easy";
  }
  if (filter === "moderate") {
    return category === "tempo" || category === "sweet_spot" || category === "full_body";
  }
  return (
    category === "threshold" ||
    category === "vo2max" ||
    category === "anaerobic" ||
    category === "sprint" ||
    category === "test" ||
    category === "intervals"
  );
}

export function WorkoutsPage({
  initialWorkouts,
  onLoad,
  onCreate,
  onUpdate,
  onArchive,
  ftpWatts,
}: WorkoutsPageProps) {
  const { t } = useTranslation();
  const bridge = useOptionalSharedBridge();
  const athlete = useAthlete();
  const resolvedFtp = ftpWatts ?? athlete.ftpWatts;

  const [workouts, setWorkouts] = useState<WorkoutRecord[]>(
    initialWorkouts ?? [],
  );
  const [query, setQuery] = useState("");
  const [sportFilter, setSportFilter] = useState("all");
  const [categoryFilter, setCategoryFilter] = useState("all");
  const [durationFilter, setDurationFilter] = useState<DurationFilter>("all");
  const [intensityFilter, setIntensityFilter] =
    useState<IntensityFilter>("all");
  const [sortBy, setSortBy] = useState("recent");
  const [builderOpen, setBuilderOpen] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingSpec, setEditingSpec] = useState<CyclingWorkoutSpec | null>(
    null,
  );
  const [editingName, setEditingName] = useState("");
  const [editingDescription, setEditingDescription] = useState("");
  const [editingCategory, setEditingCategory] =
    useState<CyclingCategory>("custom");
  const [statusKey, setStatusKey] = useState<string | null>(null);
  const [errorKey, setErrorKey] = useState<string | null>(null);
  const [loading, setLoading] = useState(initialWorkouts === undefined);

  useEffect(() => {
    if (initialWorkouts !== undefined) {
      setWorkouts(initialWorkouts);
      setLoading(false);
      return;
    }
    let mounted = true;
    setLoading(true);
    setErrorKey(null);
    const loader = onLoad ?? listWorkouts;
    void loader()
      .then((items) => {
        if (mounted) setWorkouts(items);
      })
      .catch(() => {
        if (mounted) setErrorKey("workouts.status.load_failed");
      })
      .finally(() => {
        if (mounted) setLoading(false);
      });
    return () => {
      mounted = false;
    };
  }, [initialWorkouts, onLoad]);

  const create = onCreate ?? createWorkout;
  const update = onUpdate ?? updateWorkout;
  const remove = onArchive ?? archiveWorkout;

  const createFromTemplate = async (spec: QuickWorkoutSpec): Promise<void> => {
    setErrorKey(null);
    try {
      const created = await create(spec);
      setWorkouts((current) => [created, ...current]);
      setStatusKey("workouts.status.created");
      setBuilderOpen(false);
    } catch {
      setErrorKey("workouts.status.save_failed");
    }
  };

  const duplicate = async (record: WorkoutRecord) => {
    const copyName = t("workouts.status.copy_name", { name: record.name });
    const tempId =
      typeof globalThis.crypto?.randomUUID === "function"
        ? `optimistic-${globalThis.crypto.randomUUID()}`
        : `optimistic-${Date.now()}`;
    const optimisticSpec = cloneSpecWithName(record.spec, copyName);
    const optimistic: WorkoutRecord = {
      ...record,
      id: tempId,
      name: copyName,
      spec: optimisticSpec,
    };
    setWorkouts((current) => [optimistic, ...current]);
    setErrorKey(null);
    try {
      const created = await create(optimisticSpec);
      setWorkouts((current) =>
        current.map((item) => (item.id === tempId ? created : item)),
      );
      setStatusKey("workouts.status.duplicated");
    } catch {
      setWorkouts((current) => current.filter((item) => item.id !== tempId));
      setErrorKey("workouts.status.duplicate_failed");
    }
  };

  const archive = async (record: WorkoutRecord) => {
    const index = workouts.findIndex((item) => item.id === record.id);
    setWorkouts((current) => current.filter((item) => item.id !== record.id));
    setErrorKey(null);
    try {
      await remove(record.id);
      setStatusKey("workouts.status.archived");
    } catch {
      setWorkouts((current) => {
        const restored = [...current];
        restored.splice(Math.max(0, index), 0, record);
        return restored;
      });
      setErrorKey("workouts.status.archive_failed");
    }
  };

  const openEditor = (record: WorkoutRecord) => {
    if (!isCyclingWorkoutSpec(record.spec)) {
      setErrorKey("workouts.validation.import_format");
      return;
    }
    setEditingId(record.id);
    setEditingSpec(record.spec);
    setEditingName(record.name);
    setEditingDescription(record.description);
    setEditingCategory(record.category as CyclingCategory);
  };

  const saveEdit = async (asCopy = false) => {
    if (!editingId || !editingSpec) return;
    const targetName = asCopy
      ? t("workouts.status.copy_name", { name: editingName })
      : editingName;
    const nextSpec: CyclingWorkoutSpec = {
      ...editingSpec,
      name: targetName,
      description: editingDescription,
      category: editingCategory,
    };
    const validation = validateCyclingSpec(nextSpec);
    if (validation.length > 0) {
      setErrorKey(validation[0] ?? "workouts.validation.import_format");
      return;
    }
    setErrorKey(null);
    if (asCopy) {
      try {
        const created = await create(nextSpec);
        setWorkouts((current) => [created, ...current]);
        setStatusKey("workouts.status.duplicated");
        setEditingId(null);
        setEditingSpec(null);
      } catch {
        setErrorKey("workouts.status.save_failed");
      }
      return;
    }

    const previous = workouts.find((item) => item.id === editingId);
    if (!previous) return;
    setWorkouts((current) =>
      current.map((item) =>
        item.id === editingId
          ? {
              ...item,
              name: editingName,
              description: editingDescription,
              category: editingCategory,
              spec: nextSpec,
            }
          : item,
      ),
    );
    try {
      const updated = await update(editingId, nextSpec);
      setWorkouts((current) =>
        current.map((item) => (item.id === editingId ? updated : item)),
      );
      setStatusKey("workouts.status.updated");
      setEditingId(null);
      setEditingSpec(null);
    } catch {
      setWorkouts((current) =>
        current.map((item) => (item.id === editingId ? previous : item)),
      );
      setErrorKey("workouts.status.save_failed");
    }
  };

  const handleSchedule = async (
    record: WorkoutRecord,
    scheduledDate: string,
  ) => {
    setErrorKey(null);
    try {
      await scheduleCalendarSession({
        workout_id: record.id,
        scheduled_date: scheduledDate,
      });
      setStatusKey("calendar.status.scheduled");
    } catch {
      setErrorKey("calendar.status.update_failed");
    }
  };

  const importFile = async (file: File) => {
    setErrorKey(null);
    setStatusKey(null);
    try {
      const spec = parseWorkoutImport(
        file.name,
        await file.text(),
        resolvedFtp,
        language(),
      );
      const created = await create(spec);
      setWorkouts((current) => [created, ...current]);
      setStatusKey("workouts.status.imported");
    } catch (error) {
      if (error instanceof Error && error.message.startsWith("workouts.")) {
        setErrorKey(error.message);
      } else {
        setErrorKey("workouts.status.import_failed");
      }
    }
  };

  const exportWorkout = async (
    record: WorkoutRecord,
    format: WorkoutExportFormat,
  ) => {
    setErrorKey(null);
    try {
      await downloadWorkoutExport(record.id, record.name, format);
    } catch (error) {
      if (error instanceof Error && error.message.startsWith("workouts.")) {
        setErrorKey(error.message);
      } else {
        setErrorKey("workouts.status.export_failed");
      }
    }
  };

  const resetFilters = () => {
    setQuery("");
    setSportFilter("all");
    setCategoryFilter("all");
    setDurationFilter("all");
    setIntensityFilter("all");
  };

  const filtered = workouts
    .filter((record) =>
      sportFilter === "all" ? true : record.sport === sportFilter,
    )
    .filter((record) =>
      categoryFilter === "all" ? true : record.category === categoryFilter,
    )
    .filter((record) => matchesDuration(record.duration_s, durationFilter))
    .filter((record) => matchesIntensity(record.category, intensityFilter))
    .filter((record) => {
      const needle = query.trim().toLowerCase();
      return (
        !needle ||
        record.name.toLowerCase().includes(needle) ||
        record.description.toLowerCase().includes(needle)
      );
    })
    .slice()
    .sort((left, right) => {
      if (sortBy === "name") return left.name.localeCompare(right.name);
      if (sortBy === "duration") return right.duration_s - left.duration_s;
      const leftTime = left.updated_at ?? left.created_at ?? "";
      const rightTime = right.updated_at ?? right.created_at ?? "";
      return rightTime.localeCompare(leftTime);
    });

  return (
    <main className="destination" data-testid="workouts-page">
      <PageHeader
        title={t("pages.workouts.title")}
        subtitle={t("pages.workouts.subtitle")}
        actions={
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => setBuilderOpen((open) => !open)}
              aria-expanded={builderOpen}
              className="btn-primary min-h-9 px-3 text-sm"
            >
              {t("workouts.actions.quick_templates")}
            </button>
            <label className="btn-secondary inline-flex min-h-9 cursor-pointer items-center px-3 text-sm">
              {t("workouts.import")}
              <input
                type="file"
                accept=".zwo,.erg,.mrc"
                className="sr-only"
                data-testid="workout-import-input"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  event.target.value = "";
                  if (file) void importFile(file);
                }}
              />
            </label>
          </div>
        }
      />

      {builderOpen ? (
        <div className="mb-4">
          <QuickWorkoutBuilder
            onCreate={createFromTemplate}
            ftpWatts={resolvedFtp}
          />
        </div>
      ) : null}

      <WorkoutFilterBar
        query={query}
        sport={sportFilter}
        category={categoryFilter}
        duration={durationFilter}
        intensity={intensityFilter}
        sort={sortBy}
        resultCount={filtered.length}
        totalCount={workouts.length}
        onQueryChange={setQuery}
        onSportChange={setSportFilter}
        onCategoryChange={setCategoryFilter}
        onDurationChange={setDurationFilter}
        onIntensityChange={setIntensityFilter}
        onSortChange={setSortBy}
        onReset={resetFilters}
      />

      {statusKey ? (
        <p className="mb-3 text-sm text-[var(--pc-accent)]" role="status">
          {t(statusKey)}
        </p>
      ) : null}
      {errorKey ? (
        <p className="mb-3 text-sm text-[var(--pc-rust)]" role="alert">
          {t(errorKey)}
        </p>
      ) : null}

      {loading ? (
        <p className="text-sm text-[var(--pc-muted)]">{t("common.loading")}</p>
      ) : filtered.length === 0 ? (
        <p className="pc-card text-sm text-[var(--pc-muted)]">
          {t("workouts.status.no_workouts")}
        </p>
      ) : (
        <div className="grid gap-3">
          {filtered.map((record) => (
            <WorkoutCard
              key={record.id}
              record={record}
              cyclingSpec={isCyclingWorkoutSpec(record.spec) ? record.spec : null}
              editing={editingId === record.id}
              editingSpec={editingId === record.id ? editingSpec : null}
              editingName={editingName}
              editingDescription={editingDescription}
              editingCategory={editingCategory}
              ftpWatts={resolvedFtp}
              onOpenEditor={openEditor}
              onDuplicate={(item) => void duplicate(item)}
              onArchive={(item) => void archive(item)}
              onExport={(item, format) => void exportWorkout(item, format)}
              onLoadTrainer={
                bridge
                  ? (item) => {
                      void bridge.launchWorkoutOnTrainer(item.id, {
                        workoutName: item.name,
                      });
                    }
                  : undefined
              }
              onSchedule={handleSchedule}
              onEditingNameChange={setEditingName}
              onEditingDescriptionChange={setEditingDescription}
              onEditingCategoryChange={setEditingCategory}
              onEditingSpecChange={setEditingSpec}
              onSave={() => void saveEdit(false)}
              onSaveAsCopy={() => void saveEdit(true)}
              onCancel={() => {
                setEditingId(null);
                setEditingSpec(null);
              }}
            />
          ))}
        </div>
      )}
    </main>
  );
}

export default WorkoutsPage;
