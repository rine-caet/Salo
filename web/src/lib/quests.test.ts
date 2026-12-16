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
  quickDue,
  sortTodos,
  tagSummary,
  titleFits,
  todoPayload,
  type DailyInput,
  type HabitInput,
  type TodoInput,
} from './quests.ts';
import { editorFromRule } from './recurrence.ts';
import type { HabitDto, TagDto, TaskDto } from './types.ts';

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
