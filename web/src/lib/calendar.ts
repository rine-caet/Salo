// Pure calendar helpers: the month grid, the offline month/day built from local quests, merging
// it with the server's month, and the consistency level. Mirrors the server's calendar counts.

import { sortTodos } from './quests.ts';
import { compareText, isDueWithHistory, lastDayOfMonth, MON_FIRST, weekdayOf } from './recurrence.ts';
import type { TaskDto } from './types.ts';
import type {
  ConsistencyDayDto,
  PlanDayResponse,
  PlanMonthDay,
  WorkoutStatus,
} from './types/quests.ts';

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
      // Local quests know nothing of the journal; `journalStore.hasEntry` marks it.
      has_journal: false,
      // Nor of water and food: the water store and the diet store know today's.
      water_ml: 0,
      food_entries: 0,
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

/**
 * The local copy a current server month agrees with, recorded on `date`: the month's daily
 * completions and the active dailies' rules, to find later local writes against, and `share`,
 * the daily counts (due, done) the server has beyond the local copy on each date. That share is
 * the archived dailies, which the local copy never holds.
 */
export interface MonthBase {
  date: string;
  completions: Record<string, string[]>;
  dailies: string;
  share: Record<string, [number, number]>;
}

/** Dates whose daily counts local writes changed, every date from `from` on, and the share. */
export interface PendingDays {
  dates: string[];
  from: string | null;
  share: Record<string, [number, number]>;
}

const activeDailies = (tasks: TaskDto[]) => tasks.filter((t) => t.kind === 'daily' && !t.archived);

/** The active dailies and their rule history, in a form that survives a reload of the same data. */
function dailySignature(tasks: TaskDto[]): string {
  return activeDailies(tasks)
    .map((t) => {
      const rows = (t.recurrence_history ?? []).map((r) => {
        const rule = r.value as unknown as Record<string, unknown>;
        return `${r.effective_from}=${JSON.stringify(rule, Object.keys(rule).sort())}`;
      });
      return `${t.id}:${rows.join(',')}`;
    })
    .sort()
    .join(';');
}

export function monthBase(
  year: number,
  month: number,
  tasks: TaskDto[],
  completions: Record<string, string[]>,
  today: string,
  server: PlanMonthDay[],
): MonthBase {
  const kept: Record<string, string[]> = {};
  for (const date of monthDates(year, month)) {
    if (completions[date]?.length) kept[date] = [...completions[date]];
  }
  const local = new Map(localMonth(year, month, tasks, completions, today).map((d) => [d.date, d]));
  const share: Record<string, [number, number]> = {};
  for (const d of server) {
    const l = local.get(d.date);
    if (!l) continue;
    const due = d.daily_due_count - l.daily_due_count;
    const done = d.daily_completed_count - l.daily_completed_count;
    if (due !== 0 || done !== 0) share[d.date] = [due, done];
  }
  return { date: today, completions: kept, dailies: dailySignature(tasks), share };
}

/**
 * What local writes since `base` can have changed in the month's daily counts, as the server
 * applies them: a tick or untick changes its own date; adding, deleting (archiving), restoring
 * or re-ruling a daily changes dates from the base's day on, never earlier ones. Only active
 * dailies are compared, so a reload that drops an archived daily's completions changes nothing.
 * `null` when there is no base: then nothing is known and every date's counts are local.
 */
export function pendingDays(
  base: MonthBase | null | undefined,
  year: number,
  month: number,
  tasks: TaskDto[],
  completions: Record<string, string[]>,
): PendingDays | null {
  if (!base) return null;
  const active = new Set(activeDailies(tasks).map((t) => t.id));
  const ids = (list: string[] | undefined) =>
    (list ?? [])
      .filter((id) => active.has(id))
      .sort()
      .join(',');
  const dates = monthDates(year, month).filter(
    (date) => ids(base.completions[date]) !== ids(completions[date]),
  );
  return {
    dates,
    from: dailySignature(tasks) === base.dailies ? null : base.date,
    share: base.share ?? {},
  };
}

/**
 * The server's month, with local quest counts while local changes are newer. To-do counts are
 * local on every date: both sides leave archived to-dos out, so they differ only by local writes.
 * Daily counts stay the server's, which also count archived dailies on the days before they were
 * archived, except on the dates `pending` names: there they are local plus the base's archived
 * share. With no `pending` (no base), every date's daily counts are local.
 */
export function mergeMonth(
  server: PlanMonthDay[] | null,
  local: PlanMonthDay[],
  preferLocal: boolean,
  pending: PendingDays | null = null,
): PlanMonthDay[] {
  if (!server) return local;
  if (!preferLocal) return server;
  const byDate = new Map(local.map((d) => [d.date, d]));
  const changed = (date: string) =>
    !pending || pending.dates.includes(date) || (pending.from !== null && date >= pending.from);
  return server.map((d) => {
    const l = byDate.get(d.date);
    if (!l) return d;
    let due = d.daily_due_count;
    let done = d.daily_completed_count;
    if (changed(d.date)) {
      const [extraDue, extraDone] = pending?.share[d.date] ?? [0, 0];
      due = Math.max(0, l.daily_due_count + extraDue);
      done = Math.min(due, Math.max(0, l.daily_completed_count + extraDone));
    }
    return {
      ...d,
      todo_due_count: l.todo_due_count,
      todo_completed_count: l.todo_completed_count,
      daily_due_count: due,
      daily_completed_count: done,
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

/** The heatmap and year-view step for a level: `null` is empty (nothing scheduled), 0 is missed. */
export function levelStep(level: number | null): 'empty' | 'zero' | 1 | 2 | 3 | 4 {
  if (level === null) return 'empty';
  if (level <= 0) return 'zero';
  return Math.min(4, Math.round(level)) as 1 | 2 | 3 | 4;
}

// Fixed English names, like `dueLabel`: the app's copy is English and the labels must fit.
const SHORT_DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const DAY_NAMES = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
export const MONTH_SHORT: readonly string[] = [
  'Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec',
];
const MONTH_NAMES = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
];

const dayOfMonth = (iso: string) => Number(iso.slice(8, 10));
const monthOf = (iso: string) => Number(iso.slice(5, 7));

/** `Thu 17 Dec`. */
export function dayLabel(iso: string): string {
  return `${SHORT_DAYS[weekdayOf(iso)]} ${dayOfMonth(iso)} ${MONTH_SHORT[monthOf(iso) - 1]}`;
}

/** `Thu 17`. */
export function dayShortLabel(iso: string): string {
  return `${SHORT_DAYS[weekdayOf(iso)]} ${dayOfMonth(iso)}`;
}

/** `Thursday 17 December 2026`. */
export function fullDateLabel(iso: string): string {
  return `${DAY_NAMES[weekdayOf(iso)]} ${dayOfMonth(iso)} ${MONTH_NAMES[monthOf(iso) - 1]} ${iso.slice(0, 4)}`;
}

/** `Dec 2026` (`month` 1..=12). */
export function monthLabel(year: number, month: number): string {
  return `${MONTH_SHORT[month - 1]} ${year}`;
}

/** `December 2026` (`month` 1..=12). */
export function fullMonthLabel(year: number, month: number): string {
  return `${MONTH_NAMES[month - 1]} ${year}`;
}

/** The day agenda's meta line: `1 daily · 2 to-dos`. */
export function agendaCounts(dailies: number, todos: number): string {
  return `${dailies} ${dailies === 1 ? 'daily' : 'dailies'} · ${todos} ${todos === 1 ? 'to-do' : 'to-dos'}`;
}

const WORKOUT_WORDS: Record<WorkoutStatus, string> = {
  scheduled: 'workout scheduled',
  in_progress: 'workout in progress',
  done: 'workout done',
  missed: 'workout missed',
  rest: 'rest day',
};

/** A month tile's accessible name: the full date, then what the dots and counter show. */
export function tileLabel(iso: string, d: PlanMonthDay | undefined): string {
  const parts = [fullDateLabel(iso)];
  const counter = d ? dayCounter(d) : null;
  if (counter) parts.push(`${counter.done} of ${counter.total} done`);
  if (d && d.urgent_count > 0) parts.push(`${d.urgent_count} urgent`);
  if (d?.workout_status) parts.push(WORKOUT_WORDS[d.workout_status]);
  return parts.join(', ');
}

/** The agenda's workout line: text, its colour role, and whether it carries a check. */
export function workoutLine(
  day: Pick<PlanDayResponse, 'date' | 'workout' | 'workout_status'> | null,
  today: string,
): { text: string; tone: 'done' | 'scheduled' | 'now' | 'quiet'; check: boolean } {
  if (!day) return { text: '—', tone: 'quiet', check: false };
  const routine = day.workout.session?.routine_name || day.workout.plan.routine_name || 'Workout';
  switch (day.workout_status) {
    case 'done':
      return { text: `${routine} · done`, tone: 'done', check: true };
    case 'scheduled':
      return { text: routine, tone: 'scheduled', check: false };
    case 'in_progress':
      return {
        text: `${routine} · in progress`,
        tone: day.date === today ? 'now' : 'quiet',
        check: false,
      };
    case 'missed':
      return { text: `${routine} · missed`, tone: 'quiet', check: false };
    case 'rest':
      return { text: 'Rest day', tone: 'quiet', check: false };
    default:
      return { text: 'Nothing planned', tone: 'quiet', check: false };
  }
}

/** The heatmap's selection line: `Tue 8 Dec · 3 of 4 done`, or `… · Nothing scheduled`. */
export function consistencyLine(d: ConsistencyDayDto): string {
  if (d.level === null) return `${dayLabel(d.date)} · Nothing scheduled`;
  // The same denominator as the level, so an unplanned session never reads "2 of 1".
  return `${dayLabel(d.date)} · ${d.completed} of ${Math.max(d.scheduled, d.completed)} done`;
}

/** Index of the last day on or before `end`, or -1. */
export function lastIndexOnOrBefore(days: { date: string }[], end: string): number {
  for (let i = days.length - 1; i >= 0; i -= 1) if (days[i].date <= end) return i;
  return -1;
}

/**
 * The heatmap cell under a point (`x`, `y` from the grid's top left), counted down each column
 * (week) first, so it indexes the days as `heatmapColumns` lays them out. Clamped to the grid.
 */
export function heatIndexAt(
  x: number,
  y: number,
  width: number,
  height: number,
  cols: number,
  rows: number,
): number {
  if (width <= 0 || height <= 0) return -1;
  const clamp = (v: number, n: number) => Math.min(n - 1, Math.max(0, Math.floor(v)));
  return clamp((x / width) * cols, cols) * rows + clamp((y / height) * rows, rows);
}

export interface AgendaRow {
  task: TaskDto;
  done: boolean;
  /** Read-only: no tick and no edit. */
  locked: boolean;
}

/**
 * A day's dailies and to-dos with their done state for that day: from the server, or from the
 * local copy while local changes are newer (or nothing was fetched). Archived dailies, which the
 * server lists on the days before their never-due row, are locked: archiving keeps the day as it
 * was (owner decision 2), and unticking one could only turn its kept square into a missed one.
 * The local copy never holds archived dailies, so the server's locked rows stay in it.
 */
export function agendaRows(
  server: Pick<PlanDayResponse, 'dailies_due' | 'todos_due'> | null,
  local: { dailies: TaskDto[]; todos: TaskDto[] },
  useLocal: boolean,
): { dailies: AgendaRow[]; todos: AgendaRow[] } {
  let dailies: TaskDto[];
  let todos: TaskDto[];
  if (useLocal || !server) {
    const mine = new Set(local.dailies.map((t) => t.id));
    const kept = (server?.dailies_due ?? []).filter((t) => t.archived && !mine.has(t.id));
    dailies = [...local.dailies, ...kept];
    todos = local.todos;
  } else {
    dailies = server.dailies_due;
    todos = server.todos_due;
  }
  // One order for both sources, so a row keeps its place when the source switches: dailies
  // newest first (the server's order), to-dos as in the Quests list (which ignores `today`).
  const newestFirst = [...dailies].sort((a, b) => compareText(b.created_at, a.created_at));
  return {
    dailies: newestFirst.map((t) => ({ task: t, done: t.completed_on_date, locked: t.archived })),
    todos: sortTodos(todos, '').map((t) => ({ task: t, done: t.completed, locked: t.archived })),
  };
}

/** What a Plan read was fetched for: its cache key and the sync and refresh counters then. */
export interface ReadStamp {
  key: string;
  sync: number;
  refresh: number;
  /** The local date the read was made on: replies depend on it (due flags, the heatmap's end). */
  day: string;
}

/**
 * Whether a Plan read fetches again. A new key always does. Otherwise only the end of a sync that
 * pushed changes, a pull-to-refresh or a new local day does, and only once nothing is queued or
 * syncing: never a `queuedCount` of 0 on its own, which a sync can set while a newer op is still
 * in the outbox.
 */
export function needsRefetch(seen: ReadStamp | null, now: ReadStamp, busy: boolean): boolean {
  if (!seen || seen.key !== now.key) return true;
  return !busy && (seen.sync !== now.sync || seen.refresh !== now.refresh || seen.day !== now.day);
}

/**
 * Whether a reply can stand for the server's view of every local change: it came from the server,
 * the outbox was empty once it arrived, and no sync was running or ended during the fetch.
 */
export function readIsCurrent(r: {
  fresh: boolean;
  queued: number;
  syncing: boolean;
  syncAtFetch: number;
  syncNow: number;
}): boolean {
  return r.fresh && r.queued === 0 && !r.syncing && r.syncAtFetch === r.syncNow;
}
