// Pure reducers: each turns a day or routine plus a user action into the next local state and the
// sync ops to queue, in order. Ids and times are injected so the results are deterministic.
import {
  defaultShortName,
  inEffect,
  planStatus,
  previewFromRoutine,
  QUICK_WORKOUT,
  resolvePlanLocal,
} from './workout.ts';
import type {
  DayPlanDto,
  LocalOverride,
  OverrideChoice,
  QueuedOp,
  RoutineDto,
  RoutineExerciseDto,
  RoutineExerciseInput,
  SessionDto,
  SessionExerciseDto,
  SessionExerciseInput,
  WeightChangeDto,
  WorkoutDayResponse,
  WorkoutSetDto,
} from './types/workouts.ts';

export type IdGen = () => string;

export interface DayChange {
  day: WorkoutDayResponse;
  ops: QueuedOp[];
}

type ExercisePatch = Partial<
  Pick<SessionExerciseDto, 'name' | 'target_sets' | 'target_reps' | 'weight_kg' | 'rest_sec'>
>;

const unchanged = (day: WorkoutDayResponse): DayChange => ({ day, ops: [] });

/** The exercises an index addresses: the session's once started, the preview before. */
function exercisesOf(day: WorkoutDayResponse): SessionExerciseDto[] {
  return day.session ? day.session.exercises : day.preview;
}

function inRange(day: WorkoutDayResponse, index: number): boolean {
  return Number.isInteger(index) && index >= 0 && index < exercisesOf(day).length;
}

function withSession(day: WorkoutDayResponse, session: SessionDto): WorkoutDayResponse {
  return { ...day, session };
}

function withExercises(day: WorkoutDayResponse, exercises: SessionExerciseDto[]): WorkoutDayResponse {
  return withSession(day, { ...day.session!, exercises });
}

/** The day with a session, starting one first when needed (its op comes first). */
function started(day: WorkoutDayResponse, newId: IdGen, nowIso: string): DayChange & { session: SessionDto } {
  const change = startSession(day, newId, nowIso);
  return { ...change, session: change.day.session! };
}

export function startSession(day: WorkoutDayResponse, newId: IdGen, nowIso: string): DayChange {
  if (day.session) return unchanged(day);
  const id = newId();
  const routine_id = day.plan.kind === 'routine' ? day.plan.routine_id : null;
  const exercises: SessionExerciseDto[] = day.preview.map((p, position) => ({
    ...p,
    id: newId(),
    position,
    sets: [],
  }));
  const session: SessionDto = {
    id,
    date: day.plan.date,
    routine_id,
    routine_name: day.plan.routine_name ?? QUICK_WORKOUT,
    status: 'in_progress',
    started_at: nowIso,
    completed_at: null,
    exercises,
  };
  const inputs: SessionExerciseInput[] = exercises.map((e) => ({
    id: e.id,
    source_routine_exercise_id: e.source_routine_exercise_id,
    name: e.name,
    target_sets: e.target_sets,
    target_reps: e.target_reps,
    weight_kg: e.weight_kg,
    rest_sec: e.rest_sec,
  }));
  return {
    day: { ...day, status: 'in_progress', session, preview: [] },
    ops: [{ op: 'start_session', payload: { id, date: day.plan.date, routine_id, exercises: inputs } }],
  };
}

export function logSet(
  day: WorkoutDayResponse,
  exerciseIndex: number,
  weightKg: number,
  reps: number,
  newId: IdGen,
  nowIso: string,
): DayChange & { setId: string } {
  if (!inRange(day, exerciseIndex)) return { ...unchanged(day), setId: '' };
  const start = started(day, newId, nowIso);
  const ex = start.session.exercises[exerciseIndex];
  const set = {
    id: newId(),
    set_index: ex.sets.reduce((max, s) => Math.max(max, s.set_index + 1), 0),
    weight_kg: weightKg,
    reps,
    logged_at: nowIso,
  };
  const exercises = start.session.exercises.map((e, i) =>
    i === exerciseIndex ? { ...e, sets: [...e.sets, set] } : e,
  );
  return {
    day: withExercises(start.day, exercises),
    ops: [
      ...start.ops,
      { op: 'log_set', payload: { session_exercise_id: ex.id, id: set.id, weight_kg: weightKg, reps } },
    ],
    setId: set.id,
  };
}

export function updateSet(
  day: WorkoutDayResponse,
  setId: string,
  patch: { weight_kg?: number; reps?: number },
): DayChange {
  const session = day.session;
  if (!session || !session.exercises.some((e) => e.sets.some((s) => s.id === setId))) {
    return unchanged(day);
  }
  const clean: { weight_kg?: number; reps?: number } = {};
  if (patch.weight_kg !== undefined) clean.weight_kg = patch.weight_kg;
  if (patch.reps !== undefined) clean.reps = patch.reps;
  const exercises = session.exercises.map((e) => ({
    ...e,
    sets: e.sets.map((s) => (s.id === setId ? { ...s, ...clean } : s)),
  }));
  return {
    day: withExercises(day, exercises),
    ops: [{ op: 'update_set', payload: { id: setId, ...clean } }],
  };
}

export function deleteSet(day: WorkoutDayResponse, setId: string): DayChange {
  const session = day.session;
  if (!session || !session.exercises.some((e) => e.sets.some((s) => s.id === setId))) {
    return unchanged(day);
  }
  const exercises = session.exercises.map((e) => ({
    ...e,
    sets: e.sets.filter((s) => s.id !== setId),
  }));
  return {
    day: withExercises(day, exercises),
    ops: [{ op: 'delete_set', payload: { id: setId } }],
  };
}

/**
 * Undo of `deleteSet`, whose op is held back and then dropped: the set goes back to `position` in
 * its exercise, unchanged. Local only, so no op and no reward. The day is returned as it is when
 * the exercise is gone or the set is already there.
 */
export function restoreSet(
  day: WorkoutDayResponse,
  exerciseId: string,
  position: number,
  set: WorkoutSetDto,
): WorkoutDayResponse {
  const session = day.session;
  if (
    !session ||
    !session.exercises.some((e) => e.id === exerciseId) ||
    session.exercises.some((e) => e.sets.some((s) => s.id === set.id))
  ) {
    return day;
  }
  const exercises = session.exercises.map((e) => {
    if (e.id !== exerciseId) return e;
    const sets = [...e.sets];
    sets.splice(Math.min(Math.max(0, position), sets.length), 0, set);
    return { ...e, sets };
  });
  return withExercises(day, exercises);
}

export function markDone(day: WorkoutDayResponse, newId: IdGen, nowIso: string): DayChange {
  const start = started(day, newId, nowIso);
  const session: SessionDto = { ...start.session, status: 'done', completed_at: nowIso };
  return {
    day: { ...start.day, status: 'done', session },
    ops: [...start.ops, { op: 'complete_session', payload: { id: session.id } }],
  };
}

export function reopen(day: WorkoutDayResponse): DayChange {
  if (!day.session) return unchanged(day);
  const session: SessionDto = { ...day.session, status: 'in_progress', completed_at: null };
  return {
    day: { ...day, status: 'in_progress', session },
    ops: [{ op: 'reopen_session', payload: { id: session.id } }],
  };
}

export function addExercise(
  day: WorkoutDayResponse,
  input: Omit<SessionExerciseInput, 'id' | 'source_routine_exercise_id'>,
  newId: IdGen,
  nowIso: string,
): DayChange & { exerciseId: string } {
  const start = started(day, newId, nowIso);
  const exercise: SessionExerciseDto = {
    id: newId(),
    position: start.session.exercises.reduce((max, e) => Math.max(max, e.position + 1), 0),
    name: input.name,
    target_sets: input.target_sets,
    target_reps: input.target_reps,
    weight_kg: input.weight_kg,
    rest_sec: input.rest_sec,
    source_routine_exercise_id: null,
    sets: [],
  };
  return {
    day: withExercises(start.day, [...start.session.exercises, exercise]),
    ops: [
      ...start.ops,
      {
        op: 'add_session_exercise',
        payload: {
          session_id: start.session.id,
          id: exercise.id,
          name: exercise.name,
          target_sets: exercise.target_sets,
          target_reps: exercise.target_reps,
          weight_kg: exercise.weight_kg,
          rest_sec: exercise.rest_sec,
        },
      },
    ],
    exerciseId: exercise.id,
  };
}

export function updateExercise(
  day: WorkoutDayResponse,
  exerciseIndex: number,
  patch: ExercisePatch,
  newId: IdGen,
  nowIso: string,
): DayChange {
  if (!inRange(day, exerciseIndex)) return unchanged(day);
  const clean: ExercisePatch = {};
  if (patch.name !== undefined) clean.name = patch.name;
  if (patch.target_sets !== undefined) clean.target_sets = patch.target_sets;
  if (patch.target_reps !== undefined) clean.target_reps = patch.target_reps;
  if (patch.weight_kg !== undefined) clean.weight_kg = patch.weight_kg;
  if (patch.rest_sec !== undefined) clean.rest_sec = patch.rest_sec;
  if (Object.keys(clean).length === 0) return unchanged(day);
  const start = started(day, newId, nowIso);
  const ex = start.session.exercises[exerciseIndex];
  const exercises = start.session.exercises.map((e, i) => (i === exerciseIndex ? { ...e, ...clean } : e));
  return {
    day: withExercises(start.day, exercises),
    ops: [...start.ops, { op: 'update_session_exercise', payload: { id: ex.id, ...clean } }],
  };
}

export function removeExercise(
  day: WorkoutDayResponse,
  exerciseIndex: number,
  newId: IdGen,
  nowIso: string,
): DayChange {
  if (!inRange(day, exerciseIndex)) return unchanged(day);
  const start = started(day, newId, nowIso);
  const ex = start.session.exercises[exerciseIndex];
  return {
    day: withExercises(
      start.day,
      start.session.exercises.filter((_, i) => i !== exerciseIndex),
    ),
    ops: [...start.ops, { op: 'delete_session_exercise', payload: { id: ex.id } }],
  };
}

/** Back to the unstarted day, showing `preview`. */
export function deleteSession(day: WorkoutDayResponse, preview: SessionExerciseDto[]): DayChange {
  if (!day.session) return unchanged(day);
  return {
    day: { ...day, session: null, preview, status: planStatus(day.plan) },
    ops: [{ op: 'delete_session', payload: { id: day.session.id } }],
  };
}

// --- Cached days ----------------------------------------------------------------

/**
 * The day re-resolved from the local routines and overrides. A started session is a snapshot, so
 * only its plan changes. With `resolvePlan` false the plan is kept (a past day keeps its schedule).
 */
export function replanDay(
  day: WorkoutDayResponse,
  routines: RoutineDto[],
  overrides: Record<string, LocalOverride>,
  resolvePlan: boolean,
): WorkoutDayResponse {
  const date = day.plan.date;
  const plan = resolvePlan ? resolvePlanLocal(date, routines, overrides[date] ?? null) : day.plan;
  if (day.session) return { ...day, plan };
  const routine =
    plan.kind === 'routine' ? routines.find((r) => r.id === plan.routine_id) : undefined;
  // A routine this device no longer lists (archived elsewhere) keeps what the server sent.
  const kept = !routine && plan.kind === 'routine' && plan.routine_id === day.plan.routine_id;
  return {
    ...day,
    plan: kept ? { ...plan, routine_name: day.plan.routine_name } : plan,
    status: planStatus(plan),
    preview: routine ? previewFromRoutine(routine, day.preview) : kept ? day.preview : [],
  };
}

/** Whether a cached plan disagrees with the override now known for its date. */
function overrideChanged(plan: DayPlanDto, override: LocalOverride | undefined): boolean {
  if (!override) return plan.source === 'override';
  return (
    plan.source !== 'override' ||
    plan.kind !== override.kind ||
    plan.routine_id !== override.routine_id ||
    plan.swapped_with_date !== override.swapped_with_date
  );
}

/**
 * A day read back from IndexedDB, possibly cached in an earlier app session, brought up to date
 * with the routines and overrides changed since. An unstarted day follows the routines from
 * `today` on; any day follows a changed override. A started session itself never changes.
 */
export function refreshCachedDay(
  day: WorkoutDayResponse,
  routines: RoutineDto[],
  overrides: Record<string, LocalOverride>,
  today: string,
): WorkoutDayResponse {
  const changed = overrideChanged(day.plan, overrides[day.plan.date]);
  if (day.session) return changed ? replanDay(day, routines, overrides, true) : day;
  return replanDay(day, routines, overrides, changed || day.plan.date >= today);
}

// --- Routines -----------------------------------------------------------------

/** Integer weekdays 0–6, sorted, unique (what the server's mask round-trips to). */
function normalizeWeekdays(days: number[]): number[] {
  return [...new Set(days)].filter((d) => Number.isInteger(d) && d >= 0 && d <= 6).sort((a, b) => a - b);
}

const sameDays = (a: number[] | undefined, b: number[]) =>
  a !== undefined && a.length === b.length && a.every((d, i) => d === b[i]);

function routineExercises(list: RoutineExerciseInput[]): RoutineExerciseDto[] {
  return list.map((e, position) => ({
    id: e.id,
    position,
    name: e.name.trim(),
    target_sets: e.target_sets,
    target_reps: e.target_reps,
    weight_kg: e.weight_kg,
    rest_sec: e.rest_sec,
  }));
}

function exerciseInputs(list: RoutineExerciseInput[]): RoutineExerciseInput[] {
  return list.map((e) => ({
    id: e.id,
    name: e.name.trim(),
    target_sets: e.target_sets,
    target_reps: e.target_reps,
    weight_kg: e.weight_kg,
    rest_sec: e.rest_sec,
  }));
}

export function createRoutine(
  input: { name: string; short_name?: string; weekdays: number[]; exercises: RoutineExerciseInput[] },
  existing: RoutineDto[],
  newId: IdGen,
  today: string,
  nowIso: string,
): { routine: RoutineDto; op: QueuedOp } {
  const id = newId();
  const name = input.name.trim();
  const short_name =
    input.short_name?.trim() ||
    defaultShortName(name, existing.filter((r) => !r.archived).map((r) => r.short_name));
  const weekdays = normalizeWeekdays(input.weekdays);
  const exercises = exerciseInputs(input.exercises);
  const routine: RoutineDto = {
    id,
    name,
    short_name,
    weekdays,
    sort_order: existing.reduce((max, r) => Math.max(max, r.sort_order + 1), 0),
    archived: false,
    exercises: routineExercises(exercises),
    schedule_history: [{ effective_from: today, value: weekdays }],
    created_at: nowIso,
    updated_at: nowIso,
  };
  return {
    routine,
    op: { op: 'create_routine', payload: { id, name, short_name, weekdays, exercises, today } },
  };
}

/**
 * Mirrors workouts.rs `update_routine_internal`. New weekdays drop the schedule rows dated after
 * `today`, then upsert a row dated `today` when the weekdays in effect differ.
 */
export function updateRoutine(
  routine: RoutineDto,
  patch: { name?: string; short_name?: string; weekdays?: number[]; exercises?: RoutineExerciseInput[] },
  today: string,
  nowIso: string,
): { routine: RoutineDto; op: QueuedOp } {
  const next: RoutineDto = { ...routine, updated_at: nowIso };
  const payload: Record<string, unknown> = { id: routine.id };
  if (patch.name !== undefined) {
    next.name = patch.name.trim();
    payload.name = next.name;
  }
  if (patch.short_name !== undefined) {
    next.short_name = patch.short_name.trim();
    payload.short_name = next.short_name;
  }
  if (patch.weekdays !== undefined) {
    const weekdays = normalizeWeekdays(patch.weekdays);
    let history = routine.schedule_history.filter((h) => h.effective_from <= today);
    if (!sameDays(inEffect(history, today), weekdays)) {
      history = [
        ...history.filter((h) => h.effective_from !== today),
        { effective_from: today, value: weekdays },
      ].sort((a, b) => (a.effective_from < b.effective_from ? -1 : 1));
    }
    next.schedule_history = history;
    next.weekdays = weekdays;
    payload.weekdays = weekdays;
  }
  if (patch.exercises !== undefined) {
    const exercises = exerciseInputs(patch.exercises);
    next.exercises = routineExercises(exercises);
    payload.exercises = exercises;
  }
  payload.today = today;
  return { routine: next, op: { op: 'update_routine', payload } };
}

export function deleteRoutineOp(id: string, today: string): QueuedOp {
  return { op: 'delete_routine', payload: { id, today } };
}

/** `ids` take `sort_order` 0, 1, …; routines not named keep theirs. */
export function reorderRoutines(
  routines: RoutineDto[],
  ids: string[],
  today: string,
): { routines: RoutineDto[]; op: QueuedOp } {
  const next = routines
    .map((r) => {
      const idx = ids.indexOf(r.id);
      return idx < 0 ? r : { ...r, sort_order: idx };
    })
    .sort((a, b) => a.sort_order - b.sort_order);
  return { routines: next, op: { op: 'reorder_routines', payload: { ids, today } } };
}

// --- Day overrides --------------------------------------------------------------

const resetOp = (date: string): QueuedOp => ({ op: 'reset_day_override', payload: { date } });

export function overrideOps(plan: DayPlanDto, choice: OverrideChoice): QueuedOp[] {
  switch (choice.kind) {
    case 'routine':
      return [
        {
          op: 'set_day_override',
          payload: { date: plan.date, kind: 'routine', routine_id: choice.routine_id },
        },
      ];
    case 'rest':
      return [{ op: 'set_day_override', payload: { date: plan.date, kind: 'rest' } }];
    case 'swap':
      if (choice.other === plan.date) return [];
      // A replayed swap_days is skipped once the dates point at each other, so swapping back
      // offline would be lost: undo a swap by resetting both dates.
      if (choice.other === plan.swapped_with_date) return [resetOp(plan.date), resetOp(choice.other)];
      return [{ op: 'swap_days', payload: { date_a: plan.date, date_b: choice.other } }];
    case 'reset':
      return plan.swapped_with_date
        ? [resetOp(plan.date), resetOp(plan.swapped_with_date)]
        : [resetOp(plan.date)];
  }
}

/**
 * Mirrors workouts.rs `swap_days_internal`: each date takes the other's routine, or rests when the
 * other has none or it is no longer active, and points at the other date.
 */
export function swapLocalOverrides(
  planA: DayPlanDto,
  planB: DayPlanDto,
  activeRoutineIds: Set<string>,
): [LocalOverride, LocalOverride] {
  const take = (other: DayPlanDto): LocalOverride =>
    other.kind === 'routine' && other.routine_id && activeRoutineIds.has(other.routine_id)
      ? { kind: 'routine', routine_id: other.routine_id, swapped_with_date: other.date }
      : { kind: 'rest', routine_id: null, swapped_with_date: other.date };
  return [take(planB), take(planA)];
}

// --- Weights --------------------------------------------------------------------

export function saveWeights(
  sessionId: string,
  changes: WeightChangeDto[],
  routines: RoutineDto[],
): { routines: RoutineDto[]; op: QueuedOp } {
  const byId = new Map(changes.map((c) => [c.routine_exercise_id, c.new_kg]));
  const next = routines.map((r) =>
    r.exercises.some((e) => byId.has(e.id))
      ? {
          ...r,
          exercises: r.exercises.map((e) => {
            const kg = byId.get(e.id);
            return kg === undefined ? e : { ...e, weight_kg: kg };
          }),
        }
      : r,
  );
  return {
    routines: next,
    op: {
      op: 'save_routine_weights',
      payload: {
        id: sessionId,
        changes: changes.map((c) => ({ routine_exercise_id: c.routine_exercise_id, weight_kg: c.new_kg })),
      },
    },
  };
}
