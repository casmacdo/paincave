import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { localTodayIso } from "../../lib/dates";
import { CalendarDayCell } from "./CalendarDayCell";
import { CalendarDock } from "./CalendarDock";
import {
  deleteCalendarSession,
  getCalendar,
  listCalendarWorkouts,
  moveCalendarSession,
  patchCalendarSession,
  scheduleCalendarSession,
  swapCalendarSessions,
  type CalendarResponse,
  type CalendarSession,
  type CalendarWorkout,
  type PatchSessionPayload,
  type ScheduleSessionPayload,
  type SessionMutationResponse,
} from "./calendarApi";
import {
  getCalendarWeekRange,
  getWeekDates,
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
  onLoad?: (
    start: string,
    end: string,
  ) => Promise<CalendarResponse>;
  onLoadCalendar?: (
    start: string,
    end: string,
  ) => Promise<CalendarResponse>;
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
  const resolvedInitialSessions =
    initialSessions ?? sessionsProp ?? plannedSessions;
  const resolvedInitialWorkouts =
    initialWorkouts ?? workoutsProp;
  const resolvedInitialCalendar =
    initialCalendar ?? initialData ?? calendar;
  const resolvedLoader =
    onLoadCalendar ?? onLoad;
  const resolvedInvalidate =
    onInvalidate;
  const resolvedRefresh =
    onRefresh;
  const [anchorDate, setAnchorDate] = useState(
    initialWeekStart ?? weekStart ?? localTodayIso(),
  );
  const [sessions, setSessions] = useState<CalendarSession[]>(
    resolvedInitialCalendar?.planned_sessions ??
      (resolvedInitialSessions ? [...resolvedInitialSessions] : []),
  );
  const [workouts, setWorkouts] = useState<CalendarWorkout[]>(
    resolvedInitialWorkouts ? [...resolvedInitialWorkouts] : [],
  );
  const [selectedWorkoutId, setSelectedWorkoutId] =
    useState<string | null>(null);
  const [loading, setLoading] = useState(
    resolvedInitialSessions === undefined &&
      resolvedInitialCalendar === undefined,
  );
  const [errorKey, setErrorKey] = useState<string | null>(null);
  const [statusKey, setStatusKey] = useState<string | null>(null);

  const range = getCalendarWeekRange(anchorDate);
  const weekDates = getWeekDates(anchorDate);

  useEffect(() => {
    if (resolvedInitialCalendar) {
      setSessions(resolvedInitialCalendar.planned_sessions);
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
      resolvedLoader ??
      ((start: string, end: string) => getCalendar(start, end));
    void loader(range.start, range.end)
      .then((response) => {
        if (mounted) setSessions(response.planned_sessions);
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
    if (resolvedRefresh) {
      await Promise.resolve(resolvedRefresh()).catch(() => undefined);
    }
    try {
      const loader =
        resolvedLoader ??
        ((start: string, end: string) => getCalendar(start, end));
      const response = await loader(range.start, range.end);
      setSessions(response.planned_sessions);
    } catch {
      setErrorKey("calendar.status.refresh_failed");
    }
  };

  const schedule =
    onSchedule ??
    ((payload: ScheduleSessionPayload) =>
      scheduleCalendarSession(payload));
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
    ((payload: ScheduleSessionPayload) =>
      scheduleCalendarSession(payload));
  const remove =
    onDelete ??
    ((id: string) => deleteCalendarSession(id));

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
        invalidate: resolvedInvalidate,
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
      if (resolvedInvalidate) {
        await Promise.resolve(resolvedInvalidate()).catch(() => undefined);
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
    setSessions((current) =>
      current.filter((item) => item.id !== session.id),
    );
    try {
      if (resolvedInvalidate) {
        await Promise.resolve(resolvedInvalidate()).catch(() => undefined);
      }
      await remove(session.id);
      await refresh();
      setStatusKey("calendar.status.deleted");
    } catch {
      setSessions(previous);
      setErrorKey("calendar.status.update_failed");
    }
  };

  const selectedWorkout =
    workouts.find((item) => item.id === selectedWorkoutId) ??
    (workouts[0] ?? undefined);

  return (
    <main className="destination" data-testid="calendar-page">
      <header className="destination-header">
        <p className="eyebrow">{t("app.name")}</p>
        <h1>{t("pages.calendar.title")}</h1>
        <p>{t("pages.calendar.subtitle")}</p>
      </header>
      <CalendarToolbar
        range={range}
        onPrevious={() =>
          setAnchorDate((current) => shiftWeek(current, -1))
        }
        onToday={() => setAnchorDate(localTodayIso())}
        onNext={() =>
          setAnchorDate((current) => shiftWeek(current, 1))
        }
      />
      {statusKey ? (
        <p className="mb-3 text-sm text-[var(--pc-green)]" role="status">
          {t(statusKey)}
        </p>
      ) : null}
      {errorKey ? (
        <p className="mb-3 text-sm text-[var(--pc-rust)]" role="alert">
          {t(errorKey)}
        </p>
      ) : null}
      {loading ? (
        <p className="text-sm text-[var(--pc-muted)]">
          {t("common.loading")}
        </p>
      ) : (
        <div
          className="grid gap-3 md:grid-cols-2 xl:grid-cols-7"
          data-testid="calendar-week-grid"
        >
          {weekDates.map((date) => (
            <CalendarDayCell
              key={date}
              date={date}
              sessions={sessions.filter(
                (session) => session.scheduled_date === date,
              )}
              onSessionDrop={(sessionId, targetDate, copyOperation) =>
                void onDropSession(
                  sessionId,
                  targetDate,
                  copyOperation,
                )
              }
              onWorkoutDrop={(workoutId, targetDate) =>
                void onDropWorkout(workoutId, targetDate)
              }
              onSelectSession={(session) => {
                setSelectedWorkoutId(session.workout_id);
              }}
              onDeleteSession={(session) =>
                void deleteSession(session)
              }
            />
          ))}
        </div>
      )}
      <div className="mt-4">
        <CalendarDock
          workouts={workouts}
          selectedWorkout={selectedWorkout}
          selectedWorkoutId={selectedWorkoutId ?? undefined}
          onSelectWorkout={(item) => setSelectedWorkoutId(item.id)}
          onLoadTrainer={onLoadTrainer}
        />
      </div>
    </main>
  );
}

export { CalendarDock, CalendarDayCell };
export default CalendarPage;
