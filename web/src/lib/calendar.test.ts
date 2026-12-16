import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  consistencyLevel,
  dayCounter,
  heatmapColumns,
  localDay,
  localMonth,
  mergeMonth,
  monthGrid,
  preferLocal,
  workoutDot,
} from './calendar.ts';
import { addDays, isDueWithHistory, recordRule } from './recurrence.ts';
import type { TaskDto } from './types.ts';
import type { PlanMonthDay } from './types/quests.ts';

const TODAY = '2026-12-16';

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

function day(date: string, over: Partial<PlanMonthDay> = {}): PlanMonthDay {
  return {
    date,
    todo_due_count: 0,
    todo_completed_count: 0,
    daily_due_count: 0,
    daily_completed_count: 0,
    urgent_or_important_count: 0,
    tag_colors: [],
    urgent_count: 0,
    workout_status: null,
    level: null,
    ...over,
  };
}

const stretch = task({
  id: 'd1',
  kind: 'daily',
  recurrence: { type: 'daily' },
  recurrence_history: [{ effective_from: '2026-12-01', value: { type: 'daily' } }],
});
const urgentTodo = task({ id: 'u1', due_date: '2026-12-15', priority: 'urgent' });
const completions = { '2026-12-14': ['d1'] };

function find(days: PlanMonthDay[], date: string): PlanMonthDay {
  const d = days.find((x) => x.date === date);
  assert.ok(d, `missing ${date}`);
  return d;
}

test('consistency_level', () => {
  assert.equal(consistencyLevel(0, 0), null);
  assert.equal(consistencyLevel(3, 0), 0);
  assert.equal(consistencyLevel(3, 1), 1);
  assert.equal(consistencyLevel(3, 2), 2);
  assert.equal(consistencyLevel(4, 3), 3);
  assert.equal(consistencyLevel(3, 3), 4);
  assert.equal(consistencyLevel(1, 2), 4);
  // salo-core's own cases.
  assert.equal(consistencyLevel(2, 2), 4);
  assert.equal(consistencyLevel(0, 1), 4);
});

test('month_grid', () => {
  const dec = monthGrid(2026, 12);
  assert.equal(dec[0], null);
  assert.equal(dec[1], '2026-12-01');
  assert.equal(dec.length, 32);

  const feb = monthGrid(2027, 2);
  assert.equal(feb[0], '2027-02-01');
  assert.equal(feb.length, 28);

  const mar = monthGrid(2026, 3);
  assert.deepEqual(mar.slice(0, 7), [null, null, null, null, null, null, '2026-03-01']);
});

test('heatmap_columns', () => {
  const days = Array.from({ length: 84 }, (_, i) => ({ date: addDays('2026-09-28', i) }));
  const cols = heatmapColumns(days);
  assert.equal(cols.length, 12);
  assert.ok(cols.every((c) => c.length === 7));
  assert.equal(cols[0][0].date, '2026-09-28');
  assert.equal(cols[11][6].date, '2026-12-20');
});

test('local_month_counts', () => {
  const days = localMonth(2026, 12, [stretch, urgentTodo], completions, TODAY);
  assert.equal(days.length, 31);

  const d14 = find(days, '2026-12-14');
  assert.equal(d14.daily_due_count, 1);
  assert.equal(d14.daily_completed_count, 1);
  assert.equal(d14.level, 4);

  const d15 = find(days, '2026-12-15');
  assert.equal(d15.urgent_count, 1);
  assert.equal(d15.todo_due_count, 1);
  assert.equal(d15.level, 0);

  const d20 = find(days, '2026-12-20');
  assert.equal(d20.level, null);
  assert.equal(d20.workout_status, null);
  assert.equal(d20.urgent_or_important_count, 0);
  assert.deepEqual(d20.tag_colors, []);
});

test('local_month_respects_history', () => {
  const changed = {
    ...stretch,
    recurrence_history: recordRule(stretch.recurrence_history, '2026-12-10', {
      type: 'weekdays',
      days: [1],
    }),
  };
  const days = localMonth(2026, 12, [changed], {}, TODAY);
  assert.equal(find(days, '2026-12-09').daily_due_count, 1);
  assert.equal(find(days, '2026-12-16').daily_due_count, 0);
});

test('local_day', () => {
  const { dailies, todos } = localDay('2026-12-14', [stretch, urgentTodo], completions);
  assert.deepEqual(dailies.map((t) => t.id), ['d1']);
  assert.equal(dailies[0].completed_on_date, true);
  assert.deepEqual(todos, []);
  assert.deepEqual(
    localDay('2026-12-15', [stretch, urgentTodo], completions).todos.map((t) => t.id),
    ['u1'],
  );
});

test('merge_month', () => {
  const server = [
    day('2026-12-14', { daily_due_count: 3, daily_completed_count: 0, workout_status: 'done', level: 3 }),
  ];
  const local = [
    day('2026-12-14', {
      daily_due_count: 1,
      daily_completed_count: 1,
      todo_due_count: 2,
      todo_completed_count: 1,
      urgent_count: 1,
      level: 4,
    }),
  ];
  const merged = mergeMonth(server, local, true);
  assert.equal(merged[0].daily_due_count, 1);
  assert.equal(merged[0].daily_completed_count, 1);
  assert.equal(merged[0].todo_due_count, 2);
  assert.equal(merged[0].todo_completed_count, 1);
  assert.equal(merged[0].urgent_count, 1);
  assert.equal(merged[0].workout_status, 'done');
  assert.equal(merged[0].level, 3);

  assert.deepEqual(mergeMonth(server, local, false), server);
  assert.deepEqual(mergeMonth(null, local, false), local);
});

test('prefer_local', () => {
  assert.equal(preferLocal(1, 5, 5), true);
  assert.equal(preferLocal(0, 4, 5), true);
  assert.equal(preferLocal(0, 5, 5), false);
  assert.equal(preferLocal(0, null, 5), true);
});

test('workout_dot', () => {
  assert.equal(workoutDot('scheduled'), 'workout');
  assert.equal(workoutDot('in_progress'), 'workout');
  assert.equal(workoutDot('done'), 'workout-done');
  assert.equal(workoutDot('missed'), 'workout-missed');
  assert.equal(workoutDot('rest'), null);
  assert.equal(workoutDot(null), null);
});

test('day_counter', () => {
  assert.equal(dayCounter(day('2026-12-14')), null);
  assert.deepEqual(
    dayCounter(
      day('2026-12-14', {
        daily_due_count: 2,
        daily_completed_count: 1,
        todo_due_count: 1,
        todo_completed_count: 1,
      }),
    ),
    { done: 2, total: 4 },
  );
});

// A 0.1.x-shaped daily that missed normalisation has no `recurrence_history`: the helpers treat
// it as having no rule (never due, as the server does before a daily's first row) instead of throwing.
test('missing_history_is_no_rule', () => {
  const { recurrence_history: _dropped, ...rest } = stretch;
  const legacy = rest as TaskDto;
  const days = localMonth(2026, 12, [legacy], completions, TODAY);
  assert.equal(find(days, '2026-12-14').daily_due_count, 0);
  assert.deepEqual(localDay('2026-12-14', [legacy], completions).dailies, []);
  assert.equal(isDueWithHistory(legacy.recurrence_history, '2026-12-14'), false);
  assert.deepEqual(recordRule(legacy.recurrence_history, TODAY, { type: 'daily' }), [
    { effective_from: TODAY, value: { type: 'daily' } },
  ]);
});
