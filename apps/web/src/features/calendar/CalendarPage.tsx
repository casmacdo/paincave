import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { useOptionalSharedBridge } from "../../bridge/BridgeContext";
import { ActivityDetailModal } from "../../components/ActivityDetailModal";
import { PageHeader } from "../../components/PageHeader";
import { SafeLink } from "../../components/SafeLink";
import { useAthlete } from "../../context/AthleteContext";
import { localTodayIso } from "../../lib/dates";
import { createWorkout } from "../workouts/workoutApi";
import type { QuickWorkoutSpec } from "../workouts/quickTemplates";
import { CalendarDayCell } from "./CalendarDayCell";
import { CalendarDock } from "./CalendarDock";
import { CalendarSessionSheet } from "./CalendarSessionSheet";
import {
  deleteCalendarSession,
  getCalendar,
  listCalendarWorkouts,
  moveCalendarSession,
  patchCalendarSession,
  scheduleCalendarSession,
  swapCalendarSessions,
  type CalendarCompletedRide,
  type CalendarResponse,
  type CalendarSession,
  type CalendarWorkout,
  type PatchSessionPayload,
  type ScheduleSessionPayload,
  type SessionMutationResponse,
} from "./calendarApi";
import {
  getCalendarMultiWeekRange,
  getMultiWeekDates,
  shiftWeek,
} from "./calendarGrid";
import { executeCalendarDrop } from "./calendarOperations";
import { CalendarToolbar } from "./CalendarToolbar";

export interface CalendarPageProps {
  initialSessions?: readonly CalendarSession[];
  sessions?: readonly CalendarSession[];
  plannedSessions?: readonly CalendarSession[];
  initialWorkouts?: readonly CalendarWorkout[];
  workouts?: readonly CalendarWorkout[];
  initialCalendar?: CalendarResponse;
  initialData?: CalendarResponse;
  calendar?: CalendarResponse;
  weekStart?: string;
  initialWeekStart?: string;
  onLoad?: (start: string, end: string) => Promise<CalendarResponse>;
  onLoadCalendar?: (start: string, end: string) => Promise<CalendarResponse>;
  onLoadWorkouts?: () => Promise<readonly CalendarWorkout[]>;
  onSchedule?: (
    payload: ScheduleSessionPayload,
  ) => Promise<SessionMutationResponse>;
  onPatch?: (
    id: string,
    payload: PatchSessionPayload,
  ) => Promise<SessionMutationResponse>;
  onMove?: (
    id: string,
    scheduledDate: string,
  ) => Promise<SessionMutationResponse>;
  onCopy?: (
    payload: ScheduleSessionPayload,
  ) => Promise<SessionMutationResponse>;
  onDelete?: (id: string) => Promise<void>;
  onInvalidate?: () => void | Promise<void>;
  onRefresh?: () => void | Promise<void>;
  onLoadTrainer?: (workout: CalendarWorkout) => void;
}

export function CalendarPage({
  initialSessions,
  initialWorkouts,
  initialCalendar,
  initialData,
  sessions: sessionsProp,
  plannedSessions,
  workouts: workoutsProp,
  calendar,
  weekStart,
  initialWeekStart,
  onLoad,
  onLoadCalendar,
  onLoadWorkouts,
  onSchedule,
  onPatch,
  onMove,
  onCopy,
  onDelete,
  onInvalidate,
  onRefresh,
  onLoadTrainer,
}: CalendarPageProps) {
  const { t } = useTranslation();
  const bridge = useOptionalSharedBridge();
  const athlete = useAthlete();

  const resolvedInitialSessions =
    initialSessions ?? sessionsProp ?? plannedSessions;
  const resolvedInitialWorkouts = initialWorkouts ?? workoutsProp;
  const resolvedInitialCalendar = initialCalendar ?? initialData ?? calendar;
  const resolvedLoader = onLoadCalendar ?? onLoad;

  const [anchorDate, setAnchorDate] = useState(
    initialWeekStart ?? weekStart ?? localTodayIso(),
  );
  const [weeksCount, setWeeksCount] = useState<1 | 4>(4);
  const [sessions, setSessions] = useState<CalendarSession[]>(
    resolvedInitialCalendar?.planned_sessions ??
      (resolvedInitialSessions ? [...resolvedInitialSessions] : []),
  );
  const [completedRides, setCompletedRides] = useState<CalendarCompletedRide[]>(
    resolvedInitialCalendar?.completed_rides ?? [],
  );
  const [workouts, setWorkouts] = useState<CalendarWorkout[]>(
    resolvedInitialWorkouts ? [...resolvedInitialWorkouts] : [],
  );
  const [selectedWorkoutId, setSelectedWorkoutId] = useState<string | null>(
    null,
  );
  const [inspectSession, setInspectSession] = useState<CalendarSession | null>(
    null,
  );
  const [selectedRideUuid, setSelectedRideUuid] = useState<string | null>(null);
  const [loading, setLoading] = useState(
    resolvedInitialSessions === undefined &&
      resolvedInitialCalendar === undefined,
  );
  const [errorKey, setErrorKey] = useState<string | null>(null);
  const [statusKey, setStatusKey] = useState<string | null>(null);

  const range = getCalendarMultiWeekRange(anchorDate, weeksCount);
  const weeks = getMultiWeekDates(anchorDate, weeksCount);

  useEffect(() => {
    if (resolvedInitialCalendar) {
      setSessions(resolvedInitialCalendar.planned_sessions);
      setCompletedRides(resolvedInitialCalendar.completed_rides ?? []);
      setLoading(false);
      return;
    }
    if (resolvedInitialSessions !== undefined) {
      setSessions([...resolvedInitialSessions]);
      setLoading(false);
      return;
    }
    let mounted = true;
    setLoading(true);
    const loader =
      resolvedLoader ?? ((start: string, end: string) => getCalendar(start, end));
    void loader(range.start, range.end)
      .then((response) => {
        if (!mounted) return;
        setSessions(response.planned_sessions);
        setCompletedRides(response.completed_rides ?? []);
      })
      .catch(() => {
        if (mounted) setErrorKey("calendar.status.load_failed");
      })
      .finally(() => {
        if (mounted) setLoading(false);
      });
    return () => {
      mounted = false;
    };
  }, [
    resolvedInitialSessions,
    resolvedInitialCalendar,
    resolvedLoader,
    range.start,
    range.end,
  ]);

  useEffect(() => {
    if (resolvedInitialWorkouts !== undefined) {
      setWorkouts([...resolvedInitialWorkouts]);
      return;
    }
    let mounted = true;
    void (onLoadWorkouts ?? listCalendarWorkouts)()
      .then((items) => {
        if (mounted) setWorkouts([...items]);
      })
      .catch(() => {
        if (mounted) setErrorKey("calendar.status.workouts_failed");
      });
    return () => {
      mounted = false;
    };
  }, [resolvedInitialWorkouts, onLoadWorkouts]);

  const refresh = async (): Promise<void> => {
    setErrorKey(null);
    if (onRefresh) {
      await Promise.resolve(onRefresh()).catch(() => undefined);
    }
    try {
      const loader =
        resolvedLoader ??
        ((start: string, end: string) => getCalendar(start, end));
      const response = await loader(range.start, range.end);
      setSessions(response.planned_sessions);
      setCompletedRides(response.completed_rides ?? []);
    } catch {
      setErrorKey("calendar.status.refresh_failed");
    }
  };

  const schedule =
    onSchedule ??
    ((payload: ScheduleSessionPayload) => scheduleCalendarSession(payload));
  const patch =
    onPatch ??
    ((id: string, payload: PatchSessionPayload) =>
      patchCalendarSession(id, payload));
  const move =
    onMove ??
    ((id: string, scheduledDate: string) =>
      moveCalendarSession(id, scheduledDate));
  const copy =
    onCopy ??
    ((payload: ScheduleSessionPayload) => scheduleCalendarSession(payload));
  const remove = onDelete ?? ((id: string) => deleteCalendarSession(id));

  const effectiveLoadTrainer =
    onLoadTrainer ??
    (bridge
      ? (workout: CalendarWorkout) => {
          void bridge.launchWorkoutOnTrainer(workout.id, {
            workoutName: workout.name,
          });
        }
      : undefined);

  const onDropSession = async (
    sessionId: string,
    targetDate: string,
    copyOperation: boolean,
  ): Promise<void> => {
    const source = sessions.find((session) => session.id === sessionId);
    if (!source) return;
    const targetSession = sessions.find(
      (session) =>
        session.id !== source.id &&
        session.scheduled_date === targetDate &&
        session.status !== "completed" &&
        session.status !== "skipped",
    );
    setStatusKey(null);
    try {
      await executeCalendarDrop({
        source,
        targetDate,
        copy: copyOperation,
        targetSession,
        moveSession: move,
        copySession: copy,
        swapSessions: (first, second) =>
          swapCalendarSessions(first, second, patch),
        invalidate: onInvalidate,
        refresh,
      });
      setStatusKey(
        copyOperation
          ? "calendar.status.copied"
          : targetSession
            ? "calendar.status.swapped"
            : "calendar.status.moved",
      );
    } catch {
      setErrorKey("calendar.status.update_failed");
    }
  };

  const onDropWorkout = async (
    workoutId: string,
    targetDate: string,
  ): Promise<void> => {
    const targetSession = sessions.find(
      (session) =>
        session.scheduled_date === targetDate &&
        session.status !== "completed" &&
        session.status !== "skipped",
    );
    setStatusKey(null);
    try {
      if (onInvalidate) {
        await Promise.resolve(onInvalidate()).catch(() => undefined);
      }
      await schedule({
        workout_id: workoutId,
        scheduled_date: targetDate,
        replace_existing: targetSession !== undefined,
      });
      await refresh();
      setStatusKey("calendar.status.scheduled");
    } catch {
      await refresh();
      setErrorKey("calendar.status.update_failed");
    }
  };

  const deleteSession = async (session: CalendarSession) => {
    const previous = sessions;
    setSessions((current) => current.filter((item) => item.id !== session.id));
    try {
      if (onInvalidate) {
        await Promise.resolve(onInvalidate()).catch(() => undefined);
      }
      await remove(session.id);
      await refresh();
      setStatusKey("calendar.status.deleted");
    } catch {
      setSessions(previous);
      setErrorKey("calendar.status.update_failed");
    }
  };

  const rescheduleSession = async (
    session: CalendarSession,
    nextDate: string,
  ) => {
    setErrorKey(null);
    try {
      await move(session.id, nextDate);
      await refresh();
      setStatusKey("calendar.status.moved");
    } catch {
      setErrorKey("calendar.status.update_failed");
    }
  };

  const toggleSkipSession = async (session: CalendarSession) => {
    setErrorKey(null);
    try {
      await patch(session.id, {
        status: session.status === "skipped" ? "planned" : "skipped",
      });
      await refresh();
      setStatusKey("calendar.status.updated");
    } catch {
      setErrorKey("calendar.status.update_failed");
    }
  };

  const handleCreateTemplate = async (spec: QuickWorkoutSpec) => {
    setErrorKey(null);
    try {
      const created = await createWorkout(spec);
      setWorkouts((current) => [created, ...current]);
      setStatusKey("workouts.status.created");
    } catch {
      setErrorKey("workouts.status.save_failed");
    }
  };

  return (
    <main className="destination" data-testid="calendar-page">
      <PageHeader
        title={t("pages.calendar.title")}
        subtitle={t("pages.calendar.subtitle")}
        actions={
          <SafeLink
            to="/workouts"
            className="btn-secondary inline-flex min-h-9 items-center no-underline"
          >
            {t("nav.workouts")} →
          </SafeLink>
        }
      />

      <CalendarToolbar
        range={range}
        weeksCount={weeksCount}
        onWeeksCountChange={setWeeksCount}
        onPrevious={() => setAnchorDate((current) => shiftWeek(current, -1))}
        onToday={() => setAnchorDate(localTodayIso())}
        onNext={() => setAnchorDate((current) => shiftWeek(current, 1))}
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
      ) : (
        <div className="grid gap-4" data-testid="calendar-week-grid">
          {weeks.map((weekDates) => {
            const weekStartIso = weekDates[0] ?? "";
            const weekEndIso = weekDates[6] ?? "";
            const weekSessions = sessions.filter(
              (s) =>
                s.scheduled_date >= weekStartIso &&
                s.scheduled_date <= weekEndIso,
            );
            const weekRides = completedRides.filter(
              (r) => r.ride_day >= weekStartIso && r.ride_day <= weekEndIso,
            );
            const completedTss = Math.round(
              weekRides.reduce((sum, r) => sum + (r.tss ?? 0), 0),
            );
            const plannedTss = Math.round(
              weekSessions
                .filter((s) => s.status !== "skipped")
                .reduce((sum, s) => sum + (s.workout_predicted_tss ?? 0), 0),
            );
            return (
              <section key={weekStartIso} className="grid gap-2">
                <div className="flex flex-wrap items-center justify-between gap-2 px-1 text-xs text-[var(--pc-muted)]">
                  <span className="font-medium text-[var(--pc-text-secondary)]">
                    {weekStartIso} – {weekEndIso}
                  </span>
                  <div className="flex flex-wrap items-center gap-3 tabular-nums">
                    <span>
                      {t("calendar.week_summary.completed", {
                        count: weekRides.length,
                        tss: completedTss,
                      })}
                    </span>
                    <span>
                      {t("calendar.week_summary.planned", {
                        count: weekSessions.filter((s) => s.status !== "skipped")
                          .length,
                        tss: plannedTss,
                      })}
                    </span>
                  </div>
                </div>

                <div className="grid gap-2.5 md:grid-cols-2 xl:grid-cols-7">
                  {weekDates.map((date) => (
                    <CalendarDayCell
                      key={date}
                      date={date}
                      sessions={sessions.filter(
                        (session) => session.scheduled_date === date,
                      )}
                      completedRides={completedRides.filter(
                        (ride) => ride.ride_day === date,
                      )}
                      onSessionDrop={(sessionId, targetDate, copyOperation) =>
                        void onDropSession(sessionId, targetDate, copyOperation)
                      }
                      onWorkoutDrop={(workoutId, targetDate) =>
                        void onDropWorkout(workoutId, targetDate)
                      }
                      onSelectSession={(session) => {
                        setSelectedWorkoutId(session.workout_id);
                        setInspectSession(session);
                      }}
                      onSelectRide={(rideUuid) => setSelectedRideUuid(rideUuid)}
                    />
                  ))}
                </div>
              </section>
            );
          })}
        </div>
      )}

      <div className="mt-5">
        <CalendarDock
          workouts={workouts}
          selectedWorkoutId={selectedWorkoutId ?? undefined}
          onSelectWorkout={(item) => setSelectedWorkoutId(item.id)}
          onLoadTrainer={effectiveLoadTrainer}
          onCreateTemplate={handleCreateTemplate}
        />
      </div>

      {inspectSession ? (
        <CalendarSessionSheet
          session={inspectSession}
          workout={workouts.find((w) => w.id === inspectSession.workout_id)}
          onClose={() => setInspectSession(null)}
          onReschedule={rescheduleSession}
          onToggleSkip={toggleSkipSession}
          onDelete={deleteSession}
          onLoadTrainer={effectiveLoadTrainer}
        />
      ) : null}

      {selectedRideUuid ? (
        <ActivityDetailModal
          rideUuid={selectedRideUuid}
          open={true}
          units={athlete.units}
          onClose={() => setSelectedRideUuid(null)}
          onChanged={() => void refresh()}
          onDeleted={() => {
            setSelectedRideUuid(null);
            void refresh();
          }}
        />
      ) : null}
    </main>
  );
}

export { CalendarDock, CalendarDayCell };
export default CalendarPage;
