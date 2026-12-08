import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import {
  IntervalTargetFields,
  type IntervalEditorFields,
} from "./IntervalTargetFields";
import {
  applyIntervalEditDraft,
  draftFromAtomicStep,
  getIntervalAtomicStep,
  intervalPathKey,
  type CyclingAtomicStep,
  type CyclingWorkoutSpec,
  type IntervalEditorPath,
  type IntervalEditDraft,
  type ValidationKey,
} from "./workoutTree";

export interface IntervalEditorProps {
  spec?: CyclingWorkoutSpec;
  path?: IntervalEditorPath;
  step?: CyclingAtomicStep;
  ftpWatts?: number;
  onChange?: (
    nextSpec: CyclingWorkoutSpec,
    nextPath: IntervalEditorPath,
  ) => void;
  onStepChange?: (nextStep: CyclingAtomicStep) => void;
  onDraftChange?: (draft: IntervalEditDraft) => void;
  onClose?: () => void;
}

function toFields(draft: IntervalEditDraft): IntervalEditorFields {
  return {
    duration: String(draft.duration_s),
    targetMode: draft.target_mode,
    startPct: String(draft.start_pct),
    endPct: String(draft.end_pct),
    startWatts: String(draft.start_watts),
    endWatts: String(draft.end_watts),
    grade: String(draft.grade_pct),
    resistance: String(draft.resistance_pct),
    cadence: draft.cadence_rpm === null ? "" : String(draft.cadence_rpm),
    label: draft.label,
  };
}

function toDraft(fields: IntervalEditorFields): IntervalEditDraft {
  const numberOrZero = (value: string): number => {
    const parsed = Number(value);
    return Number.isFinite(parsed) ? parsed : 0;
  };
  const targetMode =
    fields.targetMode === "steady_watts"
      ? "steady_watts"
      : fields.targetMode === "ramp_ftp"
        ? "ramp_ftp"
        : fields.targetMode === "ramp_watts"
          ? "ramp_watts"
          : fields.targetMode === "slope"
            ? "slope"
            : fields.targetMode === "free_ride"
              ? "free_ride"
              : "steady_ftp";
  return {
    duration_s: numberOrZero(fields.duration),
    target_mode: targetMode,
    start_pct: numberOrZero(fields.startPct),
    end_pct: numberOrZero(fields.endPct),
    start_watts: numberOrZero(fields.startWatts),
    end_watts: numberOrZero(fields.endWatts),
    grade_pct: numberOrZero(fields.grade),
    resistance_pct: numberOrZero(fields.resistance),
    cadence_rpm:
      fields.cadence.trim() === "" ? null : numberOrZero(fields.cadence),
    label: fields.label,
  };
}

export function IntervalEditor({
  spec,
  path,
  step,
  ftpWatts = 250,
  onChange,
  onStepChange,
  onDraftChange,
  onClose,
}: IntervalEditorProps) {
  const { t } = useTranslation();
  const resolvedPath = path ?? { topIndex: 0 };
  const pathKey = intervalPathKey(resolvedPath);
  const resolvedStep = spec
    ? getIntervalAtomicStep(spec, resolvedPath)
    : step ?? null;
  const initialDraft = useMemo(
    () =>
      resolvedStep ? draftFromAtomicStep(resolvedStep, ftpWatts) : null,
    [ftpWatts, resolvedStep],
  );

  const [fields, setFields] = useState<IntervalEditorFields>(() =>
    initialDraft
      ? toFields(initialDraft)
      : toFields({
          duration_s: 300,
          target_mode: "steady_ftp",
          start_pct: 75,
          end_pct: 75,
          start_watts: 188,
          end_watts: 188,
          grade_pct: 0,
          resistance_pct: 20,
          cadence_rpm: null,
          label: "",
        }),
  );
  const [errorKey, setErrorKey] = useState<ValidationKey | null>(null);
  const lastPathKeyRef = useRef(pathKey);

  // Sync local draft ONLY when selecting a different step path (never on keystroke re-renders).
  useEffect(() => {
    if (lastPathKeyRef.current !== pathKey) {
      lastPathKeyRef.current = pathKey;
      if (initialDraft) {
        setFields(toFields(initialDraft));
        setErrorKey(null);
      }
    }
  }, [pathKey, initialDraft]);

  const applyFields = (nextFields: IntervalEditorFields): boolean => {
    const draft = toDraft(nextFields);
    onDraftChange?.(draft);
    if (spec) {
      const result = applyIntervalEditDraft(spec, resolvedPath, draft);
      if (!result.ok) {
        setErrorKey(result.errorKey ?? null);
        return false;
      }
      setErrorKey(null);
      onChange?.(result.spec, result.path);
      return true;
    }
    if (step) {
      const workingSpec: CyclingWorkoutSpec = {
        schema_version: 1,
        sport: "cycling",
        name: "",
        description: "",
        category: "custom",
        steps: [step],
      };
      const result = applyIntervalEditDraft(
        workingSpec,
        { topIndex: 0 },
        draft,
      );
      if (!result.ok) {
        setErrorKey(result.errorKey ?? null);
        return false;
      }
      const nextStep = getIntervalAtomicStep(result.spec, { topIndex: 0 });
      setErrorKey(null);
      if (nextStep) onStepChange?.(nextStep);
      return true;
    }
    return false;
  };

  const updateField = (field: keyof IntervalEditorFields, value: string) => {
    setFields((current) => {
      const next = { ...current, [field]: value };
      applyFields(next);
      return next;
    });
  };

  if (!resolvedStep) {
    return (
      <aside
        className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
        data-testid="interval-editor"
      >
        <p className="text-sm text-[var(--pc-muted)]">
          {t("workouts.validation.no_steps")}
        </p>
      </aside>
    );
  }

  return (
    <aside
      className="rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
      data-testid="interval-editor"
      data-step-key={pathKey}
    >
      <div className="mb-3 flex items-center justify-between gap-3">
        <h3 className="text-sm font-semibold text-[var(--pc-text)]">
          {t("workouts.editor.title")}
        </h3>
        {onClose ? (
          <button
            type="button"
            className="btn-secondary min-h-9 px-3 text-xs"
            onClick={onClose}
          >
            {t("workouts.editor.close")}
          </button>
        ) : null}
      </div>
      <div className="grid gap-3 md:grid-cols-2">
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("workouts.editor.duration")}
          </span>
          <input
            type="number"
            min={5}
            max={14400}
            value={fields.duration}
            onChange={(event) => updateField("duration", event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <IntervalTargetFields
          step={resolvedStep}
          fields={fields}
          pathKey={pathKey}
          onChange={updateField}
        />
        <label className="grid gap-1 text-sm">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("workouts.editor.cadence")}
          </span>
          <input
            type="number"
            min={40}
            max={140}
            value={fields.cadence}
            onChange={(event) => updateField("cadence", event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <label className="grid gap-1 text-sm md:col-span-2">
          <span className="text-xs text-[var(--pc-muted)]">
            {t("workouts.editor.label")}
          </span>
          <input
            type="text"
            value={fields.label}
            onChange={(event) => updateField("label", event.target.value)}
            className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
      </div>
      {errorKey ? (
        <p role="alert" className="mt-3 text-sm text-[var(--pc-rust)]">
          {t(errorKey)}
        </p>
      ) : null}
      <button
        type="button"
        className="btn-primary mt-4 min-h-10"
        onClick={() => applyFields(fields)}
      >
        {t("workouts.editor.apply")}
      </button>
    </aside>
  );
}

export default IntervalEditor;
