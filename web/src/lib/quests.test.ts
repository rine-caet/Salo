import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  cleanTagName,
  dailyCreatePayload,
  dailyToggleLocal,
  dailyUpdatePayload,
  dueFits,
  dueLabel,
  dueSoon,
  habitCounts,
  habitPayload,
  habitScoreLocal,
  newKindForFilter,
  normalizeQuestsSnapshot,
  questsSnapshotPath,
  quickDue,
  sortTodos,
  splitDailies,
  tagSummary,
  titleFits,
  todoPayload,
  type CachedQuestsSnapshot,
  type DailyInput,
  type HabitInput,
  type TodoInput,
} from './quests.ts';
import { localMonth } from './calendar.ts';
import { editorFromRule, recordRule } from './recurrence.ts';
import type { HabitDto, HeroProfileDto, TagDto, TaskDto } from './types.ts';

const TODAY = '2026-12-16';

function habit(over: Partial<HabitDto> = {}): HabitDto {
  return {
    id: 'h1',
    title: 'Read',
    notes: null,
    polarity: 'positive',
    positive_count: 0,
    negative_count: 0,
    streak: 0,
    archived: false,
    created_at: '2026-12-01T08:00:00Z',
    updated_at: '2026-12-01T08:00:00Z',
    reset_frequency: 'daily',
    streak_protection: false,
    tags: [],
    period_up: 0,
    period_down: 0,
    ...over,
  };
}

function task(over: Partial<TaskDto> = {}): TaskDto {
  return {
    id: 't1',
    kind: 'todo',
    title: 'Task',
    notes: null,
    due_date: null,
    recurrence: null,
    completed: false,
    completed_on_date: false,
    due_on_date: false,
    completed_at: null,
    archived: false,
    tags: [],
    created_at: '2026-12-01T08:00:00Z',
    updated_at: '2026-12-01T08:00:00Z',
    priority: 'normal',
    streak_protection: false,
    streak: 0,
    recurrence_history: [],
    ...over,
  };
}

function tag(name: string): TagDto {
  return { id: `tag-${name}`, name, color_hex: '#38bdf8', created_at: '2026-12-01T08:00:00Z' };
}

test('payloads_carry_today', () => {
  const hi: HabitInput = {
    title: '  Read ',
    notes: '',
    polarity: 'positive',
    reset_frequency: 'daily',
    streak_protection: false,
    tag_ids: [],
  };
  const hp = habitPayload('h1', hi, TODAY);
  assert.equal(hp.id, 'h1');
  assert.equal(hp.today, TODAY);
  assert.equal(hp.title, 'Read');
  assert.equal(hp.notes, null);

  const ti: TodoInput = { title: '  Read ', notes: '', due_date: null, priority: 'normal', tag_ids: [] };
  const tp = todoPayload('t1', ti, TODAY, true);
  assert.equal(tp.id, 't1');
  assert.equal(tp.today, TODAY);
  assert.equal(tp.title, 'Read');
  assert.equal(tp.notes, null);
  assert.equal(tp.kind, 'todo');
  assert.equal('kind' in todoPayload('t1', ti, TODAY, false), false);
});

test('daily_update_omits_unchanged_rule', () => {
  const t = task({ kind: 'daily', recurrence: { type: 'weekly', weekday: 2 } });
  const input: DailyInput = {
    title: 'Stretch',
    notes: '',
    repeat: editorFromRule(t.recurrence, TODAY),
    streak_protection: false,
    tag_ids: [],
  };
  const same = dailyUpdatePayload(t, input, TODAY);
  assert.ok(same);
  assert.equal('recurrence' in same, false);
  assert.equal(same.today, TODAY);

  const changed = dailyUpdatePayload(t, { ...input, repeat: { ...input.repeat, days: [2, 4] } }, TODAY);
  assert.ok(changed);
  assert.deepEqual(changed.recurrence, { type: 'weekdays', days: [2, 4] });
});

test('daily_payload_rejects_invalid_repeat', () => {
  const input: DailyInput = {
    title: 'Stretch',
    notes: '',
    repeat: { ...editorFromRule(null, TODAY), mode: 'weekly', days: [] },
    streak_protection: false,
    tag_ids: [],
  };
  assert.equal(dailyCreatePayload('d1', input, TODAY), null);
  assert.equal(
    dailyUpdatePayload(task({ kind: 'daily', recurrence: { type: 'daily' } }), input, TODAY),
    null,
  );
});

test('habit_score_local', () => {
  const pos = habit({ polarity: 'positive', period_up: 0, streak: 4, positive_count: 7 });
  const once = habitScoreLocal(pos, 'up');
  assert.equal(once.period_up, 1);
  assert.equal(once.streak, 5);
  assert.equal(once.positive_count, 8);
  assert.equal(habitScoreLocal(once, 'up').streak, 5);

  const neg = habit({ polarity: 'negative', streak: 3, period_down: 0 });
  assert.equal(habitScoreLocal(neg, 'down').streak, 0);
  assert.equal(habitScoreLocal({ ...neg, streak_protection: true }, 'down').streak, 3);

  const both = habit({ polarity: 'both', streak: 2, period_up: 1 });
  assert.equal(habitScoreLocal(both, 'down').streak, 2);
});

test('daily_toggle_local', () => {
  const t = task({ kind: 'daily', recurrence: { type: 'daily' }, streak: 2 });
  const ticked = dailyToggleLocal(t, TODAY, TODAY, true);
  assert.equal(ticked.streak, 3);
  assert.equal(ticked.completed_on_date, true);
  const unticked = dailyToggleLocal(ticked, TODAY, TODAY, false);
  assert.equal(unticked.streak, 2);
  assert.equal(unticked.completed_on_date, false);

  assert.equal(dailyToggleLocal(t, '2026-12-15', TODAY, true).streak, 2);

  const zero = task({ kind: 'daily', streak: 0, completed_on_date: true });
  assert.equal(dailyToggleLocal(zero, TODAY, TODAY, false).streak, 0);
});

test('quick_due', () => {
  assert.equal(quickDue('today', '2026-12-31'), '2026-12-31');
  assert.equal(quickDue('tomorrow', '2026-12-31'), '2027-01-01');
  assert.equal(quickDue('next_week', '2026-12-31'), '2027-01-07');
  assert.equal(quickDue('none', '2026-12-31'), null);
});

test('due_label', () => {
  assert.deepEqual(dueLabel(null, TODAY), { text: 'No date', tone: 'none' });
  assert.deepEqual(dueLabel('2026-12-15', TODAY), { text: 'Overdue', tone: 'overdue' });
  assert.deepEqual(dueLabel('2026-12-16', TODAY), { text: 'Today', tone: 'today' });
  assert.deepEqual(dueLabel('2026-12-17', TODAY), { text: 'Tomorrow', tone: 'soon' });
  assert.deepEqual(dueLabel('2026-12-19', TODAY), { text: 'Sat', tone: 'soon' });
  assert.deepEqual(dueLabel('2027-01-05', TODAY), { text: 'Tue 5 Jan', tone: 'later' });
});

test('sort_todos', () => {
  const input = [
    task({ id: 'completed', due_date: '2026-12-01', completed: true }),
    task({ id: 'undated' }),
    task({ id: '20-normal', due_date: '2026-12-20' }),
    task({ id: '20-urgent', due_date: '2026-12-20', priority: 'urgent' }),
    task({ id: '10-overdue', due_date: '2026-12-10' }),
  ];
  assert.deepEqual(
    sortTodos(input, TODAY).map((t) => t.id),
    ['10-overdue', '20-urgent', '20-normal', 'undated', 'completed'],
  );
  // Same date and priority: newest first.
  const older = task({ id: 'older', due_date: '2026-12-20', created_at: '2026-12-01T08:00:00Z' });
  const newer = task({ id: 'newer', due_date: '2026-12-20', created_at: '2026-12-05T08:00:00Z' });
  assert.deepEqual(
    sortTodos([older, newer], TODAY).map((t) => t.id),
    ['newer', 'older'],
  );
});

test('due_soon', () => {
  const important = tag('Important');
  const tasks = [
    task({ id: 'urgent-18', due_date: '2026-12-18', priority: 'urgent' }),
    task({ id: 'tagged-16', due_date: '2026-12-16', tags: [important] }),
    task({ id: 'completed', due_date: '2026-12-17', priority: 'urgent', completed: true }),
    task({ id: 'archived', due_date: '2026-12-17', priority: 'urgent', archived: true }),
    task({ id: 'too-far', due_date: '2026-12-30', priority: 'urgent' }),
    task({ id: 'overdue', due_date: '2026-12-10', priority: 'urgent' }),
    task({ id: 'plain', due_date: '2026-12-17' }),
  ];
  assert.deepEqual(
    dueSoon(tasks, TODAY, 7, ['important']).map((t) => t.id),
    ['tagged-16', 'urgent-18'],
  );
});

test('habit_counts', () => {
  assert.equal(habitCounts(habit({ polarity: 'positive', period_up: 2 })), '+2');
  assert.equal(habitCounts(habit({ polarity: 'negative', period_down: 1 })), '−1');
  assert.equal(habitCounts(habit({ polarity: 'both', period_up: 2, period_down: 1 })), '+2 / −1');
});

test('clean_tag_name', () => {
  assert.equal(cleanTagName('  x '), 'x');
  assert.equal(cleanTagName(''), null);
  assert.equal(cleanTagName('   '), null);
  assert.equal(cleanTagName('a'.repeat(32)), 'a'.repeat(32));
  assert.equal(cleanTagName('a'.repeat(33)), null);
});

test('filter_kind', () => {
  assert.equal(newKindForFilter('habits'), 'habit');
  assert.equal(newKindForFilter('dailies'), 'daily');
  assert.equal(newKindForFilter('todos'), 'todo');
  assert.equal(newKindForFilter('all'), 'todo');
});

test('title_fits', () => {
  assert.equal(titleFits('Read'), true);
  assert.equal(titleFits(''), false);
  assert.equal(titleFits('   '), false);
  // The server trims, then counts UTF-8 bytes (1..=200).
  assert.equal(titleFits(`  ${'a'.repeat(200)}  `), true);
  assert.equal(titleFits('a'.repeat(201)), false);
  assert.equal(titleFits('é'.repeat(100)), true);
  assert.equal(titleFits('é'.repeat(101)), false);
});

test('due_fits', () => {
  assert.equal(dueFits(''), true);
  assert.equal(dueFits(null), true);
  assert.equal(dueFits('2026-12-16'), true);
  assert.equal(dueFits('2028-02-29'), true);
  // The server takes only real days in 1900..=2200; anything else is a 400 the sync would drop.
  assert.equal(dueFits('0026-12-16'), false);
  assert.equal(dueFits('2201-01-01'), false);
  assert.equal(dueFits('2027-02-29'), false);
  assert.equal(dueFits('2026-1-5'), false);
});

test('tag_summary', () => {
  const t = (name: string): TagDto => ({ id: name, name, color_hex: '#000000', created_at: '' });
  assert.equal(tagSummary([]), '');
  assert.equal(tagSummary([t('health')]), 'health');
  assert.equal(tagSummary([t('health'), t('focus')]), 'health, focus');
  assert.equal(tagSummary([t('health'), t('focus'), t('home'), t('work')]), 'health, focus +2');
});

// The 0.1.x server's snapshot (fields as before migration 0004), as an existing install still has
// it cached on its first 0.2.0 launch: habits lack reset_frequency, streak_protection, tags and
// period counts; tasks lack priority, streak_protection, streak and recurrence_history.
test('legacy_snapshot_normalised', () => {
  const urgentTag: TagDto = {
    id: 'tag-urgent',
    name: 'Urgent',
    color_hex: '#f43f5e',
    created_at: '2026-11-01T08:00:00+00:00',
  };
  const legacy: CachedQuestsSnapshot = {
    tags: [urgentTag],
    habits: [
      {
        id: 'h1',
        title: 'Read',
        notes: null,
        polarity: 'both',
        positive_count: 3,
        negative_count: 1,
        streak: 2,
        archived: false,
        created_at: '2026-11-20T08:00:00+00:00',
        updated_at: '2026-12-10T08:00:00+00:00',
      },
    ],
    tasks: [
      {
        id: 'd1',
        kind: 'daily',
        title: 'Stretch',
        notes: null,
        due_date: null,
        recurrence: { type: 'weekdays', days: [1, 3, 5] },
        completed: false,
        completed_on_date: false,
        due_on_date: false,
        completed_at: null,
        archived: false,
        tags: [],
        created_at: '2026-12-03T09:00:00+00:00',
        updated_at: '2026-12-03T09:00:00+00:00',
      },
      {
        id: 't1',
        kind: 'todo',
        title: 'Call the bank',
        notes: null,
        due_date: '2026-12-15',
        recurrence: null,
        completed: false,
        completed_on_date: false,
        due_on_date: false,
        completed_at: null,
        archived: false,
        tags: [urgentTag],
        created_at: '2026-12-01T08:00:00+00:00',
        updated_at: '2026-12-01T08:00:00+00:00',
      },
    ],
    daily_completions: { '2026-12-14': ['d1'] },
    hero: {} as HeroProfileDto, // not read by the quest helpers
    shop_catalog: [],
    upcoming_reminders: [],
  };

  const snap = normalizeQuestsSnapshot(legacy);
  const [h] = snap.habits;
  assert.equal(h.reset_frequency, 'daily');
  assert.equal(h.streak_protection, false);
  assert.deepEqual(h.tags, []);
  assert.equal(h.streak, 2);
  assert.equal(habitCounts(h), '+0 / \u22120');

  // Migration 0004: a daily's rule takes effect on its creation date (UTC date of created_at),
  // and a task tagged "urgent" in any case becomes priority urgent.
  const [daily, todo] = snap.tasks;
  assert.deepEqual(daily.recurrence_history, [
    { effective_from: '2026-12-03', value: { type: 'weekdays', days: [1, 3, 5] } },
  ]);
  assert.equal(daily.priority, 'normal');
  assert.equal(daily.streak, 0);
  assert.equal(daily.streak_protection, false);
  assert.equal(todo.priority, 'urgent');
  assert.deepEqual(todo.recurrence_history, []);

  const days = localMonth(2026, 12, snap.tasks, snap.daily_completions, TODAY);
  const on = (date: string) => days.find((d) => d.date === date);
  assert.equal(on('2026-12-02')?.daily_due_count, 0); // Wednesday, before it existed
  assert.equal(on('2026-12-04')?.daily_due_count, 1); // Friday
  assert.equal(on('2026-12-14')?.daily_completed_count, 1);
  assert.equal(on('2026-12-14')?.level, 4);
  assert.equal(on('2026-12-15')?.urgent_count, 1);

  const next = recordRule(daily.recurrence_history, TODAY, { type: 'daily' });
  assert.deepEqual(
    next.map((r) => r.effective_from),
    ['2026-12-03', TODAY],
  );
});

// Final review I1: the Plan tab can stay open overnight. The due set comes from each daily's own
// rule history for the day asked, never from the snapshot's `due_on_date`, which was computed for
// the day the snapshot was fetched.
test('due_split_follows_the_day_not_the_snapshot', () => {
  const wed = task({
    id: 'wed',
    kind: 'daily',
    recurrence: { type: 'weekly', weekday: 3 },
    recurrence_history: recordRule([], '2026-12-01', { type: 'weekly', weekday: 3 }),
    due_on_date: true, // fetched on Wednesday 16th
  });
  const thu = task({
    id: 'thu',
    kind: 'daily',
    recurrence: { type: 'weekly', weekday: 4 },
    recurrence_history: recordRule([], '2026-12-01', { type: 'weekly', weekday: 4 }),
    due_on_date: false,
  });
  const on16 = splitDailies([wed, thu], '2026-12-16');
  assert.deepEqual(on16.due.map((t) => t.id), ['wed']);
  assert.deepEqual(on16.resting.map((t) => t.id), ['thu']);
  // Thursday morning, same snapshot: the split moves with the day.
  const on17 = splitDailies([wed, thu], '2026-12-17');
  assert.deepEqual(on17.due.map((t) => t.id), ['thu']);
  assert.deepEqual(on17.resting.map((t) => t.id), ['wed']);
});

// Final review M3: the snapshot is asked for the client's day (Review Focus 1), so the server
// computes due flags and streaks for the user's local date, not its own.
test('snapshot_request_carries_today', () => {
  assert.equal(questsSnapshotPath('2026-12-17'), '/api/v1/quests/snapshot?today=2026-12-17');
});
