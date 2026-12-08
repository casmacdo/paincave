import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { downloadWorkoutExport } from "../workouts/workoutFormats";
import type { CalendarSession, CalendarWorkout } from "./calendarApi";

export interface CalendarSessionSheetProps {
  session: CalendarSession;
  workout?: CalendarWorkout;
  onClose: () => void;
  onReschedule: (session: CalendarSession, nextDate: string) => Promise<void>;
  onToggleSkip: (session: CalendarSession) => Promise<void>;
  onDelete: (session: CalendarSession) => Promise<void>;
  onLoadTrainer?: (workout: CalendarWorkout) => void;
}

export function CalendarSessionSheet({
  session,
  workout,
  onClose,
  onReschedule,
  onToggleSkip,
  onDelete,
  onLoadTrainer,
}: CalendarSessionSheetProps) {
  const { t } = useTranslation();
  const [nextDate, setNextDate] = useState(session.scheduled_date);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [busy, setBusy] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);

  useEffect(() => {
    setNextDate(session.scheduled_date);
    setConfirmDelete(false);
    setExportError(null);
  }, [session.id, session.scheduled_date]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [onClose]);

  const resolvedWorkout: CalendarWorkout = workout ?? {
    id: session.workout_id,
    name: session.workout_name ?? session.workout_id,
    sport: session.workout_sport ?? "cycling",
    category: session.workout_category,
    duration_s: session.workout_duration_s,
    predicted_tss: session.workout_predicted_tss,
  };

  const isCycling = resolvedWorkout.sport === "cycling";
  const isSkipped = session.status === "skipped";

  const handleMove = async () => {
    if (!nextDate || nextDate === session.scheduled_date) return;
    setBusy(true);
    try {
      await onReschedule(session, nextDate);
      onClose();
    } finally {
      setBusy(false);
    }
  };

  const handleToggleSkip = async () => {
    setBusy(true);
    try {
      await onToggleSkip(session);
      onClose();
    } finally {
      setBusy(false);
    }
  };

  const handleDelete = async () => {
    setBusy(true);
    try {
      await onDelete(session);
      onClose();
    } finally {
      setBusy(false);
    }
  };

  const handleExportFit = async () => {
    setExportError(null);
    try {
      await downloadWorkoutExport(
        resolvedWorkout.id,
        resolvedWorkout.name,
        "fit",
      );
    } catch {
      setExportError(t("workouts.status.export_failed"));
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/30 p-4"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
      data-testid="calendar-session-sheet-backdrop"
    >
      <section
        role="dialog"
        aria-modal="true"
        aria-label={resolvedWorkout.name}
        className="w-[min(520px,calc(100vw-32px))] rounded-2xl border border-[var(--pc-border)] bg-[var(--pc-card)] p-5 shadow-xl"
        data-testid="calendar-session-sheet"
      >
        <div className="flex items-start justify-between gap-3">
          <div>
            <p className="text-xs font-semibold uppercase tracking-wide text-[var(--pc-accent)]">
              {session.scheduled_date}
            </p>
            <h2 className="mt-1 text-lg font-semibold text-[var(--pc-text)]">
              {resolvedWorkout.name}
            </h2>
            <p className="mt-0.5 text-xs text-[var(--pc-muted)]">
              {[
                resolvedWorkout.sport
                  ? t(`workouts.sports.${resolvedWorkout.sport}`, {
                      defaultValue: resolvedWorkout.sport,
                    })
                  : "",
                resolvedWorkout.category
                  ? t(`workouts.categories.${resolvedWorkout.category}`, {
                      defaultValue: t("workouts.categories.custom"),
                    })
                  : "",
                resolvedWorkout.duration_s
                  ? `${Math.max(1, Math.round(resolvedWorkout.duration_s / 60))} min`
                  : "",
                resolvedWorkout.predicted_tss
                  ? `${Math.round(resolvedWorkout.predicted_tss)} TSS`
                  : "",
              ]
                .filter(Boolean)
                .join(" · ")}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-[var(--pc-border)] px-2.5 py-1 text-sm text-[var(--pc-muted)] hover:text-[var(--pc-text)]"
            aria-label={t("common.cancel")}
          >
            ×
          </button>
        </div>

        {session.coach_rationale ? (
          <div className="mt-3 rounded-xl bg-[var(--pc-inset)] p-3 text-sm text-[var(--pc-text-secondary)]">
            <p className="text-[11px] font-semibold uppercase tracking-wide text-[var(--pc-muted)]">
              {t("calendar.sheet.rationale")}
            </p>
            <p className="mt-1">{session.coach_rationale}</p>
          </div>
        ) : null}

        {/* Reschedule */}
        <div className="mt-4 flex flex-wrap items-end gap-2">
          <label className="grid flex-1 gap-1 text-xs text-[var(--pc-muted)]">
            <span>{t("calendar.sheet.reschedule_date")}</span>
            <input
              type="date"
              value={nextDate}
              onChange={(event) => setNextDate(event.target.value)}
              className="min-h-10 rounded-xl border border-[var(--pc-border)] bg-[var(--pc-card)] px-3 text-sm text-[var(--pc-text)]"
            />
          </label>
          <button
            type="button"
            disabled={busy || !nextDate || nextDate === session.scheduled_date}
            onClick={() => void handleMove()}
            className="btn-secondary min-h-10"
          >
            {t("calendar.sheet.move")}
          </button>
        </div>

        {exportError ? (
          <p className="mt-2 text-xs text-[var(--pc-rust)]" role="alert">
            {exportError}
          </p>
        ) : null}

        {/* Actions */}
        <div className="mt-5 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--pc-border)] pt-4">
          <div className="flex flex-wrap gap-2">
            {isCycling && onLoadTrainer ? (
              <button
                type="button"
                className="btn-primary min-h-10"
                onClick={() => {
                  onLoadTrainer(resolvedWorkout);
                  onClose();
                }}
              >
                {t("calendar.dock.load_trainer")}
              </button>
            ) : null}
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleToggleSkip()}
              className="btn-secondary min-h-10"
            >
              {isSkipped
                ? t("calendar.sheet.unskip")
                : t("calendar.sheet.skip")}
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleExportFit()}
              className="btn-secondary min-h-10"
            >
              {t("workouts.actions.export_fit")}
            </button>
          </div>

          {confirmDelete ? (
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleDelete()}
                className="btn-danger min-h-10"
                data-testid="confirm-delete-session"
              >
                {t("calendar.sheet.confirm_delete")}
              </button>
              <button
                type="button"
                onClick={() => setConfirmDelete(false)}
                className="btn-secondary min-h-10"
              >
                {t("common.cancel")}
              </button>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setConfirmDelete(true)}
              className="min-h-10 rounded-xl border border-[var(--pc-rust)]/40 px-3 text-sm text-[var(--pc-rust)] hover:bg-[var(--pc-rust-soft)]"
              data-testid="sheet-delete-session"
            >
              {t("calendar.actions.delete")}
            </button>
          )}
        </div>
      </section>
    </div>
  );
}
