// Pure calendar helpers: the month grid, the offline month/day built from local quests, merging
// it with the server's month, and the consistency level. Mirrors the server's calendar counts.

import { isDueWithHistory, lastDayOfMonth, MON_FIRST, weekdayOf } from './recurrence.ts';
import type { TaskDto } from './types.ts';
import type { PlanMonthDay, WorkoutStatus } from './types/quests.ts';

/** Heatmap level 0..=4 for a day, or `null` when nothing was scheduled or done (salo-core). */
export function consistencyLevel(scheduled: number, completed: number): number | null {
  if (scheduled === 0 && completed === 0) return null;
  const denom = Math.max(scheduled, completed);
  if (completed === 0) return 0;
  if (3 * completed <= denom) return 1;
  if (3 * completed <= 2 * denom) return 2;
  if (completed < denom) return 3;
  return 4;
}

function isoDate(year: number, month: number, day: number): string {
  return `${String(year).padStart(4, '0')}-${String(month).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}

function monthDates(year: number, month: number): string[] {
  return Array.from({ length: lastDayOfMonth(year, month) }, (_, i) => isoDate(year, month, i + 1));
}

/** Monday-first leading `null`s, then every date of the month (`month` 1..=12). */
export function monthGrid(year: number, month: number): (string | null)[] {
  const dates = monthDates(year, month);
  const lead = MON_FIRST.indexOf(weekdayOf(dates[0]));
  return [...Array<null>(lead).fill(null), ...dates];
}

/** Consecutive days in columns of 7 (Monday..Sunday when the first day is a Monday). */
export function heatmapColumns<T extends { date: string }>(days: T[]): T[][] {
  const cols: T[][] = [];
  for (let i = 0; i < days.length; i += 7) cols.push(days.slice(i, i + 7));
  return cols;
}

/**
 * The month's counts from local quests, for offline use and unsynced changes. The level counts
 * dailies only, up to `today`. Archived dailies are absent (the snapshot leaves them out).
 */
export function localMonth(
  year: number,
  month: number,
  tasks: TaskDto[],
  completions: Record<string, string[]>,
  today: string,
): PlanMonthDay[] {
  const active = tasks.filter((t) => !t.archived);
  return monthDates(year, month).map((date) => {
    const done = completions[date] ?? [];
    let dailyDue = 0;
    let dailyDone = 0;
    let todoDue = 0;
    let todoDone = 0;
    let urgent = 0;
    for (const t of active) {
      if (t.kind === 'daily') {
        if (!isDueWithHistory(t.recurrence_history, date)) continue;
        dailyDue += 1;
        if (done.includes(t.id)) dailyDone += 1;
      } else if (t.due_date === date) {
        if (t.completed) {
          todoDone += 1;
        } else {
          todoDue += 1;
          if (t.priority === 'urgent') urgent += 1;
        }
      }
    }
    return {
      date,
      todo_due_count: todoDue,
      todo_completed_count: todoDone,
      daily_due_count: dailyDue,
      daily_completed_count: dailyDone,
      urgent_or_important_count: 0,
      tag_colors: [],
      urgent_count: urgent,
      workout_status: null,
      level: date <= today ? consistencyLevel(dailyDue, dailyDone) : null,
    };
  });
}

/** The dailies due and to-dos dated on `date`, each with its done state for that date. */
export function localDay(
  date: string,
  tasks: TaskDto[],
  completions: Record<string, string[]>,
): { dailies: TaskDto[]; todos: TaskDto[] } {
  const done = completions[date] ?? [];
  const active = tasks.filter((t) => !t.archived);
  return {
    dailies: active
      .filter((t) => t.kind === 'daily' && isDueWithHistory(t.recurrence_history, date))
      .map((t) => ({ ...t, due_on_date: true, completed_on_date: done.includes(t.id) })),
    todos: active
      .filter((t) => t.kind === 'todo' && t.due_date === date)
      .map((t) => ({ ...t, due_on_date: true, completed_on_date: t.completed })),
  };
}

/** The server's month, with the quest counts taken from `local` while local changes are newer. */
export function mergeMonth(
  server: PlanMonthDay[] | null,
  local: PlanMonthDay[],
  preferLocal: boolean,
): PlanMonthDay[] {
  if (!server) return local;
  if (!preferLocal) return server;
  const byDate = new Map(local.map((d) => [d.date, d]));
  return server.map((d) => {
    const l = byDate.get(d.date);
    if (!l) return d;
    return {
      ...d,
      todo_due_count: l.todo_due_count,
      todo_completed_count: l.todo_completed_count,
      daily_due_count: l.daily_due_count,
      daily_completed_count: l.daily_completed_count,
      urgent_count: l.urgent_count,
    };
  });
}

/** Local quest data wins while ops are queued or the fetch predates the latest local change. */
export function preferLocal(queued: number, fetchedVersion: number | null, version: number): boolean {
  return queued > 0 || fetchedVersion !== version;
}

export function workoutDot(
  status: WorkoutStatus | null,
): 'workout' | 'workout-done' | 'workout-missed' | null {
  switch (status) {
    case 'scheduled':
    case 'in_progress':
      return 'workout';
    case 'done':
      return 'workout-done';
    case 'missed':
      return 'workout-missed';
    default:
      return null;
  }
}

/** Done and total quests on a day tile, or `null` when the day has none. */
export function dayCounter(d: PlanMonthDay): { done: number; total: number } | null {
  const total = d.daily_due_count + d.todo_due_count + d.todo_completed_count;
  if (total === 0) return null;
  return { done: d.daily_completed_count + d.todo_completed_count, total };
}
