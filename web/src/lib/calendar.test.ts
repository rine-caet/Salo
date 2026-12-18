import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  agendaCounts,
  agendaRows,
  consistencyLevel,
  consistencyLine,
  dayCounter,
  dayLabel,
  dayShortLabel,
  fullDateLabel,
  fullMonthLabel,
  heatIndexAt,
  heatmapColumns,
  lastIndexOnOrBefore,
  levelStep,
  localDay,
  localMonth,
  mergeMonth,
  monthBase,
  monthGrid,
  monthLabel,
  needsRefetch,
  pendingDays,
  preferLocal,
  readIsCurrent,
  tileLabel,
  workoutDot,
  workoutLine,
} from './calendar.ts';
import { addDays, isDueWithHistory, recordRule } from './recurrence.ts';
import type { TaskDto } from './types.ts';
import type { MonthBase } from './calendar.ts';
import type { PlanDayResponse, PlanMonthDay, WorkoutStatus } from './types/quests.ts';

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
    has_journal: false,
    water_ml: 0,
    food_entries: 0,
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

test('month_keeps_archived_counts', () => {
  // The server's month also counts archived dailies, which the local copy never holds: x9 on the
  // 10th, and y9 today (ticked today, then archived, so its never-due row starts tomorrow).
  const water = task({
    id: 'd2',
    kind: 'daily',
    recurrence: { type: 'daily' },
    recurrence_history: [{ effective_from: '2026-12-01', value: { type: 'daily' } }],
  });
  const tasks = [stretch, water, urgentTodo];
  // Snapshot completions leave archived dailies out; a copy from before a reload may hold them.
  const before = { '2026-12-10': ['d1', 'x9'], '2026-12-14': ['d1'] };
  const server = [
    day('2026-12-10', { daily_due_count: 3, daily_completed_count: 2, level: 3 }),
    day('2026-12-15', { todo_due_count: 1, urgent_count: 1 }),
    day(TODAY, { daily_due_count: 3, daily_completed_count: 1, level: 1 }),
  ];
  const dailies = (days: PlanMonthDay[], date: string) => {
    const d = find(days, date);
    return [d.daily_due_count, d.daily_completed_count];
  };
  // Recorded while the server's month was current.
  const base = monthBase(2026, 12, tasks, before, TODAY, server);

  // An unrelated tick today is pending: the 10th keeps the server's counts; today, the ticked
  // date, shows the local count plus the server's archived share (y9, due and done).
  const after = { ...before, [TODAY]: ['d2'] };
  const local = localMonth(2026, 12, tasks, after, TODAY);
  const pending = pendingDays(base, 2026, 12, tasks, after);
  assert.deepEqual([pending?.dates, pending?.from], [[TODAY], null]);
  const merged = mergeMonth(server, local, true, pending);
  assert.deepEqual(dailies(merged, '2026-12-10'), [3, 2]);
  assert.deepEqual(dailies(local, TODAY), [2, 1]);
  assert.deepEqual(dailies(merged, TODAY), [3, 2]);
  // To-dos have no archived share, so their counts are local on every date.
  assert.equal(find(merged, '2026-12-15').todo_due_count, 1);
  assert.equal(find(merged, '2026-12-15').urgent_count, 1);

  // Offline: the base comes back from the cache (a JSON copy) and both still hold.
  const saved = JSON.parse(JSON.stringify(base)) as MonthBase;
  const offline = mergeMonth(server, local, true, pendingDays(saved, 2026, 12, tasks, after));
  assert.deepEqual(dailies(offline, '2026-12-10'), [3, 2]);
  assert.deepEqual(dailies(offline, TODAY), [3, 2]);

  // A tick on the 10th itself: local there, with x9 added back (the agenda keeps its locked row).
  // A reload that drops x9's completion does not make the 10th changed.
  const past = { ...after, '2026-12-10': ['d1', 'd2'] };
  const pastPending = pendingDays(base, 2026, 12, tasks, past);
  assert.deepEqual(pastPending?.dates, ['2026-12-10', TODAY]);
  const pastLocal = localMonth(2026, 12, tasks, past, TODAY);
  assert.deepEqual(dailies(mergeMonth(server, pastLocal, true, pastPending), '2026-12-10'), [3, 3]);
  const reloadedDone = { ...before, '2026-12-10': ['d1'] };
  assert.deepEqual(pendingDays(base, 2026, 12, tasks, reloadedDone)?.dates, []);

  // Deleting (archiving) d2 changes dates from the base's day on; the 10th keeps the server's
  // counts. Today d2 drops (it was not ticked today) and y9 stays.
  const deleted = [stretch, urgentTodo];
  const del = pendingDays(base, 2026, 12, deleted, before);
  assert.deepEqual([del?.dates, del?.from], [[], TODAY]);
  const delMerged = mergeMonth(server, localMonth(2026, 12, deleted, before, TODAY), true, del);
  assert.deepEqual(dailies(delMerged, '2026-12-10'), [3, 2]);
  assert.deepEqual(dailies(delMerged, TODAY), [2, 1]);

  // A rule change counts from the base's day on; a reloaded copy of the same rules does not.
  const weekly = recordRule(water.recurrence_history, TODAY, { type: 'weekly', weekday: 1 });
  const edited = [stretch, { ...water, recurrence_history: weekly }, urgentTodo];
  assert.equal(pendingDays(base, 2026, 12, edited, before)?.from, TODAY);
  const reloaded = tasks.map((t) => JSON.parse(JSON.stringify(t)) as TaskDto);
  const same = pendingDays(base, 2026, 12, reloaded, before);
  assert.deepEqual([same?.dates, same?.from], [[], null]);

  // No base (the month was never current here): every date's counts are local, as before.
  assert.equal(pendingDays(undefined, 2026, 12, tasks, after), null);
  assert.deepEqual(dailies(mergeMonth(server, local, true, null), '2026-12-10'), [2, 1]);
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

test('level_class', () => {
  assert.equal(levelStep(null), 'empty');
  assert.equal(levelStep(0), 'zero');
  assert.equal(levelStep(1), 1);
  assert.equal(levelStep(3), 3);
  assert.equal(levelStep(4), 4);
});

test('calendar_labels', () => {
  assert.equal(dayLabel('2026-12-17'), 'Thu 17 Dec');
  assert.equal(dayLabel('2027-01-03'), 'Sun 3 Jan');
  assert.equal(dayShortLabel('2026-12-17'), 'Thu 17');
  assert.equal(fullDateLabel('2026-12-08'), 'Tuesday 8 December 2026');
  assert.equal(monthLabel(2026, 12), 'Dec 2026');
  assert.equal(fullMonthLabel(2027, 1), 'January 2027');
  assert.equal(agendaCounts(1, 2), '1 daily · 2 to-dos');
  assert.equal(agendaCounts(0, 1), '0 dailies · 1 to-do');
});

test('tile_label', () => {
  assert.equal(tileLabel('2026-12-17', undefined), 'Thursday 17 December 2026');
  assert.equal(
    tileLabel(
      '2026-12-17',
      day('2026-12-17', {
        daily_due_count: 2,
        daily_completed_count: 1,
        todo_due_count: 1,
        urgent_count: 1,
        workout_status: 'scheduled',
      }),
    ),
    'Thursday 17 December 2026, 1 of 3 done, 1 urgent, workout scheduled',
  );
  assert.equal(
    tileLabel('2026-12-14', day('2026-12-14', { workout_status: 'in_progress' })),
    'Monday 14 December 2026, workout in progress',
  );
});

function dayResponse(
  status: WorkoutStatus | null,
  over: { plan?: string | null; session?: string | null; date?: string } = {},
): PlanDayResponse {
  const date = over.date ?? TODAY;
  const routine = over.plan === undefined ? 'Push' : over.plan;
  return {
    date,
    todos_due: [],
    dailies_due: [],
    undated_todos: [],
    water_ml: 0,
    habit_logs_count: 0,
    workout: {
      plan: {
        date,
        source: 'schedule',
        kind: routine ? 'routine' : 'none',
        routine_id: routine ? 'r1' : null,
        routine_name: routine,
        swapped_with_date: null,
        clash: false,
      },
      status: 'none',
      session: over.session ? { id: 's1', status: 'done', routine_name: over.session } : null,
    },
    workout_status: status,
  };
}

test('workout_line', () => {
  assert.deepEqual(workoutLine(null, TODAY), { text: '—', tone: 'quiet', check: false });
  assert.deepEqual(workoutLine(dayResponse('done', { session: 'Legs' }), TODAY), {
    text: 'Legs · done',
    tone: 'done',
    check: true,
  });
  assert.deepEqual(workoutLine(dayResponse('scheduled'), TODAY), {
    text: 'Push',
    tone: 'scheduled',
    check: false,
  });
  assert.equal(workoutLine(dayResponse('in_progress', { session: 'Push' }), TODAY).tone, 'now');
  assert.deepEqual(
    workoutLine(dayResponse('in_progress', { session: 'Push', date: '2026-12-20' }), TODAY),
    { text: 'Push · in progress', tone: 'quiet', check: false },
  );
  assert.deepEqual(workoutLine(dayResponse('missed'), TODAY), {
    text: 'Push · missed',
    tone: 'quiet',
    check: false,
  });
  assert.equal(workoutLine(dayResponse('rest', { plan: null }), TODAY).text, 'Rest day');
  assert.equal(workoutLine(dayResponse(null, { plan: null }), TODAY).text, 'Nothing planned');
  assert.equal(workoutLine(dayResponse('done', { plan: null, session: '' }), TODAY).text, 'Workout · done');
});

test('consistency_line', () => {
  assert.equal(
    consistencyLine({ date: '2026-12-08', scheduled: 4, completed: 3, level: 3 }),
    'Tue 8 Dec · 3 of 4 done',
  );
  assert.equal(
    consistencyLine({ date: '2026-12-08', scheduled: 0, completed: 0, level: null }),
    'Tue 8 Dec · Nothing scheduled',
  );
  // An unplanned session counts as done but not scheduled: the server's level uses the larger.
  assert.equal(
    consistencyLine({ date: '2026-12-08', scheduled: 1, completed: 2, level: 4 }),
    'Tue 8 Dec · 2 of 2 done',
  );
});

test('heat_index_at', () => {
  // 12 columns (weeks) x 7 rows (Mon..Sun) on a 240 x 140 grid: 20px per cell.
  assert.equal(heatIndexAt(0, 0, 240, 140, 12, 7), 0);
  assert.equal(heatIndexAt(25, 45, 240, 140, 12, 7), 9);
  assert.equal(heatIndexAt(239, 139, 240, 140, 12, 7), 83);
  assert.equal(heatIndexAt(-5, 300, 240, 140, 12, 7), 6);
  assert.equal(heatIndexAt(10, 10, 0, 0, 12, 7), -1);

  const days = Array.from({ length: 14 }, (_, i) => ({ date: addDays('2026-12-07', i) }));
  assert.equal(lastIndexOnOrBefore(days, '2026-12-17'), 10);
  assert.equal(lastIndexOnOrBefore(days, '2026-12-30'), 13);
  assert.equal(lastIndexOnOrBefore(days, '2026-12-01'), -1);
});

// Task 1 carry. Owner decision 2: a daily ticked today and then archived keeps today's square
// (1,1), because its never-due row starts tomorrow. Unticking it afterwards would leave a missed
// (1,0) square that tick, untick, archive never produces, so archiving would punish today. The
// rule: an archived daily (the server lists one on the days before its never-due row) is locked in
// the agenda, with no tick and no edit, and keeps the done state the server reports.
test('agenda_locks_archived_dailies', () => {
  const archived = task({
    id: 'd9',
    kind: 'daily',
    archived: true,
    completed_on_date: true,
    due_on_date: true,
    recurrence: { type: 'daily' },
    recurrence_history: [{ effective_from: '2026-12-01', value: { type: 'daily' } }],
    created_at: '2026-12-05T08:00:00Z',
  });
  const live = task({ id: 'd1', kind: 'daily', due_on_date: true, recurrence: { type: 'daily' } });
  const done = task({ id: 't1', due_date: TODAY, completed: true, completed_on_date: true });
  const urgent = task({ id: 't2', due_date: TODAY, priority: 'urgent' });
  const server = { dailies_due: [archived, live], todos_due: [done, urgent] };

  const rows = agendaRows(server, { dailies: [], todos: [] }, false);
  assert.deepEqual(
    rows.dailies.map((r) => [r.task.id, r.done, r.locked]),
    [
      ['d9', true, true],
      ['d1', false, false],
    ],
  );
  // To-dos: open before done, urgent first, as in the Quests list.
  assert.deepEqual(
    rows.todos.map((r) => [r.task.id, r.done, r.locked]),
    [
      ['t2', false, false],
      ['t1', true, false],
    ],
  );

  // While local changes are newer, the rows come from the snapshot, with a daily done when it is
  // in that date's completions. The snapshot has no archived dailies, so the server's locked rows
  // stay, in the same newest-first place, and a local copy of the same daily wins (restored).
  const local = localDay(TODAY, [stretch], { [TODAY]: ['d1'] });
  const loc = agendaRows(server, local, true);
  assert.deepEqual(
    loc.dailies.map((r) => [r.task.id, r.done, r.locked]),
    [
      ['d9', true, true],
      ['d1', true, false],
    ],
  );
  const restored = localDay(TODAY, [stretch, { ...archived, archived: false }], {});
  assert.deepEqual(
    agendaRows(server, restored, true).dailies.map((r) => [r.task.id, r.locked]),
    [
      ['d9', false],
      ['d1', false],
    ],
  );
  // No server data at all (offline, no cache): local.
  assert.deepEqual(
    agendaRows(null, local, false).dailies.map((r) => r.task.id),
    ['d1'],
  );
});

// Task 2 carry. A write that lands while a sync is in flight can have its `queuedCount` replaced
// by that sync's stale count of 0. Refetching when the count reaches 0 could then fetch before the
// op is flushed and treat the reply as current. Reads refetch on the sync-end signal instead, and
// a reply counts as current only when the outbox itself is empty and no sync ran meanwhile.
test('refetch_on_sync_end', () => {
  const seen = { key: 'cal_month_2026-12', sync: 3, refresh: 0, day: '2026-12-16' };
  // The first read and a new key always fetch, even with changes queued.
  assert.equal(needsRefetch(null, seen, true), true);
  assert.equal(needsRefetch(seen, { ...seen, key: 'cal_month_2027-01' }, true), true);
  // Nothing new: no fetch, whatever `queuedCount` says.
  assert.equal(needsRefetch(seen, seen, false), false);
  // A sync that pushed changes has ended, or pull-to-refresh ran: fetch once nothing is pending.
  assert.equal(needsRefetch(seen, { ...seen, sync: 4 }, false), true);
  assert.equal(needsRefetch(seen, { ...seen, sync: 4 }, true), false);
  assert.equal(needsRefetch(seen, { ...seen, refresh: 1 }, false), true);

  const ok = { fresh: true, queued: 0, syncing: false, syncAtFetch: 4, syncNow: 4 };
  assert.equal(readIsCurrent(ok), true);
  assert.equal(readIsCurrent({ ...ok, fresh: false }), false);
  // The stale-count race: the outbox still holds the op although `queuedCount` read 0.
  assert.equal(readIsCurrent({ ...ok, queued: 1 }), false);
  assert.equal(readIsCurrent({ ...ok, syncing: true }), false);
  assert.equal(readIsCurrent({ ...ok, syncNow: 5 }), false);
  // A reply that is not current keeps the local copy on screen until the next sync-end refetch.
  assert.equal(preferLocal(0, readIsCurrent({ ...ok, queued: 1 }) ? 7 : null, 7), true);
  assert.equal(preferLocal(0, readIsCurrent(ok) ? 7 : null, 7), false);
});

// Final review I1: a read made before midnight carries yesterday's `today` (due flags, the
// heatmap's end). The next day refetches it once nothing is pending, as a finished sync does.
test('refetch_on_day_change', () => {
  const seen = { key: 'consistency_12', sync: 3, refresh: 0, day: '2026-12-16' };
  assert.equal(needsRefetch(seen, { ...seen, day: '2026-12-17' }, false), true);
  assert.equal(needsRefetch(seen, { ...seen, day: '2026-12-17' }, true), false);
  assert.equal(needsRefetch(seen, { ...seen }, false), false);
});
