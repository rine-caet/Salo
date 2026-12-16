// Offline-first quest writes. Each write changes `salo` at once, then queues one sync op and
// saves the local snapshot. Components never call `api.*` to write. Reads fall back to their
// last cached copy when the server cannot be reached.

import { untrack } from 'svelte';
import { needsRefetch, readIsCurrent } from '../calendar.ts';
import type { ReadStamp } from '../calendar.ts';
import { currentDay, onDayChange } from '../currentDay.svelte.ts';
import {
  applyLocalHpDamage,
  applyLocalReward,
  DAILY_COINS,
  DAILY_XP,
  HABIT_COINS,
  HABIT_XP,
  NEGATIVE_HP_DAMAGE,
  TODO_COINS,
  TODO_XP,
} from '../localRpg.ts';
import { getKvCache, getQueueCount, saveKvCache } from '../offline.ts';
import type { SyncOpType } from '../offline.ts';
import { createPendingDeletes } from '../pendingDeletes.ts';
import {
  cleanTagName,
  dailyCreatePayload,
  dailyToggleLocal,
  dailyUpdatePayload,
  DEFAULT_TAG_COLOR,
  habitPayload,
  habitScoreLocal,
  todoPayload,
} from '../quests.ts';
import type { DailyInput, HabitInput, TodoInput } from '../quests.ts';
import { compareText, isDueWithHistory, recordRule, ruleFromEditor } from '../recurrence.ts';
import { salo } from '../state.svelte.ts';
import type { HabitDto, TagDto, TaskDto } from '../types.ts';
import type { QuestItem } from '../types/quests.ts';
import { todayIsoDate } from '../units.ts';
import { planUi } from './planUi.svelte.ts';

/** "Delete forever" ops still inside their undo window. */
const pendingDeletes = createPendingDeletes();

// Nothing of the last user's Plan tab survives a sign-out or account switch: no open sheet, no
// filters, and no delete still waiting to be queued into the next session.
salo.onUserReset(() => {
  pendingDeletes.cancelAll();
  planUi.reset();
});

// A new local day: the snapshot's due flags, streaks and completions are reloaded for it.
onDayChange(() => {
  if (salo.user) void salo.loadQuestsSnapshot();
});

/**
 * Queues one op through `salo.commitMutation`, which writes the outbox, then sets the true
 * `queuedCount` and schedules a sync. The outbox write is async while a write's `bumpQuests()` is
 * not, so the count rises first: a view that refetches once nothing is queued waits for this op
 * to sync instead of fetching ahead of it. If the outbox write fails, the true count is read back
 * (or the bump undone), so the count never stays one too high.
 */
function commit(op: SyncOpType, payload: Record<string, unknown>): void {
  salo.queuedCount += 1;
  void salo.commitMutation(op, payload).catch(async () => {
    salo.queuedCount = await getQueueCount().catch(() => Math.max(0, salo.queuedCount - 1));
  });
}

/** Ends every write: views and reminders see the change, then the local copy is saved. */
function settle(): void {
  salo.bumpQuests();
  void salo.persistQuestsSnapshotLocal();
}

function nowIso(): string {
  return new Date().toISOString();
}

function tagsFor(ids: string[]): TagDto[] {
  return salo.tags.filter((t) => ids.includes(t.id));
}

function replaceTask(id: string, change: (t: TaskDto) => TaskDto): void {
  salo.tasks = salo.tasks.map((t) => (t.id === id ? change(t) : t));
}

/** Puts `item` back where the server's newest-first order puts it among its `peers`. */
function reinsert<T extends { id: string; created_at: string }>(
  list: T[],
  item: T,
  peer: (x: T) => boolean,
): T[] {
  const rest = list.filter((x) => x.id !== item.id);
  const at = rest.findIndex((x) => peer(x) && compareText(x.created_at, item.created_at) < 0);
  return at < 0 ? [...rest, item] : [...rest.slice(0, at), item, ...rest.slice(at)];
}

function itemId(item: QuestItem): string {
  return item.kind === 'habit' ? item.habit.id : item.task.id;
}

function createTag(name: string): TagDto | null {
  const clean = cleanTagName(name);
  if (!clean) return null;
  const existing = salo.tags.find((t) => t.name.toLowerCase() === clean.toLowerCase());
  if (existing) return existing;
  const tag: TagDto = {
    id: crypto.randomUUID(),
    name: clean,
    color_hex: DEFAULT_TAG_COLOR,
    created_at: nowIso(),
  };
  salo.tags = [...salo.tags, tag].sort((a, b) => compareText(a.name, b.name));
  commit('create_tag', { id: tag.id, name: tag.name, color_hex: tag.color_hex });
  settle();
  return tag;
}

function createHabit(input: HabitInput): HabitDto {
  const id = crypto.randomUUID();
  const payload = habitPayload(id, input, todayIsoDate());
  const now = nowIso();
  const habit: HabitDto = {
    id,
    title: input.title.trim(),
    notes: input.notes.trim() || null,
    polarity: input.polarity,
    positive_count: 0,
    negative_count: 0,
    streak: 0,
    archived: false,
    created_at: now,
    updated_at: now,
    reset_frequency: input.reset_frequency,
    streak_protection: input.streak_protection,
    tags: tagsFor(input.tag_ids),
    period_up: 0,
    period_down: 0,
  };
  salo.habits = [habit, ...salo.habits];
  commit('create_habit', payload);
  settle();
  return habit;
}

function updateHabit(habit: HabitDto, input: HabitInput): void {
  const payload = habitPayload(habit.id, input, todayIsoDate());
  const now = nowIso();
  salo.habits = salo.habits.map((h) =>
    h.id === habit.id
      ? {
          ...h,
          title: input.title.trim(),
          notes: input.notes.trim() || null,
          polarity: input.polarity,
          reset_frequency: input.reset_frequency,
          streak_protection: input.streak_protection,
          tags: tagsFor(input.tag_ids),
          updated_at: now,
        }
      : h,
  );
  commit('update_habit', payload);
  settle();
}

function scoreHabit(habit: HabitDto, dir: 'up' | 'down'): void {
  // The server refuses `−` on a positive habit and `+` on a negative one, and sync drops a refused op.
  if ((dir === 'down' && habit.polarity === 'positive') || (dir === 'up' && habit.polarity === 'negative')) {
    return;
  }
  const now = nowIso();
  salo.habits = salo.habits.map((h) =>
    h.id === habit.id ? { ...habitScoreLocal(h, dir), updated_at: now } : h,
  );
  if (salo.heroProfile) {
    salo.applyRpgDelta(
      dir === 'up'
        ? applyLocalReward(salo.heroProfile, HABIT_XP, HABIT_COINS)
        : applyLocalHpDamage(salo.heroProfile, NEGATIVE_HP_DAMAGE),
    );
  }
  commit('score_habit', {
    id: habit.id,
    direction: dir,
    date: todayIsoDate(),
    client_log_id: crypto.randomUUID(),
  });
  settle();
}

function createDaily(input: DailyInput): TaskDto | null {
  const today = todayIsoDate();
  const id = crypto.randomUUID();
  const payload = dailyCreatePayload(id, input, today);
  const rule = ruleFromEditor(input.repeat);
  if (!payload || !rule) return null;
  const history = recordRule([], today, rule);
  const now = nowIso();
  const task: TaskDto = {
    id,
    kind: 'daily',
    title: input.title.trim(),
    notes: input.notes.trim() || null,
    due_date: null,
    recurrence: rule,
    completed: false,
    completed_on_date: false,
    due_on_date: isDueWithHistory(history, today),
    completed_at: null,
    archived: false,
    tags: tagsFor(input.tag_ids),
    created_at: now,
    updated_at: now,
    priority: 'normal',
    streak_protection: input.streak_protection,
    streak: 0,
    recurrence_history: history,
  };
  salo.tasks = [task, ...salo.tasks];
  commit('create_task', payload);
  settle();
  return task;
}

function updateDaily(task: TaskDto, input: DailyInput): boolean {
  const today = todayIsoDate();
  const payload = dailyUpdatePayload(task, input, today);
  const rule = ruleFromEditor(input.repeat);
  if (!payload || !rule) return false;
  const ruleChanged = 'recurrence' in payload;
  const now = nowIso();
  replaceTask(task.id, (t) => {
    const past = t.recurrence_history ?? []; // a cached 0.1.x task may lack it
    const history = ruleChanged ? recordRule(past, today, rule) : past;
    return {
      ...t,
      title: input.title.trim(),
      notes: input.notes.trim() || null,
      recurrence: ruleChanged ? rule : t.recurrence,
      recurrence_history: history,
      due_on_date: isDueWithHistory(history, today),
      streak_protection: input.streak_protection,
      tags: tagsFor(input.tag_ids),
      updated_at: now,
    };
  });
  commit('update_task', payload);
  settle();
  return true;
}

function createTodo(input: TodoInput): TaskDto {
  const today = todayIsoDate();
  const id = crypto.randomUUID();
  const due = input.due_date?.trim() || null;
  const payload = todoPayload(id, { ...input, due_date: due }, today, true);
  const now = nowIso();
  const task: TaskDto = {
    id,
    kind: 'todo',
    title: input.title.trim(),
    notes: input.notes.trim() || null,
    due_date: due,
    recurrence: null,
    completed: false,
    completed_on_date: false,
    due_on_date: due === today,
    completed_at: null,
    archived: false,
    tags: tagsFor(input.tag_ids),
    created_at: now,
    updated_at: now,
    priority: input.priority,
    streak_protection: false,
    streak: 0,
    recurrence_history: [],
  };
  salo.tasks = [task, ...salo.tasks];
  commit('create_task', payload);
  settle();
  return task;
}

function updateTodo(task: TaskDto, input: TodoInput): void {
  const today = todayIsoDate();
  const due = input.due_date?.trim() || null;
  const payload = todoPayload(task.id, { ...input, due_date: due }, today, false);
  const now = nowIso();
  replaceTask(task.id, (t) => ({
    ...t,
    title: input.title.trim(),
    notes: input.notes.trim() || null,
    due_date: due,
    due_on_date: due === today,
    priority: input.priority,
    tags: tagsFor(input.tag_ids),
    updated_at: now,
  }));
  commit('update_task', payload);
  settle();
}

function setTodoDate(task: TaskDto, date: string | null): void {
  const today = todayIsoDate();
  const now = nowIso();
  replaceTask(task.id, (t) => ({ ...t, due_date: date, due_on_date: date === today, updated_at: now }));
  commit('update_task', { id: task.id, due_date: date, today });
  settle();
}

/** Ticks or unticks: a daily on `date`, a to-do outright (pass today). Untick takes the reward back. */
function toggleTask(task: TaskDto, date: string): void {
  const today = todayIsoDate();
  const current = salo.tasks.find((t) => t.id === task.id) ?? task;
  const isDaily = current.kind === 'daily';
  const doneOn = salo.dailyCompletions[date] ?? [];
  const done = isDaily ? !doneOn.includes(current.id) : !current.completed;

  if (isDaily) {
    salo.dailyCompletions = {
      ...salo.dailyCompletions,
      [date]: done ? [...doneOn, current.id] : doneOn.filter((id) => id !== current.id),
    };
    replaceTask(current.id, (t) => dailyToggleLocal(t, date, today, done));
  } else {
    const now = nowIso();
    replaceTask(current.id, (t) => ({
      ...t,
      completed: done,
      completed_on_date: done,
      completed_at: done ? now : null,
      updated_at: now,
    }));
  }

  if (salo.heroProfile) {
    const sign = done ? 1 : -1;
    const xp = isDaily ? DAILY_XP : TODO_XP;
    const coins = isDaily ? DAILY_COINS : TODO_COINS;
    salo.applyRpgDelta(applyLocalReward(salo.heroProfile, sign * xp, sign * coins));
  }
  commit('toggle_task', { id: current.id, date, completed: done });
  settle();
}

/** Delete archives (owner decision 4), to-dos included, so Undo loses nothing. */
function archive(item: QuestItem): void {
  const today = todayIsoDate();
  if (item.kind === 'habit') {
    salo.habits = salo.habits.filter((h) => h.id !== item.habit.id);
    commit('update_habit', { id: item.habit.id, archived: true, today });
  } else {
    salo.tasks = salo.tasks.filter((t) => t.id !== item.task.id);
    commit('update_task', { id: item.task.id, archived: true, today });
  }
  salo.toast('Moved to archive', {
    undo: () => {
      restore(item);
    },
  });
  settle();
}

/**
 * Unarchives. A daily's rule applies again from today, as on the server: any later row (the
 * never-due row the archive wrote for tomorrow when the daily was ticked today) is dropped.
 */
function restore(item: QuestItem): void {
  const today = todayIsoDate();
  // Restored inside a "Delete forever" undo window: the delete is called off.
  pendingDeletes.cancel(itemId(item));
  if (item.kind === 'habit') {
    salo.habits = reinsert(salo.habits, { ...item.habit, archived: false }, () => true);
    commit('update_habit', { id: item.habit.id, archived: false, today });
  } else {
    const t = item.task;
    let restored: TaskDto = { ...t, archived: false };
    if (t.kind === 'daily' && t.recurrence) {
      const history = recordRule(t.recurrence_history ?? [], today, t.recurrence);
      restored = {
        ...restored,
        recurrence_history: history,
        due_on_date: isDueWithHistory(history, today),
        completed_on_date: (salo.dailyCompletions[today] ?? []).includes(t.id),
      };
    }
    salo.tasks = reinsert(salo.tasks, restored, (x) => x.kind === t.kind);
    commit('update_task', { id: t.id, archived: false, today });
  }
  settle();
}

/**
 * Hard delete after the undo window. If the app closes inside it, the item stays archived. Undo,
 * a Restore of the same item, or a sign-out inside the window calls the delete off.
 */
function deleteForever(item: QuestItem, onUndo: () => void): void {
  const op: SyncOpType = item.kind === 'habit' ? 'delete_habit' : 'delete_task';
  const id = itemId(item);
  pendingDeletes.schedule(id, () => commit(op, { id }));
  salo.toast('Deleted forever', {
    undo: () => {
      pendingDeletes.cancel(id);
      onUndo();
    },
  });
}

/**
 * A server read that is cached on success and served from the cache when it fails. A reply that
 * lands after sign-out is neither cached nor returned: the next account must not see it.
 */
async function readThrough<T>(
  key: string,
  fetcher: () => Promise<T>,
): Promise<{ data: T | null; fresh: boolean }> {
  const live = salo.captureSession();
  let data: T;
  try {
    data = await fetcher();
  } catch {
    const cached = await getKvCache<T>(key).catch(() => undefined);
    return { data: live() ? (cached ?? null) : null, fresh: false };
  }
  if (!live()) return { data: null, fresh: false };
  await saveKvCache(key, data).catch(() => undefined);
  if (!live()) return { data: null, fresh: false };
  return { data, fresh: true };
}

/** A Plan read's latest result: `data` belongs to `key`, and `version` is set only while current. */
export class LiveRead<T> {
  key = $state<string | null>(null);
  data = $state.raw<T | null>(null);
  /** `questsVersion` when the fetch began, if the reply is current (`readIsCurrent`); else `null`. */
  version = $state<number | null>(null);
}

/**
 * A Plan read that follows `source` (call during component init). Each new key shows its cached
 * copy at once, then the server's reply through `readThrough`. The same key is fetched again only
 * after a sync that pushed changes, a pull-to-refresh or a new local day, once nothing is pending
 * (`needsRefetch`). `source` returning `null` pauses the read. Replies that land after sign-out
 * are dropped.
 */
export function liveRead<T>(
  source: () => { key: string; fetch: () => Promise<T> } | null,
): LiveRead<T> {
  const read = new LiveRead<T>();
  let seen: ReadStamp | null = null;
  let seq = 0;

  $effect(() => {
    const src = source();
    if (!src) {
      seen = null;
      return;
    }
    const stamp: ReadStamp = {
      key: src.key,
      sync: salo.syncVersion,
      refresh: salo.refreshVersion,
      day: currentDay.value,
    };
    if (!needsRefetch(seen, stamp, salo.queuedCount > 0 || salo.syncing)) return;
    seen = stamp;
    const mine = ++seq;
    const version = untrack(() => salo.questsVersion);
    const live = salo.captureSession();
    let replied = false;

    if (untrack(() => read.key) !== src.key) {
      void getKvCache<T>(src.key)
        .then((cached) => {
          if (mine !== seq || replied || cached === undefined || !live()) return;
          read.key = src.key;
          read.data = cached;
          read.version = null;
        })
        .catch(() => undefined);
    }

    void readThrough(src.key, src.fetch).then(async ({ data, fresh }) => {
      const queued = fresh ? await getQueueCount().catch(() => 1) : 0;
      // A reply from a session that has ended belongs to the last user.
      if (mine !== seq || !live()) return;
      replied = true;
      const current = readIsCurrent({
        fresh,
        queued,
        syncing: salo.syncing,
        syncAtFetch: stamp.sync,
        syncNow: salo.syncVersion,
      });
      read.key = src.key;
      read.data = data;
      read.version = current ? version : null;
    });
  });

  return read;
}

export const quests = {
  createTag,
  createHabit,
  updateHabit,
  scoreHabit,
  createDaily,
  updateDaily,
  createTodo,
  updateTodo,
  setTodoDate,
  toggleTask,
  archive,
  restore,
  deleteForever,
  readThrough,
};
