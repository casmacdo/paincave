import { useTranslation } from "react-i18next";

import type { CyclingAtomicStep } from "./workoutTree";

export interface IntervalEditorFields {
  duration: string;
  targetMode: string;
  startPct: string;
  endPct: string;
  startWatts: string;
  endWatts: string;
  grade: string;
  resistance: string;
  cadence: string;
  label: string;
}

interface IntervalTargetFieldsProps {
  step: CyclingAtomicStep;
  fields: IntervalEditorFields;
  pathKey: string;
  onChange: (field: keyof IntervalEditorFields, value: string) => void;
}

export function IntervalTargetFields({
  step,
  fields,
  pathKey,
  onChange,
}: IntervalTargetFieldsProps) {
  const { t } = useTranslation();
  const steady = step.type === "steady";
  const ramp = step.type === "ramp";
  return (
    <>
      {steady || ramp ? (
        <label className="grid gap-1 text-sm">
          <span className="text-[var(--pc-muted)]">
            {t("workouts.editor.target_mode")}
          </span>
          <select
            key={`mode-${pathKey}`}
            value={fields.targetMode}
            onChange={(event) => onChange("targetMode", event.target.value)}
            className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          >
            {steady ? (
              <>
                <option value="steady_ftp">
                  {t("workouts.editor.steady_ftp")}
                </option>
                <option value="steady_watts">
                  {t("workouts.editor.steady_watts")}
                </option>
              </>
            ) : (
              <>
                <option value="ramp_ftp">
                  {t("workouts.editor.ramp_ftp")}
                </option>
                <option value="ramp_watts">
                  {t("workouts.editor.ramp_watts")}
                </option>
              </>
            )}
          </select>
        </label>
      ) : null}
      {steady && fields.targetMode === "steady_ftp" ? (
        <label className="grid gap-1 text-sm">
          <span className="text-[var(--pc-muted)]">
            {t("workouts.editor.steady_ftp")}
          </span>
          <input
            key={`ftp-${pathKey}`}
            type="number"
            min={1}
            max={300}
            value={fields.startPct}
            onChange={(event) => onChange("startPct", event.target.value)}
            className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
      ) : null}
      {steady && fields.targetMode === "steady_watts" ? (
        <label className="grid gap-1 text-sm">
          <span className="text-[var(--pc-muted)]">
            {t("workouts.editor.steady_watts")}
          </span>
          <input
            key={`watts-${pathKey}`}
            type="number"
            min={1}
            max={2500}
            value={fields.startWatts}
            onChange={(event) => onChange("startWatts", event.target.value)}
            className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
      ) : null}
      {ramp && fields.targetMode === "ramp_ftp" ? (
        <>
          <label className="grid gap-1 text-sm">
            <span className="text-[var(--pc-muted)]">
              {t("workouts.editor.start_ftp")}
            </span>
            <input
              type="number"
              min={1}
              max={300}
              value={fields.startPct}
              onChange={(event) => onChange("startPct", event.target.value)}
              className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
            />
          </label>
          <label className="grid gap-1 text-sm">
            <span className="text-[var(--pc-muted)]">
              {t("workouts.editor.end_ftp")}
            </span>
            <input
              type="number"
              min={1}
              max={300}
              value={fields.endPct}
              onChange={(event) => onChange("endPct", event.target.value)}
              className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
            />
          </label>
        </>
      ) : null}
      {ramp && fields.targetMode === "ramp_watts" ? (
        <>
          <label className="grid gap-1 text-sm">
            <span className="text-[var(--pc-muted)]">
              {t("workouts.editor.start_watts")}
            </span>
            <input
              type="number"
              min={1}
              max={2500}
              value={fields.startWatts}
              onChange={(event) => onChange("startWatts", event.target.value)}
              className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
            />
          </label>
          <label className="grid gap-1 text-sm">
            <span className="text-[var(--pc-muted)]">
              {t("workouts.editor.end_watts")}
            </span>
            <input
              type="number"
              min={1}
              max={2500}
              value={fields.endWatts}
              onChange={(event) => onChange("endWatts", event.target.value)}
              className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
            />
          </label>
        </>
      ) : null}
      {step.type === "slope" ? (
        <label className="grid gap-1 text-sm">
          <span className="text-[var(--pc-muted)]">
            {t("workouts.editor.grade")}
          </span>
          <input
            type="number"
            min={-10}
            max={20}
            step={0.1}
            value={fields.grade}
            onChange={(event) => onChange("grade", event.target.value)}
            className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
      ) : null}
      {step.type === "free_ride" ? (
        <label className="grid gap-1 text-sm">
          <span className="text-[var(--pc-muted)]">
            {t("workouts.editor.resistance")}
          </span>
          <input
            type="number"
            min={0}
            max={100}
            value={fields.resistance}
            onChange={(event) => onChange("resistance", event.target.value)}
            className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
      ) : null}
    </>
  );
}

export default IntervalTargetFields;
