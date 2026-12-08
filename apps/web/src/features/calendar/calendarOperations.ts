import type {
  CalendarSession,
  PatchSessionPayload,
  ScheduleSessionPayload,
  SessionMutationResponse,
} from "./calendarApi";

export type CalendarMutationKind = "move" | "copy" | "swap";

export interface CalendarDropOptions {
  source: CalendarSession;
  targetDate: string;
  copy: boolean;
  targetSession?: CalendarSession;
  moveSession: (
    id: string,
    scheduledDate: string,
  ) => Promise<SessionMutationResponse>;
  copySession: (
    payload: ScheduleSessionPayload,
  ) => Promise<SessionMutationResponse>;
  swapSessions: (
    source: CalendarSession,
    target: CalendarSession,
  ) => Promise<SessionMutationResponse[]>;
  invalidate?: () => void | Promise<void>;
  refresh: () => void | Promise<void>;
}

export interface CalendarPatchOperation {
  (
    id: string,
    payload: PatchSessionPayload,
  ): Promise<SessionMutationResponse>;
}

export async function executeCalendarDrop(
  options: CalendarDropOptions,
): Promise<CalendarMutationKind> {
  try {
    if (options.copy) {
      await options.copySession({
        workout_id: options.source.workout_id,
        scheduled_date: options.targetDate,
        replace_existing: options.targetSession !== undefined,
      });
      return "copy";
    }
    if (options.targetSession) {
      await options.swapSessions(options.source, options.targetSession);
      return "swap";
    }
    await options.moveSession(options.source.id, options.targetDate);
    return "move";
  } finally {
    if (options.invalidate) {
      await Promise.resolve(options.invalidate()).catch(() => undefined);
    }
    await Promise.resolve(options.refresh()).catch(() => undefined);
  }
}

export async function moveCalendarSessionWithRefresh(
  source: CalendarSession,
  targetDate: string,
  move: (
    id: string,
    scheduledDate: string,
  ) => Promise<SessionMutationResponse>,
  refresh: () => void | Promise<void>,
): Promise<SessionMutationResponse> {
  try {
    return await move(source.id, targetDate);
  } finally {
    await Promise.resolve(refresh()).catch(() => undefined);
  }
}

