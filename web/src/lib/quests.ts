// Pure quest helpers: sync-op payloads, the local score/tick rules shown until the next snapshot,
// due labels and ordering. No DOM; the quests store applies these and queues the ops.

import {
  addDays,
  compareText,
  daysBetween,
  isDueWithHistory,
  ruleFromEditor,
  sameSchedule,
  weekdayOf,
} from './recurrence.ts';
import type { RepeatEditor } from './recurrence.ts';
import type { HabitDto, HabitPolarity, QuestsSnapshotResponse, TagDto, TaskDto } from './types.ts';
import type { QuestKind, ResetFrequency, TaskPriority } from './types/quests.ts';

/** The server's default tag colour. Tags render neutral, so it is never shown. */
export const DEFAULT_TAG_COLOR = '#38bdf8';
/** How long a delete can be undone; matches the undo toast. */
export const UNDO_MS = 5000;

const TAG_NAME_MAX_BYTES = 32;
const SHORT_DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const SHORT_MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

export interface HabitInput {
  title: string;
  notes: string;
  polarity: HabitPolarity;
  reset_frequency: ResetFrequency;
  streak_protection: boolean;
  tag_ids: string[];
}

export interface DailyInput {
  title: string;
  notes: string;
  repeat: RepeatEditor;
  streak_protection: boolean;
  tag_ids: string[];
}

export interface TodoInput {
  title: string;
  notes: string;
  due_date: string | null;
  priority: TaskPriority;
  tag_ids: string[];
}

/** A tag name as the server stores it (trimmed, 1..=32 bytes), or `null` when it would be refused. */
export function cleanTagName(raw: string): string | null {
  const name = raw.trim();
  const bytes = new TextEncoder().encode(name).length;
  return bytes >= 1 && bytes <= TAG_NAME_MAX_BYTES ? name : null;
}

/** Fields every payload carries: `notes: null` clears the server's notes. */
function common(id: string, title: string, notes: string, today: string) {
  return { id, title: title.trim(), notes: notes.trim() || null, today };
}

/** `create_habit` and `update_habit`. */
export function habitPayload(id: string, input: HabitInput, today: string): Record<string, unknown> {
  return {
    ...common(id, input.title, input.notes, today),
    polarity: input.polarity,
    reset_frequency: input.reset_frequency,
    streak_protection: input.streak_protection,
    tag_ids: input.tag_ids,
  };
}

/** `create_task` for a daily, or `null` when the repeat is invalid. */
export function dailyCreatePayload(
  id: string,
  input: DailyInput,
  today: string,
): Record<string, unknown> | null {
  const recurrence = ruleFromEditor(input.repeat);
  if (!recurrence) return null;
  return {
    ...common(id, input.title, input.notes, today),
    kind: 'daily',
    recurrence,
    streak_protection: input.streak_protection,
    tag_ids: input.tag_ids,
  };
}

/**
 * `update_task` for a daily, or `null` when the repeat is invalid. `recurrence` is sent only when
 * the schedule changed, so an edit never writes a history row or rewrites a 0.1.x `weekly` rule.
 */
export function dailyUpdatePayload(
  task: TaskDto,
  input: DailyInput,
  today: string,
): Record<string, unknown> | null {
  const recurrence = ruleFromEditor(input.repeat);
  if (!recurrence) return null;
  return {
    ...common(task.id, input.title, input.notes, today),
    streak_protection: input.streak_protection,
    tag_ids: input.tag_ids,
    ...(sameSchedule(recurrence, task.recurrence) ? {} : { recurrence }),
  };
}

/** `create_task` (with `kind`) or `update_task` for a to-do. `due_date: null` clears the date. */
export function todoPayload(
  id: string,
  input: TodoInput,
  today: string,
  create: boolean,
): Record<string, unknown> {
  return {
    ...common(id, input.title, input.notes, today),
    ...(create ? { kind: 'todo' } : {}),
    due_date: input.due_date?.trim() || null,
    priority: input.priority,
    tag_ids: input.tag_ids,
  };
}

/** One `+` or `−` applied locally. The server's numbers replace these at the next snapshot. */
export function habitScoreLocal(h: HabitDto, dir: 'up' | 'down'): HabitDto {
  if (dir === 'up') {
    const success = h.polarity !== 'negative' && h.period_up === 0;
    return {
      ...h,
      positive_count: h.positive_count + 1,
      period_up: h.period_up + 1,
      streak: success ? h.streak + 1 : h.streak,
    };
  }
  const miss =
    (h.polarity === 'negative' && h.period_down === 0) ||
    (h.polarity === 'both' && h.period_up === 0 && h.period_down === 0);
  return {
    ...h,
    negative_count: h.negative_count + 1,
    period_down: h.period_down + 1,
    streak: miss ? (h.streak_protection ? h.streak : 0) : h.streak,
  };
}

/** A daily ticked (`done`) or unticked on `date`. Only today's tick shows on the row and streak. */
export function dailyToggleLocal(t: TaskDto, date: string, today: string, done: boolean): TaskDto {
  if (date !== today) return t;
  return {
    ...t,
    completed_on_date: done,
    streak: Math.max(0, t.streak + (done ? 1 : -1)),
  };
}

export function quickDue(
  pill: 'today' | 'tomorrow' | 'next_week' | 'none',
  today: string,
): string | null {
  switch (pill) {
    case 'today':
      return today;
    case 'tomorrow':
      return addDays(today, 1);
    case 'next_week':
      return addDays(today, 7);
    default:
      return null;
  }
}

export type DueTone = 'none' | 'overdue' | 'today' | 'soon' | 'later';

/** `No date`, `Overdue`, `Today`, `Tomorrow`, a weekday within the week, else `Tue 5 Jan`. */
export function dueLabel(due: string | null, today: string): { text: string; tone: DueTone } {
  if (!due) return { text: 'No date', tone: 'none' };
  const days = daysBetween(today, due);
  if (days === null) return { text: due, tone: 'later' };
  if (days < 0) return { text: 'Overdue', tone: 'overdue' };
  if (days === 0) return { text: 'Today', tone: 'today' };
  if (days === 1) return { text: 'Tomorrow', tone: 'soon' };
  const weekday = SHORT_DAYS[weekdayOf(due)];
  if (days <= 6) return { text: weekday, tone: 'soon' };
  const month = SHORT_MONTHS[Number(due.slice(5, 7)) - 1];
  return { text: `${weekday} ${Number(due.slice(8, 10))} ${month}`, tone: 'later' };
}

/**
 * Open to-dos before completed ones; dated before undated, earliest first; on one date urgent
 * first, then newest first. `today` is part of the contract but does not change the order.
 */
export function sortTodos(todos: TaskDto[], _today: string): TaskDto[] {
  return [...todos].sort(
    (a, b) =>
      Number(a.completed) - Number(b.completed) ||
      Number(a.due_date === null) - Number(b.due_date === null) ||
      compareText(a.due_date ?? '', b.due_date ?? '') ||
      Number(b.priority === 'urgent') - Number(a.priority === 'urgent') ||
      compareText(b.created_at, a.created_at),
  );
}

/** Open to-dos due within `leadDays` that are urgent or carry a remind tag, soonest first. */
export function dueSoon(
  tasks: TaskDto[],
  today: string,
  leadDays: number,
  remindTags: string[],
): TaskDto[] {
  const wanted = new Set(remindTags.map((t) => t.trim().toLowerCase()));
  return tasks
    .filter((t) => {
      if (t.kind !== 'todo' || t.completed || t.archived || !t.due_date) return false;
      const days = daysBetween(today, t.due_date);
      if (days === null || days < 0 || days > leadDays) return false;
      return t.priority === 'urgent' || t.tags.some((tag) => wanted.has(tag.name.toLowerCase()));
    })
    .sort((a, b) => compareText(a.due_date ?? '', b.due_date ?? ''));
}

/** This period's counts by polarity: `+2`, `−1` or `+2 / −1` (U+2212 minus). */
export function habitCounts(h: HabitDto): string {
  const up = `+${h.period_up}`;
  const down = `−${h.period_down}`;
  if (h.polarity === 'positive') return up;
  if (h.polarity === 'negative') return down;
  return `${up} / ${down}`;
}

/** The kind a new quest starts as from the Plan filter: the filtered kind, else a to-do. */
export function newKindForFilter(f: 'all' | 'habits' | 'dailies' | 'todos'): QuestKind {
  if (f === 'habits') return 'habit';
  if (f === 'dailies') return 'daily';
  return 'todo';
}

const TITLE_MAX_BYTES = 200;

/** Whether the server accepts a title: trimmed, 1..=200 UTF-8 bytes (it counts bytes). */
export function titleFits(raw: string): boolean {
  const bytes = new TextEncoder().encode(raw.trim()).length;
  return bytes >= 1 && bytes <= TITLE_MAX_BYTES;
}

/** Whether the server accepts a due date: none, or a real day in 1900..=2200. */
export function dueFits(raw: string | null): boolean {
  const due = raw?.trim() ?? '';
  // `daysBetween` is `null` exactly when a date fails salo-core's `parse_ymd`.
  return due === '' || daysBetween(due, due) !== null;
}

/** A row's tag text: the first two names, then `+n` for the rest. Tags are never coloured. */
export function tagSummary(tags: TagDto[]): string {
  const shown = tags.slice(0, 2).map((t) => t.name).join(', ');
  return tags.length > 2 ? `${shown} +${tags.length - 2}` : shown;
}

type V02HabitField = 'reset_frequency' | 'streak_protection' | 'tags' | 'period_up' | 'period_down';
type V02TaskField = 'priority' | 'streak_protection' | 'streak' | 'recurrence_history';

/** A habit or task as a 0.1.x snapshot cached it: the v0.2 fields may be missing. */
export type CachedHabit = Omit<HabitDto, V02HabitField> & Partial<Pick<HabitDto, V02HabitField>>;
export type CachedTask = Omit<TaskDto, V02TaskField> & Partial<Pick<TaskDto, V02TaskField>>;
export type CachedQuestsSnapshot = Omit<QuestsSnapshotResponse, 'habits' | 'tasks'> & {
  habits: CachedHabit[];
  tasks: CachedTask[];
};

/**
 * Fills the v0.2 quest fields a cached 0.1.x snapshot lacks, the way migration 0004 fills them on
 * the server: a daily's rule takes effect on the UTC date of its `created_at`, and a task tagged
 * "urgent" (any case) is urgent. The server's numbers replace these at the next snapshot.
 */
export function normalizeQuestsSnapshot(snap: CachedQuestsSnapshot): QuestsSnapshotResponse {
  return {
    ...snap,
    habits: snap.habits.map((h) => ({
      ...h,
      reset_frequency: h.reset_frequency ?? 'daily',
      streak_protection: h.streak_protection ?? false,
      tags: h.tags ?? [],
      period_up: h.period_up ?? 0,
      period_down: h.period_down ?? 0,
    })),
    tasks: snap.tasks.map((t) => {
      const taggedUrgent = t.tags.some((tag) => tag.name.toLowerCase() === 'urgent');
      const firstRule =
        t.kind === 'daily' && t.recurrence
          ? [{ effective_from: t.created_at.slice(0, 10), value: t.recurrence }]
          : [];
      return {
        ...t,
        priority: t.priority ?? (taggedUrgent ? 'urgent' : 'normal'),
        streak_protection: t.streak_protection ?? false,
        streak: t.streak ?? 0,
        recurrence_history: t.recurrence_history ?? firstRule,
      };
    }),
  };
}

/**
 * Splits dailies into those due on `day` and those resting, each in its given order. Due-ness
 * comes from the daily's own rule history, so it follows the local day even when the snapshot's
 * `due_on_date` was computed for an earlier one (the app left open overnight).
 */
export function splitDailies(dailies: TaskDto[], day: string): { due: TaskDto[]; resting: TaskDto[] } {
  const due: TaskDto[] = [];
  const resting: TaskDto[] = [];
  for (const t of dailies) (isDueWithHistory(t.recurrence_history ?? [], day) ? due : resting).push(t);
  return { due, resting };
}

/** The quests snapshot for the client's local `today`: the server works out due flags for it. */
export function questsSnapshotPath(today: string): string {
  return `/api/v1/quests/snapshot?today=${encodeURIComponent(today)}`;
}
