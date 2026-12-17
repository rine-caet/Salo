import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  clampExercise,
  clampSet,
  clashWeekdays,
  cleanHistory,
  cleanName,
  completionAction,
  formatClock,
  formatLoad,
  formatVolume,
  historyRows,
  inEffect,
  LB_PER_KG,
  loadValue,
  localWeightChanges,
  mergeHistory,
  MONDAY_FIRST,
  moveItem,
  nextFocusIndex,
  nextSetDefaults,
  overrideLabel,
  parseLoadInput,
  planStatus,
  previewFromRoutine,
  primaryAction,
  resolvePlanLocal,
  restDuration,
  restoreRest,
  restRemainingSec,
  routinePatch,
  sessionStatusLabel,
  sessionVolumeKg,
  setCount,
  shortDate,
  statusLabel,
  stepWeightKg,
  toggleWeekday,
  WEEKDAY_LETTER,
  WEEKDAY_NAME,
  weekdayOf,
  weekStrip,
  WORKOUT_LIMITS,
} from './workout.ts';
import type {
  DayPlanDto,
  RoutineDto,
  RoutineExerciseDto,
  SessionDto,
  SessionExerciseDto,
  SessionSummaryDto,
  WorkoutDayResponse,
} from './types/workouts.ts';
import type { ExerciseEntryDto } from './types.ts';

function rx(id: string, name: string, weight_kg: number, position: number): RoutineExerciseDto {
  return { id, position, name, target_sets: 3, target_reps: 5, weight_kg, rest_sec: 120 };
}

function routine(
  id: string,
  sort_order: number,
  history: { effective_from: string; value: number[] }[],
  exercises: RoutineExerciseDto[] = [],
): RoutineDto {
  return {
    id,
    name: `Routine ${id}`,
    short_name: 'Routi',
    weekdays: history.at(-1)?.value ?? [],
    sort_order,
    archived: false,
    exercises,
    schedule_history: history,
    created_at: '2026-12-01T08:00:00Z',
    updated_at: '2026-12-01T08:00:00Z',
  };
}

function sessionWith(ex: SessionExerciseDto): SessionDto {
  return {
    id: 's1',
    date: '2026-12-15',
    routine_id: 'r1',
    routine_name: 'Pull Day',
    status: 'in_progress',
    started_at: '2026-12-15T08:00:00Z',
    completed_at: null,
    exercises: [ex],
  };
}

function sessionExercise(
  source: string | null,
  sets: [number, number][],
): SessionExerciseDto {
  return {
    id: 'se1',
    position: 0,
    name: 'Deadlift',
    target_sets: 3,
    target_reps: 5,
    weight_kg: 100,
    rest_sec: 120,
    source_routine_exercise_id: source,
    sets: sets.map(([weight_kg, reps], i) => ({
      id: `set${i}`,
      set_index: i,
      weight_kg,
      reps,
      logged_at: '2026-12-15T08:10:00Z',
    })),
  };
}

test('weekday_numbering', () => {
  assert.equal(weekdayOf('2026-12-13'), 0);
  assert.equal(weekdayOf('2026-12-15'), 2);
  assert.equal(MONDAY_FIRST.map((d) => WEEKDAY_LETTER[d]).join(''), 'MTWTFSS');
  assert.equal(WEEKDAY_NAME[0], 'Sunday');
  assert.equal(WEEKDAY_NAME[6], 'Saturday');
});

test('toggle_weekday', () => {
  assert.deepEqual(toggleWeekday([1, 3], 3), [1]);
  assert.deepEqual(toggleWeekday([3], 0), [0, 3]);
});

test('in_effect_latest_not_after', () => {
  const history = [
    { effective_from: '2026-12-10', value: [2] },
    { effective_from: '2026-12-01', value: [1] },
  ];
  assert.deepEqual(inEffect(history, '2026-12-09'), [1]);
  assert.deepEqual(inEffect(history, '2026-12-10'), [2]);
  assert.equal(inEffect(history, '2026-11-30'), undefined);
});

test('resolve_plan_local', () => {
  const a = routine('A', 0, [{ effective_from: '2026-12-01', value: [2] }]);
  const b = routine('B', 1, [{ effective_from: '2026-12-01', value: [2, 4] }]);
  // Given out of order: resolution follows sort_order, as the server's does.
  const routines = [b, a];

  const tue = resolvePlanLocal('2026-12-15', routines, null);
  assert.deepEqual(tue, {
    date: '2026-12-15',
    source: 'schedule',
    kind: 'routine',
    routine_id: 'A',
    routine_name: 'Routine A',
    swapped_with_date: null,
    clash: true,
  });

  const thu = resolvePlanLocal('2026-12-17', routines, null);
  assert.equal(thu.routine_id, 'B');
  assert.equal(thu.clash, false);

  assert.equal(resolvePlanLocal('2026-12-14', routines, null).kind, 'none');
  assert.equal(resolvePlanLocal('2026-12-14', routines, null).source, 'none');
  assert.equal(resolvePlanLocal('2026-11-24', routines, null).kind, 'none');

  const rest = resolvePlanLocal('2026-12-15', routines, {
    kind: 'rest',
    routine_id: null,
    swapped_with_date: null,
  });
  assert.equal(rest.source, 'override');
  assert.equal(rest.kind, 'rest');
  assert.equal(rest.routine_id, null);
  assert.equal(rest.clash, false);

  const swapped = resolvePlanLocal('2026-12-14', routines, {
    kind: 'routine',
    routine_id: 'B',
    swapped_with_date: '2026-12-17',
  });
  assert.equal(swapped.routine_name, 'Routine B');
  assert.equal(swapped.swapped_with_date, '2026-12-17');
});

test('preview_follows_routine', () => {
  const r = routine('r1', 0, [{ effective_from: '2026-12-01', value: [2] }], [
    rx('rx-dl', 'Deadlift', 100, 0),
    rx('rx-row', 'Barbell row', 60, 1),
  ]);
  const cached: SessionExerciseDto[] = [
    {
      id: 'rx-dl',
      position: 0,
      name: 'Deadlift',
      target_sets: 3,
      target_reps: 5,
      weight_kg: 102.5,
      rest_sec: 120,
      source_routine_exercise_id: 'rx-dl',
      sets: [],
    },
  ];
  const preview = previewFromRoutine(r, cached);
  assert.deepEqual(
    preview.map((e) => e.weight_kg),
    [102.5, 60],
  );
  assert.deepEqual(
    preview.map((e) => e.id),
    ['rx-dl', 'rx-row'],
  );
  assert.deepEqual(
    preview.map((e) => e.source_routine_exercise_id),
    ['rx-dl', 'rx-row'],
  );
  assert.ok(preview.every((e) => Array.isArray(e.sets) && e.sets.length === 0));
});

test('local_weight_changes', () => {
  const r = routine('r1', 0, [{ effective_from: '2026-12-01', value: [2] }], [
    rx('rx-dl', 'Deadlift', 100, 0),
  ]);
  const moved = sessionWith(
    sessionExercise('rx-dl', [
      [100, 5],
      [102.5, 5],
    ]),
  );
  assert.deepEqual(localWeightChanges(moved, [r]), [
    { routine_exercise_id: 'rx-dl', name: 'Deadlift', old_kg: 100, new_kg: 102.5 },
  ]);

  const same = sessionWith(sessionExercise('rx-dl', [[100, 5]]));
  assert.deepEqual(localWeightChanges(same, [r]), []);

  const none = sessionWith(sessionExercise('rx-dl', []));
  assert.deepEqual(localWeightChanges(none, [r]), []);

  const gone = sessionWith(sessionExercise('rx-gone', [[105, 5]]));
  assert.deepEqual(localWeightChanges(gone, [r]), []);

  const quick = sessionWith(sessionExercise(null, [[105, 5]]));
  assert.deepEqual(localWeightChanges(quick, [r]), []);
});

test('limits_match_server', () => {
  assert.deepEqual(WORKOUT_LIMITS, {
    nameMax: 60,
    setsMin: 1,
    setsMax: 20,
    targetRepsMin: 1,
    targetRepsMax: 100,
    weightMaxKg: 1000,
    restMaxSec: 900,
    setRepsMin: 1,
    setRepsMax: 1000,
  });
});

test('clamp_exercise', () => {
  const base = { name: 'Deadlift', target_sets: 3, target_reps: 5, weight_kg: 100, rest_sec: 120 };
  assert.equal(clampExercise({ ...base, name: '  ' }), null);
  assert.equal(clampExercise({ ...base, name: 'x'.repeat(61) }), null);
  assert.equal(clampExercise({ ...base, name: ` ${'x'.repeat(60)} ` })?.name, 'x'.repeat(60));
  assert.deepEqual(
    clampExercise({ name: ' Squat ', target_sets: 0, target_reps: 500, weight_kg: -5, rest_sec: 2000 }),
    { name: 'Squat', target_sets: 1, target_reps: 100, weight_kg: 0, rest_sec: 900 },
  );
  assert.equal(clampExercise({ ...base, weight_kg: Number.NaN }), null);
  // The server reads sets, reps and rest as integers.
  assert.deepEqual(clampExercise({ ...base, target_sets: 2.6, target_reps: 4.4, rest_sec: 89.5 }), {
    ...base,
    target_sets: 3,
    target_reps: 4,
    rest_sec: 90,
  });
});

test('clean_name', () => {
  assert.equal(cleanName(' Pull '), 'Pull');
  assert.equal(cleanName(''), null);
  assert.equal(cleanName('x'.repeat(61)), null);
});

test('clamp_set', () => {
  assert.deepEqual(clampSet(102.5, 5), { weight_kg: 102.5, reps: 5 });
  assert.deepEqual(clampSet(-1, 0), { weight_kg: 0, reps: 1 });
  assert.deepEqual(clampSet(2000, 5000), { weight_kg: 1000, reps: 1000 });
  assert.deepEqual(clampSet(60, 7.6), { weight_kg: 60, reps: 8 });
  assert.equal(clampSet(Number.NaN, 5), null);
  assert.equal(clampSet(60, Number.POSITIVE_INFINITY), null);
});

test('plan_status', () => {
  const plan = (kind: DayPlanDto['kind']): DayPlanDto => ({
    date: '2026-12-15',
    source: kind === 'none' ? 'none' : 'schedule',
    kind,
    routine_id: kind === 'routine' ? 'r1' : null,
    routine_name: kind === 'routine' ? 'Pull Day' : null,
    swapped_with_date: null,
    clash: false,
  });
  assert.equal(planStatus(plan('routine')), 'scheduled');
  assert.equal(planStatus(plan('rest')), 'rest');
  assert.equal(planStatus(plan('none')), 'none');
});

test('header_rules', () => {
  const plan = (kind: DayPlanDto['kind']): DayPlanDto => ({
    date: '2026-12-15',
    source: kind === 'none' ? 'none' : 'schedule',
    kind,
    routine_id: kind === 'routine' ? 'r1' : null,
    routine_name: kind === 'routine' ? 'Pull Day' : null,
    swapped_with_date: null,
    clash: false,
  });
  assert.equal(statusLabel('scheduled'), 'Scheduled');
  assert.equal(statusLabel('in_progress'), 'Active');
  assert.equal(statusLabel('done'), 'Done ✓');
  assert.equal(statusLabel('rest'), 'Rest');
  assert.equal(statusLabel('none'), 'Rest');

  assert.equal(overrideLabel(plan('routine')), 'Swap ✎');
  assert.equal(overrideLabel(plan('rest')), 'Set ✎');
  assert.equal(overrideLabel(plan('none')), 'Set ✎');

  assert.equal(completionAction('scheduled'), 'mark_done');
  assert.equal(completionAction('in_progress'), 'mark_done');
  assert.equal(completionAction('done'), 'reopen');
  assert.equal(completionAction('rest'), 'add_routine');
  assert.equal(completionAction('none'), 'add_routine');

  assert.equal(primaryAction('session', 'in_progress', 3), 'log_set');
  assert.equal(primaryAction('session', 'scheduled', 3), 'log_set');
  assert.equal(primaryAction('session', 'scheduled', 0), 'completion');
  assert.equal(primaryAction('routines', 'in_progress', 3), 'completion');
  assert.equal(primaryAction('log', 'scheduled', 3), 'completion');
  assert.equal(primaryAction('session', 'done', 3), 'completion');
  assert.equal(primaryAction('session', 'rest', 0), 'completion');
  assert.equal(primaryAction('session', 'none', 0), 'completion');
});

test('short_date', () => {
  // The local calendar day, never shifted by a UTC parse, and never "Today" or "Tomorrow".
  const local = (y: number, m: number, d: number) =>
    new Date(y, m - 1, d).toLocaleDateString(undefined, {
      weekday: 'short',
      month: 'short',
      day: 'numeric',
    });
  assert.equal(shortDate('2026-12-18'), local(2026, 12, 18));
  assert.equal(shortDate('2027-01-01'), local(2027, 1, 1));
  const now = new Date();
  const iso = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}-${String(now.getDate()).padStart(2, '0')}`;
  assert.equal(shortDate(iso), local(now.getFullYear(), now.getMonth() + 1, now.getDate()));
});

// --- Session -------------------------------------------------------------------------

function progress(id: string, done: number, target: number): SessionExerciseDto {
  return {
    ...sessionExercise(null, Array.from({ length: done }, () => [100, 5] as [number, number])),
    id,
    target_sets: target,
  };
}

test('weight_steps_metric', () => {
  assert.equal(stepWeightKg(120, 1, false), 122.5);
  assert.equal(stepWeightKg(1, -1, false), 0);
  assert.equal(stepWeightKg(999, 1, false), 1000);
  // Decimal steps stay on the 2.5 kg grid, without float residue.
  assert.equal(stepWeightKg(stepWeightKg(60.3, 1, false), 1, false), 65.3);
  assert.equal(LB_PER_KG, 2.20462);
});

test('weight_steps_imperial_no_drift', () => {
  const kg = parseLoadInput('100', true)!;
  assert.equal(formatLoad(stepWeightKg(kg, 1, true), true), '105 lb');
  let k = kg;
  for (let i = 0; i < 20; i++) k = stepWeightKg(k, i % 2 === 0 ? 1 : -1, true);
  assert.equal(formatLoad(k, true), '100 lb');
  assert.ok(Math.abs(k - kg) < 0.01);
  // Clamped to 0..1000 kg.
  assert.equal(stepWeightKg(parseLoadInput('3', true)!, -1, true), 0);
  assert.equal(stepWeightKg(1000, 1, true), 1000);
});

test('format_and_parse_load', () => {
  assert.equal(formatLoad(122.5, false), '122.5 kg');
  assert.equal(formatLoad(100, false), '100 kg');
  assert.equal(formatLoad(0, false), '0 kg');
  assert.equal(formatLoad(45.359237, true), '100 lb');
  assert.equal(loadValue(122.5, false), '122.5');
  assert.equal(loadValue(45.359237, true), '100');
  assert.equal(parseLoadInput('abc', false), null);
  assert.equal(parseLoadInput('-1', false), null);
  assert.equal(parseLoadInput('1001', false), null);
  assert.equal(parseLoadInput('', false), null);
  assert.equal(parseLoadInput('82.5', false), 82.5);
  assert.equal(parseLoadInput(' 82,5 ', false), 82.5);
  assert.equal(parseLoadInput('2205', true), null);
  assert.ok(Math.abs(parseLoadInput('220.462', true)! - 100) < 1e-9);
});

test('next_set_defaults', () => {
  assert.deepEqual(nextSetDefaults(sessionExercise(null, [])), { weight_kg: 100, reps: 5 });
  assert.deepEqual(
    nextSetDefaults(sessionExercise(null, [
      [100, 5],
      [102.5, 4],
    ])),
    { weight_kg: 102.5, reps: 4 },
  );
});

test('next_focus', () => {
  const exs = [progress('a', 3, 3), progress('b', 1, 3), progress('c', 0, 2)];
  assert.equal(nextFocusIndex(exs, 0), 1);
  assert.equal(nextFocusIndex(exs, 1), 1);
  // Wraps past the end to the first one still short of its target.
  assert.equal(nextFocusIndex([progress('a', 1, 3), progress('b', 3, 3)], 1), 0);
  const allDone = [progress('a', 3, 3), progress('b', 4, 3), progress('c', 2, 2)];
  assert.equal(nextFocusIndex(allDone, 0), 0);
  assert.equal(nextFocusIndex(allDone, 2), 2);
});

test('rest_clock', () => {
  assert.equal(restRemainingSec(10000, 0), 10);
  assert.equal(restRemainingSec(10000, 9001), 1);
  assert.equal(restRemainingSec(10000, 12000), 0);
  assert.equal(formatClock(90), '1:30');
  assert.equal(formatClock(5), '0:05');
  assert.equal(formatClock(600), '10:00');
  assert.equal(formatClock(0), '0:00');
});

test('rest_restore', () => {
  assert.deepEqual(restoreRest({ endAt: 1000, durationSec: 90, nextName: 'Row' }, 500), {
    endAt: 1000,
    durationSec: 90,
    nextName: 'Row',
  });
  assert.equal(restoreRest({ endAt: 1000, durationSec: 90, nextName: null }, 1000 + 600_001), null);
  assert.equal(restoreRest('junk', 0), null);
  // Ended, but within 10 minutes: kept, so it reads "Ready".
  assert.deepEqual(restoreRest({ endAt: 1000, durationSec: 90, nextName: null }, 1000 + 600_000), {
    endAt: 1000,
    durationSec: 90,
    nextName: null,
  });
  assert.equal(restoreRest(null, 0), null);
  assert.equal(restoreRest({ endAt: 'soon', durationSec: 90, nextName: null }, 0), null);
  assert.equal(restoreRest({ endAt: 1000, durationSec: Number.NaN, nextName: null }, 0), null);
  assert.equal(restoreRest({ endAt: 1000, durationSec: 90, nextName: 7 }, 0), null);
});

test('rest_duration', () => {
  assert.equal(restDuration({ ...sessionExercise(null, []), rest_sec: 120 }, 90), 120);
  assert.equal(restDuration({ ...sessionExercise(null, []), rest_sec: 0 }, 90), 90);
  assert.equal(restDuration(undefined, 90), 90);
});

// --- Routines ----------------------------------------------------------------------

function named(
  id: string,
  name: string,
  sortOrder: number,
  weekdays: number[],
  exercises: RoutineExerciseDto[] = [],
): RoutineDto {
  return { ...routine(id, sortOrder, [{ effective_from: '2026-12-01', value: weekdays }], exercises), name };
}

const pushDay = named('rA', 'Push Day', 0, [2]);
const pullDay = named('rB', 'Pull Day', 1, [2, 4]);

test('week_strip', () => {
  const strip = weekStrip([pushDay, pullDay]);
  assert.equal(strip.length, 7);
  assert.deepEqual(strip[0], { weekday: 1, routineName: null, shortName: null, exerciseCount: 0 });
  assert.deepEqual(strip[1], { weekday: 2, routineName: 'Push Day', shortName: 'Routi', exerciseCount: 0 });
  assert.deepEqual(strip[3], { weekday: 4, routineName: 'Pull Day', shortName: 'Routi', exerciseCount: 0 });
  assert.deepEqual(
    strip.map((d) => d.weekday),
    [...MONDAY_FIRST],
  );
  // The list order decides, not the array order; an archived routine claims nothing.
  assert.deepEqual(weekStrip([pullDay, pushDay]), strip);
  assert.equal(weekStrip([{ ...pushDay, archived: true }])[1].routineName, null);
});

test('clash_weekdays', () => {
  assert.deepEqual(clashWeekdays([pushDay, pullDay], pullDay.id, 'Pull Day', [2, 4]), [
    { weekday: 2, others: ['Push Day'], winner: 'Push Day' },
  ]);
  assert.deepEqual(clashWeekdays([pushDay, pullDay], null, 'New', [4]), [
    { weekday: 4, others: ['Pull Day'], winner: 'Pull Day' },
  ]);
  assert.deepEqual(clashWeekdays([pushDay], pushDay.id, 'Push Day', [2]), []);
  // The edited routine wins where it comes first, under the name in the form.
  assert.deepEqual(clashWeekdays([pushDay, pullDay], pushDay.id, 'Push Day v2', [2, 4]), [
    { weekday: 2, others: ['Pull Day'], winner: 'Push Day v2' },
    { weekday: 4, others: ['Pull Day'], winner: 'Push Day v2' },
  ]);
  // Monday first; every other claimant, in list order.
  const legs = named('rC', 'Legs', 2, [0, 2]);
  assert.deepEqual(clashWeekdays([legs, pullDay, pushDay], null, 'New', [0, 2, 2]), [
    { weekday: 2, others: ['Push Day', 'Pull Day', 'Legs'], winner: 'Push Day' },
    { weekday: 0, others: ['Legs'], winner: 'Legs' },
  ]);
  assert.deepEqual(clashWeekdays([{ ...pushDay, archived: true }], null, 'New', [2]), []);
});

test('move_item', () => {
  assert.deepEqual(moveItem(['a', 'b', 'c'], 0, 2), ['b', 'c', 'a']);
  assert.deepEqual(moveItem(['a', 'b', 'c'], 2, 0), ['c', 'a', 'b']);
  const list = ['a', 'b', 'c'];
  assert.deepEqual(moveItem(list, 1, 2), ['a', 'c', 'b']);
  assert.deepEqual(moveItem(list, 1, 1), ['a', 'b', 'c']);
  // Out of range: unchanged. The input is never mutated.
  assert.deepEqual(moveItem(list, 0, 3), ['a', 'b', 'c']);
  assert.deepEqual(moveItem(list, -1, 0), ['a', 'b', 'c']);
  assert.deepEqual(list, ['a', 'b', 'c']);
});

test('routine_patch', () => {
  const r = named('rA', 'Push Day', 0, [2, 5], [rx('x1', 'Bench', 80, 0), rx('x2', 'Dips', 0, 1)]);
  const inputs = r.exercises.map(({ id, name, target_sets, target_reps, weight_kg, rest_sec }) => ({
    id,
    name,
    target_sets,
    target_reps,
    weight_kg,
    rest_sec,
  }));
  const draft = { name: 'Push Day', weekdays: [5, 2], exercises: inputs };
  assert.deepEqual(routinePatch(r, draft), {});
  // Compared in position order, whatever order the routine lists them in.
  assert.deepEqual(routinePatch({ ...r, exercises: [r.exercises[1], r.exercises[0]] }, draft), {});
  assert.deepEqual(routinePatch(r, { ...draft, name: 'Push' }), { name: 'Push' });
  assert.deepEqual(routinePatch(r, { ...draft, weekdays: [2] }), { weekdays: [2] });
  const swapped = [inputs[1], inputs[0]];
  assert.deepEqual(routinePatch(r, { ...draft, exercises: swapped }), { exercises: swapped });
  const heavier = [{ ...inputs[0], weight_kg: 82.5 }, inputs[1]];
  assert.deepEqual(routinePatch(r, { ...draft, exercises: heavier }), { exercises: heavier });
  const fewer = [inputs[0]];
  assert.deepEqual(routinePatch(r, { ...draft, name: 'Push', exercises: fewer }), {
    name: 'Push',
    exercises: fewer,
  });
});

// --- Log --------------------------------------------------------------------------------

function loggedSession(id: string, date: string, sets: [number, number][]): SessionDto {
  return {
    id,
    date,
    routine_id: 'rA',
    routine_name: 'Push Day',
    status: 'in_progress',
    started_at: `${date}T08:00:00Z`,
    completed_at: null,
    exercises: [
      {
        id: `${id}-x1`,
        position: 0,
        name: 'Bench',
        target_sets: 3,
        target_reps: 5,
        weight_kg: 100,
        rest_sec: 120,
        source_routine_exercise_id: 'x1',
        sets: sets.map(([weight_kg, reps], i) => ({
          id: `${id}-s${i}`,
          set_index: i,
          weight_kg,
          reps,
          logged_at: `${date}T08:0${i}:00Z`,
        })),
      },
    ],
  };
}

function dayWith(session: SessionDto): WorkoutDayResponse {
  return {
    plan: {
      date: session.date,
      source: 'schedule',
      kind: 'routine',
      routine_id: 'rA',
      routine_name: 'Push Day',
      swapped_with_date: null,
      clash: false,
    },
    status: 'in_progress',
    session,
    preview: [],
  };
}

function summary(id: string, date: string, set_count: number): SessionSummaryDto {
  return { id, date, routine_name: 'Push Day', status: 'done', set_count, volume_kg: set_count * 500 };
}

function cardioEntry(id: string, date: string): ExerciseEntryDto {
  return {
    id,
    client_uuid: id,
    logged_date: date,
    activity_name: 'Running',
    met_value: 8.3,
    duration_min: 30,
    calories_burned: 300,
  };
}

test('volume_and_count', () => {
  const s = loggedSession('s1', '2026-12-15', [
    [100, 5],
    [105, 5],
  ]);
  assert.equal(sessionVolumeKg(s), 1025);
  assert.equal(setCount(s), 2);
  assert.equal(sessionVolumeKg(loggedSession('s2', '2026-12-15', [])), 0);
});

test('history_merge', () => {
  const server = [summary('s1', '2026-12-15', 2), summary('s0', '2026-12-10', 4)];
  const local15 = dayWith(
    loggedSession('local-15', '2026-12-15', [
      [100, 5],
      [100, 5],
      [100, 5],
    ]),
  );
  const merged = mergeHistory(server, [local15], []);
  const on15 = merged.find((s) => s.date === '2026-12-15');
  assert.equal(on15?.set_count, 3);
  assert.equal(on15?.volume_kg, 1500);
  assert.equal(on15?.status, 'in_progress');
  assert.equal(on15?.id, 'local-15');
  assert.equal(merged.filter((s) => s.date === '2026-12-15').length, 1);

  const local16 = dayWith(loggedSession('local-16', '2026-12-16', [[60, 8]]));
  const withNew = mergeHistory(server, [local16], []);
  assert.equal(withNew[0].id, 'local-16');
  assert.deepEqual(
    withNew.map((s) => s.date),
    ['2026-12-16', '2026-12-15', '2026-12-10'],
  );

  // A day without a session leaves the server's summary alone.
  assert.equal(mergeHistory(server, [{ ...local15, session: null }], [])[0].id, 's1');

  const deleted = mergeHistory(server, [], ['s1']);
  assert.equal(deleted.some((s) => s.id === 's1'), false);
  assert.equal(deleted.length, 1);
  // A deleted local session is not shown either.
  assert.equal(mergeHistory(server, [local16], ['local-16'])[0].id, 's1');
});

test('log_rows_newest_first', () => {
  const rows = historyRows(
    [summary('a', '2026-12-15', 1), summary('b', '2026-12-13', 1)],
    [cardioEntry('c1', '2026-12-15'), cardioEntry('c2', '2026-12-14')],
  );
  assert.deepEqual(
    rows.map((r) => `${r.kind} ${r.date}`),
    ['session 2026-12-15', 'cardio 2026-12-15', 'cardio 2026-12-14', 'session 2026-12-13'],
  );
  assert.deepEqual(historyRows([], []), []);
});

test('log_labels_and_volume', () => {
  assert.equal(sessionStatusLabel('done'), 'Done');
  assert.equal(sessionStatusLabel('in_progress'), 'Active');
  assert.equal(sessionStatusLabel('not_started'), 'Not started');
  assert.equal(formatVolume(1025.4, false), `${(1025).toLocaleString()} kg`);
  assert.equal(formatVolume(12500, false), `${(12500).toLocaleString()} kg`);
  assert.equal(formatVolume(100, true), '220 lb');
  assert.equal(formatVolume(0, false), '0 kg');
});

test('history_cache_is_read_defensively', () => {
  assert.equal(cleanHistory(undefined), null);
  assert.equal(cleanHistory('nope'), null);
  assert.equal(cleanHistory({ sessions: 'x' }), null);
  const cleaned = cleanHistory({
    sessions: [summary('s1', '2026-12-15', 2), { id: 7 }, null, { id: 's2', date: '2026-12-14' }],
    cardio: [
      cardioEntry('c1', '2026-12-15'),
      // An older cached shape: missing client_uuid and met_value, numbers as strings.
      { id: 'c2', logged_date: '2026-12-14', activity_name: 'Walk', duration_min: '20', calories_burned: null },
      { logged_date: '2026-12-13' },
    ],
    from: '2026-09-18',
  });
  assert.ok(cleaned);
  assert.deepEqual(
    cleaned.sessions.map((s) => s.id),
    ['s1', 's2'],
  );
  assert.deepEqual(cleaned.sessions[1], {
    id: 's2',
    date: '2026-12-14',
    routine_name: 'Workout',
    status: 'not_started',
    set_count: 0,
    volume_kg: 0,
  });
  assert.deepEqual(cleaned.cardio[1], {
    id: 'c2',
    client_uuid: null,
    logged_date: '2026-12-14',
    activity_name: 'Walk',
    met_value: null,
    duration_min: 20,
    calories_burned: 0,
  });
  assert.equal(cleaned.cardio.length, 2);
  assert.equal(cleaned.from, '2026-09-18');
  assert.equal(cleanHistory({ sessions: [], cardio: [] })?.from, null);
});

import { defaultShortName } from './workout.ts';
test('defaultShortName mirrors the server rule', () => {
  assert.equal(defaultShortName('Upper body A', []), 'Upper');
  assert.equal(defaultShortName('Upper body B', ['Upper']), 'Uppe2');
  assert.equal(defaultShortName('Push day (heavy)', []), 'Push');
  assert.equal(defaultShortName('  ', []), 'Day');
  assert.equal(defaultShortName('(*)', []), 'Day');
});
