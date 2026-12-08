import { useTranslation } from "react-i18next";

import { IntervalEditor } from "./IntervalEditor";
import type { WorkoutRecord } from "./workoutApi";
import type {
  CyclingWorkoutSpec,
  CyclingCategory,
} from "./workoutTree";
import type { WorkoutExportFormat } from "./workoutFormats";

export interface WorkoutCardProps {
  record: WorkoutRecord;
  cyclingSpec: CyclingWorkoutSpec | null;
  editing: boolean;
  editingSpec: CyclingWorkoutSpec | null;
  editingName: string;
  editingDescription: string;
  editingCategory: string;
  ftpWatts: number;
  onOpenEditor: (record: WorkoutRecord) => void;
  onDuplicate: (record: WorkoutRecord) => void;
  onArchive: (record: WorkoutRecord) => void;
  onExport: (record: WorkoutRecord, format: WorkoutExportFormat) => void;
  onEditingNameChange: (name: string) => void;
  onEditingDescriptionChange: (description: string) => void;
  onEditingCategoryChange: (category: CyclingCategory) => void;
  onEditingSpecChange: (spec: CyclingWorkoutSpec) => void;
  onSave: () => void;
  onCancel: () => void;
}

export function WorkoutCard({
  record,
  cyclingSpec,
  editing,
  editingSpec,
  editingName,
  editingDescription,
  editingCategory,
  ftpWatts,
  onOpenEditor,
  onDuplicate,
  onArchive,
  onExport,
  onEditingNameChange,
  onEditingDescriptionChange,
  onEditingCategoryChange,
  onEditingSpecChange,
  onSave,
  onCancel,
}: WorkoutCardProps) {
  const { t } = useTranslation();
  return (
    <article
      className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
      data-testid={`workout-card-${record.id}`}
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold">{record.name}</h2>
          {record.description ? (
            <p className="mt-1 text-sm text-[var(--pc-muted)]">
              {record.description}
            </p>
          ) : null}
          <p className="mt-2 text-xs text-[var(--pc-muted)]">
            {t("workouts.card.sport")}:{" "}
            {t(`workouts.sports.${record.sport}`, {
              defaultValue: record.sport,
            })}{" "}
            · {t("workouts.card.category")}:{" "}
            {t(`workouts.categories.${record.category}`, {
              defaultValue: record.category,
            })}{" "}
            · {t("workouts.card.duration")}:{" "}
            {Math.max(0, Math.round(record.duration_s / 60))}{" "}
            {t("workouts.card.minutes")}
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          {cyclingSpec ? (
            <button
              type="button"
              onClick={() => onOpenEditor(record)}
              className="min-h-10 rounded-xl border border-[var(--pc-border)] px-3"
            >
              {t("workouts.actions.edit")}
            </button>
          ) : null}
          <button
            type="button"
            onClick={() => onDuplicate(record)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] px-3"
            data-testid={`duplicate-${record.id}`}
          >
            {t("workouts.actions.duplicate")}
          </button>
          <button
            type="button"
            onClick={() => onArchive(record)}
            className="min-h-10 rounded-xl border border-[var(--pc-rust)] px-3 text-[var(--pc-rust)]"
            data-testid={`archive-${record.id}`}
          >
            {t("workouts.actions.archive")}
          </button>
        </div>
      </div>
      <div className="mt-3 flex flex-wrap gap-2">
        <button
          type="button"
          onClick={() => onExport(record, "fit")}
          className="min-h-10 rounded-xl border border-[var(--pc-border)] px-3"
        >
          {t("workouts.actions.export_fit")}
        </button>
        {record.sport === "cycling" ? (
          <>
            {(["zwo", "erg", "mrc"] as const).map((format) => (
              <button
                type="button"
                key={format}
                onClick={() => onExport(record, format)}
                className="min-h-10 rounded-xl border border-[var(--pc-border)] px-3"
              >
                {t(`workouts.actions.export_${format}`)}
              </button>
            ))}
          </>
        ) : null}
      </div>
      {editing && editingSpec ? (
        <section className="mt-4 grid gap-3 border-t border-[var(--pc-border)] pt-4">
          <div className="grid gap-3 md:grid-cols-2">
            <label className="grid gap-1 text-sm">
              <span className="text-[var(--pc-muted)]">
                {t("workouts.builder.name")}
              </span>
              <input
                type="text"
                value={editingName}
                onChange={(event) => onEditingNameChange(event.target.value)}
                className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
              />
            </label>
            <label className="grid gap-1 text-sm">
              <span className="text-[var(--pc-muted)]">
                {t("workouts.filter.category")}
              </span>
              <select
                value={editingCategory}
                onChange={(event) =>
                  onEditingCategoryChange(
                    event.target.value as CyclingCategory,
                  )
                }
                className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
              >
                {[
                  "recovery",
                  "endurance",
                  "tempo",
                  "sweet_spot",
                  "threshold",
                  "vo2max",
                  "anaerobic",
                  "sprint",
                  "test",
                  "custom",
                ].map((category) => (
                  <option key={category} value={category}>
                    {t(`workouts.categories.${category}`)}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <label className="grid gap-1 text-sm">
            <span className="text-[var(--pc-muted)]">
              {t("workouts.editor.description")}
            </span>
            <textarea
              rows={3}
              value={editingDescription}
              onChange={(event) =>
                onEditingDescriptionChange(event.target.value)
              }
              className="rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 py-2"
            />
          </label>
          <IntervalEditor
            spec={editingSpec}
            path={{ topIndex: 0 }}
            ftpWatts={ftpWatts}
            onChange={(nextSpec) => onEditingSpecChange(nextSpec)}
          />
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={onSave}
              className="min-h-11 rounded-xl bg-[var(--pc-green)] px-4 text-white"
            >
              {t("workouts.actions.save")}
            </button>
            <button
              type="button"
              onClick={onCancel}
              className="min-h-11 rounded-xl border border-[var(--pc-border)] px-4"
            >
              {t("workouts.actions.cancel")}
            </button>
          </div>
        </section>
      ) : null}
    </article>
  );
}

export default WorkoutCard;
