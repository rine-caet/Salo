// Workout DTOs. They mirror crates/salo-server/src/routes/{workouts,sessions}.rs exactly; the
// local types at the end are the client's own.
import type { ExerciseEntryDto } from '../types';

/** A value that takes effect on `effective_from` (YYYY-MM-DD) and stays until superseded. */
export interface Dated<T> {
  effective_from: string;
  value: T;
}

export interface RoutineExerciseDto {
  id: string;
  position: number;
  name: string;
  target_sets: number;
  target_reps: number;
  weight_kg: number;
  rest_sec: number;
}

export interface RoutineDto {
  id: string;
  name: string;
  /** At most 5 characters; shown in the week strip. Unique among a user's active routines. */
  short_name: string;
  /** Weekdays in effect on the request's `today`, `0 = Sunday … 6 = Saturday`. */
  weekdays: number[];
  sort_order: number;
  archived: boolean;
  exercises: RoutineExerciseDto[];
  schedule_history: Dated<number[]>[];
  created_at: string;
  updated_at: string;
}

/** `id` is always client-generated. */
export interface RoutineExerciseInput {
  id: string;
  name: string;
  target_sets: number;
  target_reps: number;
  weight_kg: number;
  rest_sec: number;
}

export interface DayPlanDto {
  date: string;
  source: 'override' | 'schedule' | 'none';
  kind: 'routine' | 'rest' | 'none';
  routine_id: string | null;
  routine_name: string | null;
  swapped_with_date: string | null;
  clash: boolean;
}

export interface WorkoutSetDto {
  id: string;
  set_index: number;
  weight_kg: number;
  reps: number;
  logged_at: string;
}

export interface SessionExerciseDto {
  id: string;
  position: number;
  name: string;
  target_sets: number;
  target_reps: number;
  weight_kg: number;
  rest_sec: number;
  source_routine_exercise_id: string | null;
  sets: WorkoutSetDto[];
}

export type SessionStatus = 'not_started' | 'in_progress' | 'done' | 'rest';

export interface SessionDto {
  id: string;
  date: string;
  routine_id: string | null;
  routine_name: string;
  status: SessionStatus;
  started_at: string | null;
  completed_at: string | null;
  exercises: SessionExerciseDto[];
}

export type DayStatus = 'scheduled' | 'in_progress' | 'done' | 'rest' | 'none';

export interface WorkoutDayResponse {
  plan: DayPlanDto;
  status: DayStatus;
  session: SessionDto | null;
  preview: SessionExerciseDto[];
}

export interface SessionExerciseInput {
  id: string;
  source_routine_exercise_id: string | null;
  name: string;
  target_sets: number;
  target_reps: number;
  weight_kg: number;
  rest_sec: number;
}

export interface WeightChangeDto {
  routine_exercise_id: string;
  name: string;
  old_kg: number;
  new_kg: number;
}

export interface SessionSummaryDto {
  id: string;
  date: string;
  routine_name: string;
  status: SessionStatus;
  set_count: number;
  volume_kg: number;
}

export interface WorkoutHistoryResponse {
  sessions: SessionSummaryDto[];
  cardio: ExerciseEntryDto[];
}

// --- Local types -------------------------------------------------------------

/** A per-date override as the client knows it (the server's `workout_day_overrides` row). */
export interface LocalOverride {
  kind: 'routine' | 'rest';
  routine_id: string | null;
  swapped_with_date: string | null;
}

export type OverrideChoice =
  | { kind: 'routine'; routine_id: string }
  | { kind: 'rest' }
  | { kind: 'swap'; other: string }
  | { kind: 'reset' };

/** The workout members of `SyncOperation` in routes/sync.rs (fields flattened beside `op`). */
export type WorkoutSyncOp =
  | 'create_routine'
  | 'update_routine'
  | 'delete_routine'
  | 'reorder_routines'
  | 'set_day_override'
  | 'swap_days'
  | 'reset_day_override'
  | 'start_session'
  | 'complete_session'
  | 'reopen_session'
  | 'delete_session'
  | 'save_routine_weights'
  | 'add_session_exercise'
  | 'update_session_exercise'
  | 'delete_session_exercise'
  | 'log_set'
  | 'update_set'
  | 'delete_set';

export interface QueuedOp {
  op: WorkoutSyncOp;
  payload: Record<string, unknown>;
}
