// Pure workout calculations: weekdays, plan resolution, previews, weights and the server's input
// bounds. Type imports only, so `node --test` runs it as is.
import type {
  Dated,
  DayPlanDto,
  DayStatus,
  LocalOverride,
  RoutineDto,
  SessionDto,
  SessionExerciseDto,
  WeightChangeDto,
} from './types/workouts.ts';

/** The server's bounds (workouts.rs `validate_exercise_fields`, sessions.rs `validate_set_fields`). */
export const WORKOUT_LIMITS = {
  nameMax: 60,
  setsMin: 1,
  setsMax: 20,
  targetRepsMin: 1,
  targetRepsMax: 100,
  weightMaxKg: 1000,
  restMaxSec: 900,
  setRepsMin: 1,
  setRepsMax: 1000,
} as const;

// salo-core::rpg
export const SET_XP = 3;
export const SET_COINS = 1;
export const SESSION_XP = 40;
export const SESSION_COINS = 15;

/** The name of a session started without a routine (sessions.rs). */
export const QUICK_WORKOUT = 'Quick workout';

/** Data uses `0 = Sunday … 6 = Saturday`; the UI lists Monday first. */
export const MONDAY_FIRST: readonly number[] = [1, 2, 3, 4, 5, 6, 0];

export const WEEKDAY_LETTER: Record<number, string> = {
  0: 'S',
  1: 'M',
  2: 'T',
  3: 'W',
  4: 'T',
  5: 'F',
  6: 'S',
};

export const WEEKDAY_NAME: Record<number, string> = {
  0: 'Sunday',
  1: 'Monday',
  2: 'Tuesday',
  3: 'Wednesday',
  4: 'Thursday',
  5: 'Friday',
  6: 'Saturday',
};

/** Weekday of a YYYY-MM-DD date, `0 = Sunday`. */
export function weekdayOf(iso: string): number {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(Date.UTC(y, m - 1, d)).getUTCDay();
}

/** The value with the latest `effective_from <= date`, or undefined before the first. */
export function inEffect<T>(history: Dated<T>[], date: string): T | undefined {
  let best: Dated<T> | undefined;
  for (const h of history) {
    if (h.effective_from <= date && (!best || h.effective_from >= best.effective_from)) best = h;
  }
  return best?.value;
}

export function toggleWeekday(days: number[], d: number): number[] {
  const set = new Set(days);
  if (set.has(d)) set.delete(d);
  else set.add(d);
  return [...set].sort((a, b) => a - b);
}

/** The server's routine order: `sort_order`, then `created_at`. */
export function sortRoutines(routines: RoutineDto[]): RoutineDto[] {
  return [...routines].sort(
    (a, b) =>
      a.sort_order - b.sort_order ||
      (a.created_at < b.created_at ? -1 : a.created_at > b.created_at ? 1 : 0),
  );
}

/**
 * What the user trains on `date` (workouts.rs `plan_for_date`): the override if any, else the
 * first routine in order whose schedule in effect that day includes the weekday, else none.
 */
export function resolvePlanLocal(
  date: string,
  routines: RoutineDto[],
  override: LocalOverride | null,
): DayPlanDto {
  const plan: DayPlanDto = {
    date,
    source: 'none',
    kind: 'none',
    routine_id: null,
    routine_name: null,
    swapped_with_date: null,
    clash: false,
  };
  if (override) {
    return {
      ...plan,
      source: 'override',
      kind: override.kind,
      routine_id: override.routine_id,
      routine_name: routines.find((r) => r.id === override.routine_id)?.name ?? null,
      swapped_with_date: override.swapped_with_date,
    };
  }
  const weekday = weekdayOf(date);
  const matches = sortRoutines(routines).filter((r) =>
    inEffect(r.schedule_history, date)?.includes(weekday),
  );
  const first = matches[0];
  if (!first) return plan;
  return {
    ...plan,
    source: 'schedule',
    kind: 'routine',
    routine_id: first.id,
    routine_name: first.name,
    clash: matches.length > 1,
  };
}

/** The day status before a session starts. */
export function planStatus(plan: DayPlanDto): DayStatus {
  if (plan.kind === 'routine') return 'scheduled';
  if (plan.kind === 'rest') return 'rest';
  return 'none';
}

/**
 * An unstarted day's exercises from the routine. A cached row from the same routine exercise
 * keeps its weight: the server's preview starts from the last logged weight.
 */
export function previewFromRoutine(
  routine: RoutineDto,
  cached: SessionExerciseDto[],
): SessionExerciseDto[] {
  return routine.exercises.map((rx) => {
    const prior = cached.find((c) => (c.source_routine_exercise_id ?? c.id) === rx.id);
    return {
      id: rx.id,
      position: rx.position,
      name: rx.name,
      target_sets: rx.target_sets,
      target_reps: rx.target_reps,
      weight_kg: prior ? prior.weight_kg : rx.weight_kg,
      rest_sec: rx.rest_sec,
      source_routine_exercise_id: rx.id,
      sets: [],
    };
  });
}

/**
 * Exercises whose last logged set differs from their routine exercise's weight (sessions.rs
 * `weight_changes`). `routines` holds the active routines only.
 */
export function localWeightChanges(session: SessionDto, routines: RoutineDto[]): WeightChangeDto[] {
  const out: WeightChangeDto[] = [];
  for (const e of session.exercises) {
    const last = e.sets.at(-1);
    const source = e.source_routine_exercise_id;
    if (!source || !last) continue;
    const rx = routines.flatMap((r) => r.exercises).find((x) => x.id === source);
    if (!rx) continue;
    if (Math.abs(last.weight_kg - rx.weight_kg) > 1e-6) {
      out.push({ routine_exercise_id: source, name: e.name, old_kg: rx.weight_kg, new_kg: last.weight_kg });
    }
  }
  return out;
}

const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));

/** The trimmed name, or null unless it is 1–60 characters (the server counts code points). */
export function cleanName(raw: string): string | null {
  const name = raw.trim();
  const n = [...name].length;
  return n >= 1 && n <= WORKOUT_LIMITS.nameMax ? name : null;
}

/**
 * An exercise the server accepts: name trimmed, numbers clamped into WORKOUT_LIMITS, and sets,
 * reps and rest rounded (the server reads them as integers). Null when the name is empty or too
 * long, or a number is not finite.
 */
export function clampExercise<
  E extends { name: string; target_sets: number; target_reps: number; weight_kg: number; rest_sec: number },
>(e: E): E | null {
  const name = cleanName(e.name);
  const nums = [e.target_sets, e.target_reps, e.weight_kg, e.rest_sec];
  if (name === null || !nums.every(Number.isFinite)) return null;
  const L = WORKOUT_LIMITS;
  return {
    ...e,
    name,
    target_sets: clamp(Math.round(e.target_sets), L.setsMin, L.setsMax),
    target_reps: clamp(Math.round(e.target_reps), L.targetRepsMin, L.targetRepsMax),
    weight_kg: clamp(e.weight_kg, 0, L.weightMaxKg),
    rest_sec: clamp(Math.round(e.rest_sec), 0, L.restMaxSec),
  };
}

/** A logged set the server accepts (reps rounded and clamped), or null if a number is not finite. */
export function clampSet(weightKg: number, reps: number): { weight_kg: number; reps: number } | null {
  if (!Number.isFinite(weightKg) || !Number.isFinite(reps)) return null;
  const L = WORKOUT_LIMITS;
  return {
    weight_kg: clamp(weightKg, 0, L.weightMaxKg),
    reps: clamp(Math.round(reps), L.setRepsMin, L.setRepsMax),
  };
}

// --- Header ------------------------------------------------------------------------

export type WorkoutSubTab = 'session' | 'routines' | 'log';

/** The header's status text. An empty day reads as rest. */
export function statusLabel(s: DayStatus): 'Scheduled' | 'Active' | 'Done ✓' | 'Rest' {
  switch (s) {
    case 'scheduled':
      return 'Scheduled';
    case 'in_progress':
      return 'Active';
    case 'done':
      return 'Done ✓';
    default:
      return 'Rest';
  }
}

/** A day with a routine is swapped; a rest or empty day is set. */
export function overrideLabel(plan: DayPlanDto): 'Swap ✎' | 'Set ✎' {
  return plan.kind === 'routine' ? 'Swap ✎' : 'Set ✎';
}

/** The header's right-hand action: finish the day, reopen it, or give it a routine. */
export function completionAction(s: DayStatus): 'mark_done' | 'reopen' | 'add_routine' {
  if (s === 'scheduled' || s === 'in_progress') return 'mark_done';
  if (s === 'done') return 'reopen';
  return 'add_routine';
}

/**
 * Which action owns the screen's one filled button (spec 8.1): `Log set` while the Session view
 * can take a set, otherwise the header's completion action.
 */
export function primaryAction(
  tab: WorkoutSubTab,
  s: DayStatus,
  exerciseCount: number,
): 'log_set' | 'completion' {
  return tab === 'session' && (s === 'scheduled' || s === 'in_progress') && exerciseCount > 0
    ? 'log_set'
    : 'completion';
}

/** `Thu, Dec 18` for a YYYY-MM-DD date, read as a local calendar day and never relative. */
export function shortDate(iso: string): string {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(y, m - 1, d).toLocaleDateString(undefined, {
    weekday: 'short',
    month: 'short',
    day: 'numeric',
  });
}
