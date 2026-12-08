import { apiFetch } from "../../lib/api";

export interface WorkoutRecord {
  id: string;
  sport: string;
  name: string;
  description: string;
  category: string;
  spec?: unknown;
  duration_s: number;
  predicted_np?: number | null;
  predicted_if?: number | null;
  predicted_tss?: number | null;
  version?: number;
  archived?: boolean;
  created_by?: string;
  created_at?: string;
  updated_at?: string;
}

interface WorkoutMutationResponse {
  workout: WorkoutRecord;
}

export async function listWorkouts(): Promise<WorkoutRecord[]> {
  const response = await apiFetch<{ workouts: WorkoutRecord[] }>(
    "/api/workouts",
  );
  return Array.isArray(response.workouts) ? response.workouts : [];
}

export async function createWorkout(spec: unknown): Promise<WorkoutRecord> {
  const response = await apiFetch<WorkoutMutationResponse>(
    "/api/workouts",
    { method: "POST", body: spec },
  );
  return response.workout;
}

export async function updateWorkout(
  id: string,
  spec: unknown,
): Promise<WorkoutRecord> {
  const response = await apiFetch<WorkoutMutationResponse>(
    `/api/workouts/${encodeURIComponent(id)}`,
    { method: "PUT", body: spec },
  );
  return response.workout;
}

export async function archiveWorkout(id: string): Promise<void> {
  await apiFetch<{ ok: boolean }>(
    `/api/workouts/${encodeURIComponent(id)}`,
    { method: "DELETE" },
  );
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export async function duplicateWorkoutRecord(
  record: WorkoutRecord,
  copyName: string,
): Promise<WorkoutRecord> {
  const spec = isRecord(record.spec)
    ? { ...record.spec, name: copyName }
    : record.spec;
  return createWorkout(spec);
}
