import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  addExercise,
  createRoutine,
  deleteRoutineOp,
  deleteSession,
  deleteSet,
  logSet,
  markDone,
  overrideOps,
  refreshCachedDay,
  removeExercise,
  reopen,
  reorderRoutines,
  replanDay,
  restoreSet,
  saveWeights,
  startSession,
  swapLocalOverrides,
  updateExercise,
  updateRoutine,
  updateSet,
} from './workoutLocal.ts';
import { resolvePlanLocal } from './workout.ts';
import type {
  DayPlanDto,
  LocalOverride,
  RoutineDto,
  SessionExerciseDto,
  SessionExerciseInput,
  WorkoutDayResponse,
} from './types/workouts.ts';

const NOW = '2026-12-15T08:00:00.000Z';

function counter() {
  let n = 0;
  return () => `id${++n}`;
}

function previewRow(id: string, name: string, weight_kg: number, position: number): SessionExerciseDto {
  return {
    id,
    position,
    name,
    target_sets: 3,
    target_reps: 5,
    weight_kg,
    rest_sec: 120,
    source_routine_exercise_id: id,
    sets: [],
  };
}

function plan(over: Partial<DayPlanDto> = {}): DayPlanDto {
  return {
    date: '2026-12-15',
    source: 'schedule',
    kind: 'routine',
    routine_id: 'r1',
    routine_name: 'Pull Day',
    swapped_with_date: null,
    clash: false,
    ...over,
  };
}

function scheduledDay(): WorkoutDayResponse {
  return {
    plan: plan(),
    status: 'scheduled',
    session: null,
    preview: [previewRow('rx-dl', 'Deadlift', 100, 0), previewRow('rx-row', 'Barbell row', 60, 1)],
  };
}

function emptyDay(): WorkoutDayResponse {
  return {
    plan: plan({ source: 'none', kind: 'none', routine_id: null, routine_name: null }),
    status: 'none',
    session: null,
    preview: [],
  };
}

function routine(id: string, sort_order: number, history: { effective_from: string; value: number[] }[]): RoutineDto {
  return {
    id,
    name: `Routine ${id}`,
    short_name: 'Routi',
    weekdays: history.at(-1)?.value ?? [],
    sort_order,
    archived: false,
    exercises: [
      { id: 'rx-dl', position: 0, name: 'Deadlift', target_sets: 3, target_reps: 5, weight_kg: 100, rest_sec: 120 },
    ],
    schedule_history: history,
    created_at: '2026-12-01T08:00:00Z',
    updated_at: '2026-12-01T08:00:00Z',
  };
}

const ops = (c: { ops: { op: string }[] }) => c.ops.map((o) => o.op);

test('log_set_on_preview_starts_session_first', () => {
  const day = scheduledDay();
  const res = logSet(day, 0, 100, 5, counter(), NOW);
  assert.deepEqual(ops(res), ['start_session', 'log_set']);

  const [start, log] = res.ops;
  const startPayload = start.payload as { id: string; date: string; routine_id: string | null; exercises: SessionExerciseInput[] };
  assert.equal(startPayload.routine_id, 'r1');
  assert.equal(startPayload.date, '2026-12-15');
  assert.equal(startPayload.exercises.length, 2);
  assert.equal(startPayload.exercises[0].source_routine_exercise_id, 'rx-dl');
  assert.deepEqual(startPayload.exercises[1], {
    id: startPayload.exercises[1].id,
    source_routine_exercise_id: 'rx-row',
    name: 'Barbell row',
    target_sets: 3,
    target_reps: 5,
    weight_kg: 60,
    rest_sec: 120,
  });
  assert.notEqual(startPayload.exercises[0].id, 'rx-dl');

  assert.deepEqual(log.payload, {
    session_exercise_id: startPayload.exercises[0].id,
    id: res.setId,
    weight_kg: 100,
    reps: 5,
  });

  assert.equal(res.day.status, 'in_progress');
  assert.deepEqual(res.day.preview, []);
  assert.ok(res.day.session);
  assert.equal(res.day.session.id, startPayload.id);
  assert.equal(res.day.session.status, 'in_progress');
  assert.equal(res.day.session.routine_name, 'Pull Day');
  assert.equal(res.day.session.exercises[0].sets.length, 1);
  assert.equal(res.day.session.exercises[0].sets[0].set_index, 0);

  // Pure: the input day is untouched.
  assert.equal(day.session, null);
  assert.equal(day.preview.length, 2);
});

test('log_set_in_session_only_logs', () => {
  const newId = counter();
  const first = logSet(scheduledDay(), 0, 100, 5, newId, NOW);
  const second = logSet(first.day, 0, 102.5, 5, newId, NOW);
  assert.equal(second.ops.length, 1);
  assert.equal(second.ops[0].op, 'log_set');
  assert.equal(second.day.session?.exercises[0].sets.length, 2);
  assert.equal(second.day.session?.exercises[0].sets[1].set_index, 1);
  assert.equal(first.day.session?.exercises[0].sets.length, 1);
});

test('mark_done_unstarted', () => {
  const res = markDone(scheduledDay(), counter(), NOW);
  assert.deepEqual(ops(res), ['start_session', 'complete_session']);
  assert.ok(res.day.session);
  assert.deepEqual(res.ops[1].payload, { id: res.day.session.id });
  assert.equal(res.ops[0].payload.id, res.day.session.id);
  assert.equal(res.day.status, 'done');
  assert.equal(res.day.session.status, 'done');
  assert.equal(res.day.session.completed_at, NOW);
});

test('reopen', () => {
  const done = markDone(scheduledDay(), counter(), NOW).day;
  const res = reopen(done);
  assert.deepEqual(ops(res), ['reopen_session']);
  assert.deepEqual(res.ops[0].payload, { id: done.session?.id });
  assert.equal(res.day.status, 'in_progress');
  assert.equal(res.day.session?.status, 'in_progress');
  assert.equal(res.day.session?.completed_at, null);
});

test('add_exercise_on_empty_day_starts_quick_workout', () => {
  const input = { name: 'Curl', target_sets: 3, target_reps: 12, weight_kg: 12.5, rest_sec: 60 };
  const res = addExercise(emptyDay(), input, counter(), NOW);
  assert.deepEqual(ops(res), ['start_session', 'add_session_exercise']);
  const start = res.ops[0].payload as { routine_id: string | null; exercises: unknown[] };
  assert.equal(start.routine_id, null);
  assert.deepEqual(start.exercises, []);
  assert.ok(res.day.session);
  assert.equal(res.day.session.routine_name, 'Quick workout');
  assert.equal(res.day.status, 'in_progress');
  assert.deepEqual(res.ops[1].payload, {
    session_id: res.day.session.id,
    id: res.exerciseId,
    ...input,
  });
  assert.equal(res.day.session.exercises.length, 1);
  assert.equal(res.day.session.exercises[0].id, res.exerciseId);
  assert.equal(res.day.session.exercises[0].source_routine_exercise_id, null);
});

test('edit_on_preview_starts_session', () => {
  const removed = removeExercise(scheduledDay(), 1, counter(), NOW);
  assert.deepEqual(ops(removed), ['start_session', 'delete_session_exercise']);
  const start = removed.ops[0].payload as { exercises: SessionExerciseInput[] };
  assert.deepEqual(removed.ops[1].payload, { id: start.exercises[1].id });
  assert.deepEqual(
    removed.day.session?.exercises.map((e) => e.name),
    ['Deadlift'],
  );

  const edited = updateExercise(scheduledDay(), 0, { weight_kg: 105 }, counter(), NOW);
  assert.deepEqual(ops(edited), ['start_session', 'update_session_exercise']);
  const editStart = edited.ops[0].payload as { exercises: SessionExerciseInput[] };
  assert.deepEqual(edited.ops[1].payload, { id: editStart.exercises[0].id, weight_kg: 105 });
  assert.equal(edited.day.session?.exercises[0].weight_kg, 105);
});

test('set_edit_and_undo', () => {
  const logged = logSet(scheduledDay(), 0, 100, 5, counter(), NOW);
  const edited = updateSet(logged.day, logged.setId, { weight_kg: 105, reps: 5 });
  assert.deepEqual(edited.ops, [
    { op: 'update_set', payload: { id: logged.setId, weight_kg: 105, reps: 5 } },
  ]);
  assert.equal(edited.day.session?.exercises[0].sets[0].weight_kg, 105);

  const deleted = deleteSet(edited.day, logged.setId);
  assert.deepEqual(deleted.ops, [{ op: 'delete_set', payload: { id: logged.setId } }]);
  assert.equal(deleted.day.session?.exercises[0].sets.length, 0);
});

test('delete_set_undo', () => {
  // Three sets, the middle one deleted and then put back by Undo.
  let day = scheduledDay();
  const ids = counter();
  for (const [w, r] of [[100, 5], [102.5, 5], [105, 4]] as const) day = logSet(day, 0, w, r, ids, NOW).day;
  const exercise = day.session!.exercises[0];
  const middle = exercise.sets[1];

  const deleted = deleteSet(day, middle.id);
  assert.deepEqual(deleted.ops, [{ op: 'delete_set', payload: { id: middle.id } }]);
  assert.deepEqual(deleted.day.session?.exercises[0].sets.map((s) => s.id), [exercise.sets[0].id, exercise.sets[2].id]);

  // Undo: the identical day, the set at its place with its values. It makes no op of its own:
  // the store drops the deferred delete instead, so nothing reaches the server.
  const restored = restoreSet(deleted.day, exercise.id, 1, middle);
  assert.deepEqual(restored, day);

  // Idempotent, and a no-op once the exercise is gone.
  assert.equal(restoreSet(restored, exercise.id, 1, middle), restored);
  const gone = removeExercise(deleted.day, 0, counter(), NOW).day;
  assert.equal(restoreSet(gone, exercise.id, 1, middle), gone);
  assert.equal(restoreSet(scheduledDay(), exercise.id, 1, middle).session, null);
});

test('delete_session_restores_preview', () => {
  const preview = scheduledDay().preview;
  const started = startSession(scheduledDay(), counter(), NOW).day;
  assert.ok(started.session);
  const res = deleteSession(started, preview);
  assert.deepEqual(res.ops, [{ op: 'delete_session', payload: { id: started.session.id } }]);
  assert.equal(res.day.session, null);
  assert.equal(res.day.status, 'scheduled');
  assert.deepEqual(res.day.preview, preview);
});

test('routine_create', () => {
  const exercises = [
    { id: 'rx-a', name: 'Deadlift', target_sets: 3, target_reps: 5, weight_kg: 100, rest_sec: 120 },
    { id: 'rx-b', name: 'Barbell row', target_sets: 3, target_reps: 8, weight_kg: 60, rest_sec: 90 },
  ];
  const existing = [routine('r0', 4, [{ effective_from: '2026-12-01', value: [1] }])];
  const { routine: r, op } = createRoutine(
    { name: ' Pull ', weekdays: [2], exercises },
    existing,
    counter(),
    '2026-12-16',
    NOW,
  );
  assert.equal(r.name, 'Pull');
  assert.deepEqual(r.weekdays, [2]);
  assert.deepEqual(r.schedule_history, [{ effective_from: '2026-12-16', value: [2] }]);
  assert.equal(r.sort_order, 5);
  assert.deepEqual(
    r.exercises.map((e) => [e.id, e.position]),
    [
      ['rx-a', 0],
      ['rx-b', 1],
    ],
  );
  assert.deepEqual(op, {
    op: 'create_routine',
    payload: { id: r.id, name: 'Pull', short_name: 'Pull', weekdays: [2], exercises, today: '2026-12-16' },
  });
  assert.equal(createRoutine({ name: 'A', weekdays: [], exercises: [] }, [], counter(), '2026-12-16', NOW).routine.sort_order, 0);
});

test('toggle_weekday_writes_dated_history', () => {
  const r = routine('r1', 0, [{ effective_from: '2026-12-01', value: [2] }]);
  const first = updateRoutine(r, { weekdays: [2, 4] }, '2026-12-16', NOW);
  assert.deepEqual(first.routine.schedule_history, [
    { effective_from: '2026-12-01', value: [2] },
    { effective_from: '2026-12-16', value: [2, 4] },
  ]);
  assert.deepEqual(first.routine.weekdays, [2, 4]);
  assert.deepEqual(first.op, {
    op: 'update_routine',
    payload: { id: 'r1', weekdays: [2, 4], today: '2026-12-16' },
  });

  const second = updateRoutine(first.routine, { weekdays: [2] }, '2026-12-16', NOW);
  assert.deepEqual(second.routine.schedule_history, [
    { effective_from: '2026-12-01', value: [2] },
    { effective_from: '2026-12-16', value: [2] },
  ]);

  // Same weekdays as in effect: no new row. Rows dated after today are dropped.
  const later = routine('r2', 0, [
    { effective_from: '2026-12-01', value: [2] },
    { effective_from: '2026-12-20', value: [5] },
  ]);
  const same = updateRoutine(later, { weekdays: [2] }, '2026-12-16', NOW);
  assert.deepEqual(same.routine.schedule_history, [{ effective_from: '2026-12-01', value: [2] }]);

  // A rename alone leaves the history alone.
  const renamed = updateRoutine(later, { name: ' Legs ' }, '2026-12-16', NOW);
  assert.equal(renamed.routine.name, 'Legs');
  assert.deepEqual(renamed.routine.schedule_history, later.schedule_history);
  assert.deepEqual(renamed.op.payload, { id: 'r2', name: 'Legs', today: '2026-12-16' });
});

test('swap_back_is_reset', () => {
  const p = plan({ date: '2026-12-21', source: 'override', swapped_with_date: '2026-12-23' });
  const res = overrideOps(p, { kind: 'swap', other: '2026-12-23' });
  assert.deepEqual(res, [
    { op: 'reset_day_override', payload: { date: '2026-12-21' } },
    { op: 'reset_day_override', payload: { date: '2026-12-23' } },
  ]);
  assert.ok(res.every((o) => o.op !== 'swap_days'));
});

test('swap_ops', () => {
  const p = plan({ date: '2026-12-21' });
  assert.deepEqual(overrideOps(p, { kind: 'swap', other: '2026-12-22' }), [
    { op: 'swap_days', payload: { date_a: '2026-12-21', date_b: '2026-12-22' } },
  ]);
  assert.deepEqual(overrideOps(p, { kind: 'swap', other: '2026-12-21' }), []);

  const swapped = plan({ date: '2026-12-21', source: 'override', swapped_with_date: '2026-12-23' });
  assert.deepEqual(overrideOps(swapped, { kind: 'reset' }), [
    { op: 'reset_day_override', payload: { date: '2026-12-21' } },
    { op: 'reset_day_override', payload: { date: '2026-12-23' } },
  ]);
  assert.deepEqual(overrideOps(p, { kind: 'reset' }), [
    { op: 'reset_day_override', payload: { date: '2026-12-21' } },
  ]);
  assert.deepEqual(overrideOps(p, { kind: 'routine', routine_id: 'r2' }), [
    { op: 'set_day_override', payload: { date: '2026-12-21', kind: 'routine', routine_id: 'r2' } },
  ]);
  assert.deepEqual(overrideOps(p, { kind: 'rest' }), [
    { op: 'set_day_override', payload: { date: '2026-12-21', kind: 'rest' } },
  ]);
});

test('swap_local_overrides', () => {
  const a = plan({ date: '2026-12-21' });
  const b = plan({ date: '2026-12-23', source: 'none', kind: 'none', routine_id: null, routine_name: null });
  assert.deepEqual(swapLocalOverrides(a, b, new Set(['r1'])), [
    { kind: 'rest', routine_id: null, swapped_with_date: '2026-12-23' },
    { kind: 'routine', routine_id: 'r1', swapped_with_date: '2026-12-21' },
  ]);
  assert.deepEqual(swapLocalOverrides(a, b, new Set()), [
    { kind: 'rest', routine_id: null, swapped_with_date: '2026-12-23' },
    { kind: 'rest', routine_id: null, swapped_with_date: '2026-12-21' },
  ]);
});

test('save_weights', () => {
  const r = routine('r1', 0, [{ effective_from: '2026-12-01', value: [2] }]);
  const res = saveWeights(
    's1',
    [{ routine_exercise_id: 'rx-dl', name: 'Deadlift', old_kg: 100, new_kg: 102.5 }],
    [r],
  );
  assert.equal(res.routines[0].exercises[0].weight_kg, 102.5);
  assert.equal(r.exercises[0].weight_kg, 100);
  assert.deepEqual(res.op, {
    op: 'save_routine_weights',
    payload: { id: 's1', changes: [{ routine_exercise_id: 'rx-dl', weight_kg: 102.5 }] },
  });
});

test('reorder', () => {
  const a = routine('A', 0, [{ effective_from: '2026-12-01', value: [2] }]);
  const b = routine('B', 1, [{ effective_from: '2026-12-01', value: [4] }]);
  const res = reorderRoutines([a, b], ['B', 'A'], '2026-12-16');
  assert.deepEqual(
    res.routines.map((r) => [r.id, r.sort_order]),
    [
      ['B', 0],
      ['A', 1],
    ],
  );
  assert.deepEqual(res.op, { op: 'reorder_routines', payload: { ids: ['B', 'A'], today: '2026-12-16' } });
});

test('delete_routine_op', () => {
  assert.deepEqual(deleteRoutineOp('r1', '2026-12-16'), {
    op: 'delete_routine',
    payload: { id: 'r1', today: '2026-12-16' },
  });
});

function scheduled(id: string, name: string, sort_order: number, days: number[], exName: string): RoutineDto {
  return {
    ...routine(id, sort_order, [{ effective_from: '2026-12-01', value: days }]),
    name,
    exercises: [
      { id: `rx-${id}`, position: 0, name: exName, target_sets: 3, target_reps: 5, weight_kg: 80, rest_sec: 90 },
    ],
  };
}

/** A day as the store first shows it: resolved from local routines and overrides. */
function localDay(date: string, routines: RoutineDto[], overrides: Record<string, LocalOverride>) {
  const blank: WorkoutDayResponse = {
    plan: plan({ date, source: 'none', kind: 'none', routine_id: null, routine_name: null }),
    status: 'none',
    session: null,
    preview: [],
  };
  return replanDay(blank, routines, overrides, true);
}

test('stale_cached_swap_is_replanned', () => {
  const MON = '2026-12-21';
  const WED = '2026-12-23';
  const TODAY = '2026-12-20';
  const routines = [
    scheduled('mon', 'Pull Day', 0, [1], 'Deadlift'),
    scheduled('wed', 'Legs', 1, [3], 'Squat'),
  ];

  // Earlier app session: swap Mon with Wed; both days are written to IndexedDB swapped.
  const monPlan = resolvePlanLocal(MON, routines, null);
  const wedPlan = resolvePlanLocal(WED, routines, null);
  assert.deepEqual(overrideOps(monPlan, { kind: 'swap', other: WED }).map((o) => o.op), ['swap_days']);
  const [monOv, wedOv] = swapLocalOverrides(monPlan, wedPlan, new Set(['mon', 'wed']));
  const swapped = { [MON]: monOv, [WED]: wedOv };
  const kv: Record<string, WorkoutDayResponse> = JSON.parse(
    JSON.stringify({ [MON]: localDay(MON, routines, swapped), [WED]: localDay(WED, routines, swapped) }),
  );
  assert.equal(kv[WED].plan.routine_id, 'mon');
  assert.equal(kv[WED].plan.swapped_with_date, MON);

  // Reload, offline: nothing in memory; the overrides come back from IndexedDB.
  let overrides: Record<string, LocalOverride> = JSON.parse(JSON.stringify(swapped));

  // Undo the swap on Monday: two resets, both dates leave the overrides.
  const mon = refreshCachedDay(kv[MON], routines, overrides, TODAY);
  assert.deepEqual(
    overrideOps(mon.plan, { kind: 'swap', other: WED }),
    [
      { op: 'reset_day_override', payload: { date: MON } },
      { op: 'reset_day_override', payload: { date: WED } },
    ],
  );
  overrides = {};

  // Open Wednesday from its stale IndexedDB copy: it is back on its own routine.
  const wed = refreshCachedDay(kv[WED], routines, overrides, TODAY);
  assert.deepEqual(wed.plan, resolvePlanLocal(WED, routines, null));
  assert.equal(wed.plan.routine_id, 'wed');
  assert.equal(wed.plan.swapped_with_date, null);
  assert.equal(wed.status, 'scheduled');
  assert.deepEqual(
    wed.preview.map((e) => e.name),
    ['Squat'],
  );

  // Logging a set starts the right routine.
  const logged = logSet(wed, 0, 80, 5, counter(), NOW);
  const start = logged.ops[0].payload as { routine_id: string | null; exercises: SessionExerciseInput[] };
  assert.equal(start.routine_id, 'wed');
  assert.equal(start.exercises[0].source_routine_exercise_id, 'rx-wed');

  // A past date is re-resolved too when its override changed.
  assert.equal(refreshCachedDay(kv[WED], routines, overrides, '2026-12-28').plan.routine_id, 'wed');
});

test('refresh_cached_day', () => {
  const TODAY = '2026-12-20';
  const legs = scheduled('wed', 'Legs', 0, [3], 'Squat');

  // A weekday toggled since the copy was cached: a future day follows the routines.
  const thu = localDay('2026-12-24', [legs], {});
  assert.equal(thu.plan.kind, 'none');
  const toggled = updateRoutine(legs, { weekdays: [3, 4] }, '2026-12-18', NOW).routine;
  assert.equal(refreshCachedDay(thu, [toggled], {}, TODAY).plan.routine_id, 'wed');

  // A past day with no override change keeps its plan, even for a routine no longer listed.
  const past: WorkoutDayResponse = {
    plan: plan({ date: '2026-12-15', routine_id: 'gone', routine_name: 'Old Pull' }),
    status: 'scheduled',
    session: null,
    preview: [previewRow('rx-dl', 'Deadlift', 100, 0)],
  };
  assert.deepEqual(refreshCachedDay(past, [legs], {}, TODAY), past);

  // A started session never changes; only its plan follows a changed override.
  const started = startSession(localDay('2026-12-23', [legs], {}), counter(), NOW).day;
  const rest: LocalOverride = { kind: 'rest', routine_id: null, swapped_with_date: null };
  const refreshed = refreshCachedDay(started, [legs], { '2026-12-23': rest }, TODAY);
  assert.equal(refreshed.plan.kind, 'rest');
  assert.deepEqual(refreshed.session, started.session);
  assert.equal(refreshed.status, 'in_progress');
  assert.deepEqual(refreshCachedDay(started, [legs], {}, TODAY), started);
});
