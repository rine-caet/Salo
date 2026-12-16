// Plan-tab reads. Each passes the client's local date, so the server counts the same day.
// Writes never come here: they go through the quests store and the sync queue.

import { request } from '../api.ts';
import type { HabitDto, TaskDto } from '../types.ts';
import type {
  ConsistencyResponse,
  PlanDayResponse,
  PlanMonthResponse,
  PlanYearResponse,
} from '../types/quests.ts';

const q = encodeURIComponent;

export const questsApi = {
  calendarMonth: (year: number, month: number, today: string) =>
    request<PlanMonthResponse>(`/api/v1/calendar/${year}/${month}?today=${q(today)}`),

  calendarDay: (date: string, today: string) =>
    request<PlanDayResponse>(`/api/v1/calendar/day/${q(date)}?today=${q(today)}`),

  calendarYear: (year: number, today: string) =>
    request<PlanYearResponse>(`/api/v1/calendar/year/${year}?today=${q(today)}`),

  consistency: (end: string, weeks = 12) =>
    request<ConsistencyResponse>(`/api/v1/consistency?end=${q(end)}&weeks=${weeks}`),

  archivedHabits: async (today: string): Promise<HabitDto[]> =>
    (await request<HabitDto[]>(`/api/v1/habits?include_archived=true&date=${q(today)}`)).filter(
      (h) => h.archived,
    ),

  archivedTasks: async (today: string): Promise<TaskDto[]> =>
    (
      await request<TaskDto[]>(
        `/api/v1/tasks?include_archived=true&include_completed=true&date=${q(today)}`,
      )
    ).filter((t) => t.archived),
};
