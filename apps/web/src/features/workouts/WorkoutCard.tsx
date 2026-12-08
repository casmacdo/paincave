import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";

import { localTodayIso } from "../../lib/dates";
import { LiveWorkoutChart } from "../ride/LiveWorkoutChart";
import { formatClock } from "../ride/powerZones";
import { flattenCyclingSpecWithPaths } from "./flattenWorkoutSpec";
import { IntervalEditor } from "./IntervalEditor";
import type { WorkoutRecord } from "./workoutApi";
import type { WorkoutExportFormat } from "./workoutFormats";
import {
  intervalPathKey,
  type CyclingCategory,
  type CyclingWorkoutSpec,
  type IntervalEditorPath,
} from "./workoutTree";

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
  onLoadTrainer?: (record: WorkoutRecord) => void;
  onSchedule?: (record: WorkoutRecord, scheduledDate: string) => Promise<void>;
  onEditingNameChange: (name: string) => void;
  onEditingDescriptionChange: (description: string) => void;
  onEditingCategoryChange: (category: CyclingCategory) => void;
  onEditingSpecChange: (spec: CyclingWorkoutSpec) => void;
  onSave: () => void;
  onSaveAsCopy?: () => void;
  onCancel: () => void;
}

function stepTargetLabel(
  step: ReturnType<typeof flattenCyclingSpecWithPaths>[number]["step"],
): string {
  if (
    typeof step.watts_start === "number" &&
    typeof step.watts_end === "number"
  ) {
    if (step.watts_start === step.watts_end) {
      return `${Math.round(step.watts_start)} W`;
    }
    return `${Math.round(step.watts_start)} → ${Math.round(step.watts_end)} W`;
  }
  if (typeof step.grade_pct === "number") {
    return `${step.grade_pct.toFixed(1)}%`;
  }
  if (typeof step.resistance_pct === "number") {
    return `${Math.round(step.resistance_pct)}%`;
  }
  return "—";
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
  onLoadTrainer,
  onSchedule,
  onEditingNameChange,
  onEditingDescriptionChange,
  onEditingCategoryChange,
  onEditingSpecChange,
  onSave,
  onSaveAsCopy,
  onCancel,
}: WorkoutCardProps) {
  const { t } = useTranslation();
  const [expanded, setExpanded] = useState(false);
  const [scheduleOpen, setScheduleOpen] = useState(false);
  const [scheduleDate, setScheduleDate] = useState(localTodayIso());
  const [scheduling, setScheduling] = useState(false);
  const [selectedPath, setSelectedPath] = useState<IntervalEditorPath>({
    topIndex: 0,
  });

  const activeSpec = editing && editingSpec ? editingSpec : cyclingSpec;
  const flattened = useMemo(
    () => (activeSpec ? flattenCyclingSpecWithPaths(activeSpec, ftpWatts) : []),
    [activeSpec, ftpWatts],
  );
  const flatSteps = useMemo(() => flattened.map((f) => f.step), [flattened]);
  const selectedKey = intervalPathKey(selectedPath);

  const handleSchedule = async () => {
    if (!onSchedule || !scheduleDate) return;
    setScheduling(true);
    try {
      await onSchedule(record, scheduleDate);
      setScheduleOpen(false);
    } finally {
      setScheduling(false);
    }
  };

  return (
    <article
      className="pc-card"
      data-testid={`workout-card-${record.id}`}
    >
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="text-base font-semibold text-[var(--pc-text)]">
              {record.name}
            </h2>
            <span className="pc-pill">
              {t(`workouts.categories.${record.category}`, {
                defaultValue: record.category,
              })}
            </span>
          </div>
          {record.description ? (
            <p className="mt-1 text-sm text-[var(--pc-muted)]">
              {record.description}
            </p>
          ) : null}
          <p className="mt-1.5 text-xs text-[var(--pc-muted)]">
            {t("workouts.card.sport")}:{" "}
            {t(`workouts.sports.${record.sport}`, {
              defaultValue: record.sport,
            })}{" "}
            · {t("workouts.card.duration")}:{" "}
            {Math.max(0, Math.round(record.duration_s / 60))}{" "}
            {t("workouts.card.minutes")}
            {record.predicted_tss
              ? ` · ${Math.round(record.predicted_tss)} TSS`
              : ""}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {record.sport === "cycling" && onLoadTrainer ? (
            <button
              type="button"
              onClick={() => onLoadTrainer(record)}
              className="btn-primary min-h-9 px-3 text-xs"
              data-testid={`workout-load-trainer-${record.id}`}
            >
              {t("calendar.dock.load_trainer")}
            </button>
          ) : null}
          {onSchedule ? (
            <button
              type="button"
              onClick={() => setScheduleOpen((open) => !open)}
              className="btn-secondary min-h-9 px-3 text-xs"
              aria-expanded={scheduleOpen}
            >
              {t("workouts.actions.schedule")}
            </button>
          ) : null}
          {flatSteps.length > 0 && !editing ? (
            <button
              type="button"
              onClick={() => setExpanded((open) => !open)}
              className="btn-secondary min-h-9 px-3 text-xs"
              aria-expanded={expanded}
            >
              {expanded
                ? t("workouts.actions.hide_steps")
                : t("workouts.actions.inspect")}
            </button>
          ) : null}
          {cyclingSpec ? (
            <button
              type="button"
              onClick={() => {
                setSelectedPath({ topIndex: 0 });
                onOpenEditor(record);
              }}
              className="btn-secondary min-h-9 px-3 text-xs"
            >
              {t("workouts.actions.edit")}
            </button>
          ) : null}
          <button
            type="button"
            onClick={() => onDuplicate(record)}
            className="btn-secondary min-h-9 px-3 text-xs"
            data-testid={`duplicate-${record.id}`}
          >
            {t("workouts.actions.duplicate")}
          </button>
          <button
            type="button"
            onClick={() => onArchive(record)}
            className="min-h-9 rounded-xl border border-[var(--pc-rust)]/40 px-3 text-xs text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]"
            data-testid={`archive-${record.id}`}
          >
            {t("workouts.actions.archive")}
          </button>
        </div>
      </div>

      {/* Inline Schedule Row */}
      {scheduleOpen && onSchedule ? (
        <div className="mt-3 flex flex-wrap items-center gap-2 rounded-xl bg-[var(--pc-inset)] p-2.5">
          <input
            type="date"
            value={scheduleDate}
            onChange={(event) => setScheduleDate(event.target.value)}
            className="min-h-9 rounded-lg border border-[var(--pc-border)] bg-[var(--pc-card)] px-2.5 text-sm"
          />
          <button
            type="button"
            disabled={scheduling}
            onClick={() => void handleSchedule()}
            className="btn-primary min-h-9 px-3 text-xs"
          >
            {t("workouts.actions.confirm_schedule")}
          </button>
          <button
            type="button"
            onClick={() => setScheduleOpen(false)}
            className="btn-secondary min-h-9 px-3 text-xs"
          >
            {t("common.cancel")}
          </button>
        </div>
      ) : null}

      {/* Compact Profile Preview (when not expanded/editing) */}
      {flatSteps.length > 0 && !expanded && !editing ? (
        <div className="mt-3">
          <LiveWorkoutChart
            steps={flatSteps}
            ftpWatts={ftpWatts}
            compact={true}
          />
        </div>
      ) : null}

      {/* Expanded Inspector */}
      {expanded && !editing && flatSteps.length > 0 ? (
        <section className="mt-3 grid gap-3 border-t border-[var(--pc-border)] pt-3">
          <LiveWorkoutChart steps={flatSteps} ftpWatts={ftpWatts} />
          <div className="grid max-h-56 gap-1 overflow-y-auto pr-1">
            {flattened.map((item) => (
              <div
                key={item.flatIndex}
                className="flex items-center justify-between gap-2 rounded-lg bg-[var(--pc-inset)] px-3 py-1.5 text-xs"
              >
                <span className="truncate font-medium text-[var(--pc-text)]">
                  {item.flatIndex + 1}. {item.step.label || stepTargetLabel(item.step)}
                </span>
                <span className="shrink-0 tabular-nums text-[var(--pc-muted)]">
                  {formatClock(item.step.duration_s)} · {stepTargetLabel(item.step)}
                  {item.step.cadence_rpm ? ` · ${item.step.cadence_rpm} rpm` : ""}
                </span>
              </div>
            ))}
          </div>
          <div className="flex flex-wrap gap-1.5">
            <button
              type="button"
              onClick={() => onExport(record, "fit")}
              className="btn-secondary min-h-8 px-2.5 text-xs"
            >
              {t("workouts.actions.export_fit")}
            </button>
            {record.sport === "cycling"
              ? (["zwo", "erg", "mrc"] as const).map((format) => (
                  <button
                    type="button"
                    key={format}
                    onClick={() => onExport(record, format)}
                    className="btn-secondary min-h-8 px-2.5 text-xs"
                  >
                    {t(`workouts.actions.export_${format}`)}
                  </button>
                ))
              : null}
          </div>
        </section>
      ) : null}

      {/* Compact Export Bar for non-cycling workouts without expanded inspector */}
      {flatSteps.length === 0 ? (
        <div className="mt-3 flex flex-wrap gap-1.5">
          <button
            type="button"
            onClick={() => onExport(record, "fit")}
            className="btn-secondary min-h-8 px-2.5 text-xs"
          >
            {t("workouts.actions.export_fit")}
          </button>
        </div>
      ) : null}

      {/* Full Step Editor */}
      {editing && editingSpec ? (
        <section className="mt-4 grid gap-3 border-t border-[var(--pc-border)] pt-4">
          <div className="grid gap-3 md:grid-cols-2">
            <label className="grid gap-1 text-sm">
              <span className="text-xs text-[var(--pc-muted)]">
                {t("workouts.builder.name")}
              </span>
              <input
                type="text"
                value={editingName}
                onChange={(event) => onEditingNameChange(event.target.value)}
                className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
              />
            </label>
            <label className="grid gap-1 text-sm">
              <span className="text-xs text-[var(--pc-muted)]">
                {t("workouts.filter.category")}
              </span>
              <select
                value={editingCategory}
                onChange={(event) =>
                  onEditingCategoryChange(event.target.value as CyclingCategory)
                }
                className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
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
            <span className="text-xs text-[var(--pc-muted)]">
              {t("workouts.editor.description")}
            </span>
            <textarea
              rows={2}
              value={editingDescription}
              onChange={(event) =>
                onEditingDescriptionChange(event.target.value)
              }
              className="rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 py-2 text-sm"
            />
          </label>

          {flatSteps.length > 0 ? (
            <LiveWorkoutChart
              steps={flatSteps}
              ftpWatts={ftpWatts}
              onStepClick={(flatIdx) => {
                const match = flattened[flatIdx];
                if (match) setSelectedPath(match.path);
              }}
            />
          ) : null}

          {/* Selectable Steps List (all top-level and repeat steps) */}
          <div className="grid gap-2 lg:grid-cols-[240px_1fr]">
            <div
              className="grid max-h-72 content-start gap-1 overflow-y-auto rounded-xl border border-[var(--pc-border)] bg-[var(--pc-inset)] p-2"
              aria-label={t("workouts.editor.steps_list")}
            >
              {flattened.map((item) => {
                const key = intervalPathKey(item.path);
                const active = key === selectedKey;
                return (
                  <button
                    key={item.flatIndex}
                    type="button"
                    onClick={() => setSelectedPath(item.path)}
                    className={`flex items-center justify-between gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition ${
                      active
                        ? "bg-[var(--pc-accent)] text-white"
                        : "bg-[var(--pc-card)] text-[var(--pc-text)] hover:border-[var(--pc-accent)]"
                    }`}
                  >
                    <span className="truncate font-medium">
                      {item.flatIndex + 1}. {item.step.label || stepTargetLabel(item.step)}
                    </span>
                    <span
                      className={`shrink-0 tabular-nums ${
                        active ? "text-white/85" : "text-[var(--pc-muted)]"
                      }`}
                    >
                      {formatClock(item.step.duration_s)}
                    </span>
                  </button>
                );
              })}
            </div>

            <IntervalEditor
              spec={editingSpec}
              path={selectedPath}
              ftpWatts={ftpWatts}
              onChange={(nextSpec, nextPath) => {
                setSelectedPath(nextPath);
                onEditingSpecChange(nextSpec);
              }}
            />
          </div>

          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={onSave}
              className="btn-primary min-h-10"
            >
              {t("workouts.actions.save")}
            </button>
            {onSaveAsCopy ? (
              <button
                type="button"
                onClick={onSaveAsCopy}
                className="btn-secondary min-h-10"
              >
                {t("workouts.actions.save_copy")}
              </button>
            ) : null}
            <button
              type="button"
              onClick={onCancel}
              className="btn-secondary min-h-10"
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
