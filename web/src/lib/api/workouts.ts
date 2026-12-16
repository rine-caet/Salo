// Workout reads. Every workout write is a queued sync op (stores/workouts.svelte.ts).
import { request } from '../api';
import type { RoutineDto, WorkoutDayResponse, WorkoutHistoryResponse } from '../types/workouts';

export const workoutsApi = {
  getDay: (date: string) =>
    request<WorkoutDayResponse>(`/api/v1/workouts/day/${encodeURIComponent(date)}`),

  listRoutines: (today: string) =>
    request<RoutineDto[]>(`/api/v1/workouts/routines?today=${encodeURIComponent(today)}`),

  getHistory: (q: { from?: string; to?: string; today: string }) => {
    const qs = new URLSearchParams();
    if (q.from) qs.set('from', q.from);
    if (q.to) qs.set('to', q.to);
    qs.set('today', q.today);
    return request<WorkoutHistoryResponse>(`/api/v1/workouts/history?${qs.toString()}`);
  },
};
