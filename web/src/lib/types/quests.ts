// Plan-tab DTOs: the v0.2 calendar, year, day and consistency reads, and the quest kinds.

import type { CalendarDayResponse, CalendarDaySummaryDto, HabitDto, TaskDto } from '../types.ts';

export type ResetFrequency = HabitDto['reset_frequency'];
export type TaskPriority = TaskDto['priority'];

/** A value that takes effect on `effective_from` (`YYYY-MM-DD`) and stays until superseded. */
export type Dated<T> = { effective_from: string; value: T };

export type WorkoutStatus = 'scheduled' | 'in_progress' | 'done' | 'rest' | 'missed';

/** Subset of the server's `WorkoutDayResponse`; extra fields are ignored. */
export interface CalendarWorkoutDto {
  plan: {
    date: string;
    source: 'override' | 'schedule' | 'none';
    kind: 'routine' | 'rest' | 'none';
    routine_id: string | null;
    routine_name: string | null;
    swapped_with_date: string | null;
    clash: boolean;
  };
  status: 'scheduled' | 'in_progress' | 'done' | 'rest' | 'none';
  session: { id: string; status: string; routine_name: string } | null;
}

export interface PlanMonthDay extends CalendarDaySummaryDto {
  urgent_count: number;
  workout_status: WorkoutStatus | null;
  level: number | null;
  /** The day has a journal entry (server copy; `journalStore.hasEntry` overlays local saves). */
  has_journal: boolean;
  /** Live water that day, in ml (0 in a month built on this device). */
  water_ml: number;
  /** Live food entries that day (0 in a month built on this device). */
  food_entries: number;
}

export interface PlanMonthResponse {
  year: number;
  month: number;
  days: PlanMonthDay[];
  undated_todos: TaskDto[];
}

export interface PlanDayResponse extends CalendarDayResponse {
  workout: CalendarWorkoutDto;
  workout_status: WorkoutStatus | null;
  /** Live water that day, in ml. */
  water_ml: number;
}

export interface PlanYearResponse {
  year: number;
  days: { date: string; level: number | null; workout_status: WorkoutStatus | null }[];
}

export interface ConsistencyDayDto {
  date: string;
  scheduled: number;
  completed: number;
  level: number | null;
}

export interface ConsistencyResponse {
  start: string;
  end: string;
  days: ConsistencyDayDto[];
  summary: {
    active_days: number;
    current_streak: number;
    best_streak: number;
    completion_pct: number;
  };
}

export type QuestKind = 'habit' | 'daily' | 'todo';

export type QuestItem = { kind: 'habit'; habit: HabitDto } | { kind: 'task'; task: TaskDto };
