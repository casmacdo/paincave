import { apiFetch } from "../../lib/api";

export interface CalendarWorkout {
  id: string;
  name: string;
  sport: string;
  category?: string | null;
  description?: string | null;
  duration_s?: number | null;
  predicted_tss?: number | null;
  spec?: unknown;
}

export interface CalendarSession {
  id: string;
  user_id?: string | null;
  scheduled_date: string;
  workout_id: string;
  status?: string | null;
  coach_rationale?: string | null;
  completed_ride_uuid?: string | null;
  workout_name?: string | null;
  workout_sport?: string | null;
  workout_category?: string | null;
  workout_duration_s?: number | null;
  workout_predicted_tss?: number | null;
  created_at?: string | null;
  updated_at?: string | null;
}

export interface CalendarCompletedRide {
  ride_uuid: string;
  name?: string | null;
  sport?: string | null;
  ride_day: string;
  duration_s?: number | null;
  distance_m?: number | null;
  tss?: number | null;
  avg_power?: number | null;
  np_watts?: number | null;
  avg_hr?: number | null;
}

export interface CalendarResponse {
  planned_sessions: CalendarSession[];
  completed_rides?: CalendarCompletedRide[];
}

export interface ScheduleSessionPayload {
  scheduled_date: string;
  workout_id: string;
  coach_rationale?: string | null;
  replace_existing?: boolean;
}

export interface PatchSessionPayload {
  scheduled_date?: string;
  status?: "planned" | "completed" | "skipped";
  coach_rationale?: string | null;
}

export interface SessionMutationResponse {
  session: CalendarSession;
  warnings?: string[];
}

interface CalendarListResponse {
  workouts?: CalendarWorkout[];
}

export async function getCalendar(
  start: string,
  end: string,
): Promise<CalendarResponse> {
  const response = await apiFetch<CalendarResponse>(
    `/api/calendar?start=${encodeURIComponent(start)}&end=${encodeURIComponent(end)}`,
  );
  return {
    planned_sessions: Array.isArray(response.planned_sessions)
      ? response.planned_sessions
      : [],
    completed_rides: Array.isArray(response.completed_rides)
      ? response.completed_rides
      : [],
  };
}

export async function listCalendar(
  start: string,
  end: string,
): Promise<CalendarResponse> {
  return getCalendar(start, end);
}

export async function listCalendarWorkouts(): Promise<CalendarWorkout[]> {
  const response = await apiFetch<CalendarListResponse>("/api/workouts");
  return Array.isArray(response.workouts) ? response.workouts : [];
}

export async function scheduleCalendarSession(
  payload: ScheduleSessionPayload,
): Promise<SessionMutationResponse> {
  return apiFetch<SessionMutationResponse>(
    "/api/calendar/sessions",
    { method: "POST", body: payload },
  );
}

export async function patchCalendarSession(
  id: string,
  payload: PatchSessionPayload,
): Promise<SessionMutationResponse> {
  return apiFetch<SessionMutationResponse>(
    `/api/calendar/sessions/${encodeURIComponent(id)}`,
    { method: "PATCH", body: payload },
  );
}

export async function deleteCalendarSession(id: string): Promise<void> {
  await apiFetch<{ ok: boolean }>(
    `/api/calendar/sessions/${encodeURIComponent(id)}`,
    { method: "DELETE" },
  );
}

export async function moveCalendarSession(
  id: string,
  scheduledDate: string,
): Promise<SessionMutationResponse> {
  return patchCalendarSession(id, { scheduled_date: scheduledDate });
}

export async function copyCalendarSession(
  workoutId: string,
  scheduledDate: string,
  replaceExisting = false,
): Promise<SessionMutationResponse> {
  return scheduleCalendarSession({
    workout_id: workoutId,
    scheduled_date: scheduledDate,
    replace_existing: replaceExisting,
  });
}

export interface CalendarSwapCallbacks {
  invalidate?: () => void | Promise<void>;
  refresh?: () => void | Promise<void>;
}

export async function swapCalendarSessions(
  source: CalendarSession,
  target: CalendarSession,
  patch: (
    id: string,
    payload: PatchSessionPayload,
  ) => Promise<SessionMutationResponse> = patchCalendarSession,
  callbacks: CalendarSwapCallbacks = {},
): Promise<SessionMutationResponse[]> {
  try {
    const sourceResult = await patch(source.id, {
      scheduled_date: target.scheduled_date,
    });
    const targetResult = await patch(target.id, {
      scheduled_date: source.scheduled_date,
    });
    return [sourceResult, targetResult];
  } finally {
    if (callbacks.invalidate) {
      await Promise.resolve(callbacks.invalidate()).catch(() => undefined);
    }
    if (callbacks.refresh) {
      await Promise.resolve(callbacks.refresh()).catch(() => undefined);
    }
  }
}

export type PlannedSession = CalendarSession;
export type PlannedSessionRecord = CalendarSession;
export type CalendarMutationResponse = SessionMutationResponse;
export const loadCalendar = getCalendar;
export const scheduleSession = scheduleCalendarSession;
export const patchSession = patchCalendarSession;
export const moveSession = moveCalendarSession;
export const copySession = copyCalendarSession;
export const deleteSession = deleteCalendarSession;
export const swapSessions = swapCalendarSessions;
export const fetchCalendar = getCalendar;
export const fetchCalendarWorkouts = listCalendarWorkouts;

