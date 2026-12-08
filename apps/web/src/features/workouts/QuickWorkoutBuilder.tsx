import { useState } from "react";
import { useTranslation } from "react-i18next";

import i18next from "../../lib/i18n";
import {
  buildQuickTemplate,
  getQuickTemplate,
  QUICK_TEMPLATES,
  type QuickTemplate,
  type QuickWorkoutSpec,
} from "./quickTemplates";

export interface QuickWorkoutBuilderProps {
  onCreate: (spec: QuickWorkoutSpec) => void | Promise<void>;
  initialTemplateId?: string;
  ftpWatts?: number;
}

function defaultTemplateName(template: QuickTemplate): string {
  const value = i18next.t(template.defaultNameKey);
  return typeof value === "string" ? value : template.id;
}

export function QuickWorkoutBuilder({
  onCreate,
  initialTemplateId,
}: QuickWorkoutBuilderProps) {
  const { t } = useTranslation();
  const initial =
    getQuickTemplate(initialTemplateId ?? "") ??
    QUICK_TEMPLATES.find((template) => template.id === "sweet_spot") ??
    QUICK_TEMPLATES[0];
  const [templateId, setTemplateId] = useState(initial?.id ?? "sweet_spot");
  const [name, setName] = useState(
    initial ? defaultTemplateName(initial) : "",
  );
  const [minutes, setMinutes] = useState(
    initial?.defaultMinutes ?? 60,
  );
  const [targetPct, setTargetPct] = useState(
    initial?.defaultTargetPct ?? 88,
  );
  const [intervals, setIntervals] = useState(
    initial?.defaultIntervals ?? 3,
  );
  const [errorKey, setErrorKey] = useState<string | null>(null);

  const selectedTemplate =
    getQuickTemplate(templateId) ?? initial ?? null;

  const selectTemplate = (template: QuickTemplate) => {
    setTemplateId(template.id);
    setName(defaultTemplateName(template));
    setMinutes(template.defaultMinutes);
    setTargetPct(template.defaultTargetPct);
    setIntervals(template.defaultIntervals);
    setErrorKey(null);
  };

  const submit = () => {
    if (name.trim().length === 0) {
      setErrorKey("workouts.validation.name_required");
      return;
    }
    if (name.length > 120) {
      setErrorKey("workouts.validation.name_too_long");
      return;
    }
    if (minutes < 15 || minutes > 240) {
      setErrorKey("workouts.validation.invalid_duration");
      return;
    }
    if (
      selectedTemplate?.sport === "cycling" &&
      (targetPct < 40 || targetPct > 150)
    ) {
      setErrorKey("workouts.validation.ftp_range");
      return;
    }
    if (
      selectedTemplate?.sport === "cycling" &&
      (intervals < 1 || intervals > 50)
    ) {
      setErrorKey("workouts.validation.ramp_range");
      return;
    }

    const spec = buildQuickTemplate(
      templateId,
      {
        name,
        minutes,
        targetPct,
        intervals,
      },
      i18next.resolvedLanguage?.startsWith("en") ? "en" : "fr-CA",
    );
    setErrorKey(null);
    const result = onCreate(spec);
    if (result instanceof Promise) {
      void result.catch(() =>
        setErrorKey("workouts.validation.import_format"),
      );
    }
  };

  return (
    <section
      className="mb-4 rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-4"
      data-testid="quick-workout-builder"
    >
      <div className="mb-3">
        <h2 className="text-lg font-semibold">
          {t("workouts.builder.title")}
        </h2>
        <p className="text-sm text-[var(--pc-muted)]">
          {t("workouts.builder.subtitle")}
        </p>
      </div>
      <div className="mb-4 grid gap-2 md:grid-cols-3">
        {QUICK_TEMPLATES.map((template) => (
          <button
            type="button"
            key={template.id}
            aria-pressed={templateId === template.id}
            onClick={() => selectTemplate(template)}
            className={
              templateId === template.id
                ? "min-h-20 rounded-xl border border-[var(--pc-green)] bg-[var(--pc-inset)] p-3 text-left"
                : "min-h-20 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-3 text-left"
            }
          >
            <span className="block font-semibold">
              {t(template.nameKey)}
            </span>
            <span className="mt-1 block text-sm text-[var(--pc-muted)]">
              {t(template.descriptionKey)}
            </span>
          </button>
        ))}
      </div>
      <div className="grid gap-3 md:grid-cols-2">
        <label className="grid gap-1 text-sm">
          <span className="text-[var(--pc-muted)]">
            {t("workouts.builder.name")}
          </span>
          <input
            key="quick-template-name"
            type="text"
            value={name}
            onChange={(event) => setName(event.target.value)}
            className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        <label className="grid gap-1 text-sm">
          <span className="text-[var(--pc-muted)]">
            {t("workouts.builder.minutes")}
          </span>
          <input
            key="quick-template-minutes"
            type="number"
            min={15}
            max={240}
            value={minutes}
            onChange={(event) =>
              setMinutes(Number(event.target.value))
            }
            className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
          />
        </label>
        {selectedTemplate?.sport === "cycling" ? (
          <>
            <label className="grid gap-1 text-sm">
              <span className="text-[var(--pc-muted)]">
                {t("workouts.builder.target")}
              </span>
              <input
                key="quick-template-target"
                type="number"
                min={40}
                max={150}
                value={targetPct}
                onChange={(event) =>
                  setTargetPct(Number(event.target.value))
                }
                className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
              />
            </label>
            <label className="grid gap-1 text-sm">
              <span className="text-[var(--pc-muted)]">
                {t("workouts.builder.intervals")}
              </span>
              <input
                key="quick-template-intervals"
                type="number"
                min={1}
                max={50}
                value={intervals}
                onChange={(event) =>
                  setIntervals(Number(event.target.value))
                }
                className="min-h-11 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3"
              />
            </label>
          </>
        ) : null}
      </div>
      {errorKey ? (
        <p role="alert" className="mt-3 text-sm text-[var(--pc-rust)]">
          {t(errorKey)}
        </p>
      ) : null}
      <button
        type="button"
        onClick={submit}
        className="mt-4 min-h-11 rounded-xl bg-[var(--pc-green)] px-4 text-white"
      >
        {t("workouts.builder.create")}
      </button>
    </section>
  );
}

export default QuickWorkoutBuilder;
