// Pure workout calculations: weekdays, plan resolution, previews, weights and the server's input
// bounds. Type imports only, so `node --test` runs it as is.
import type {
  Dated,
  DayPlanDto,
  DayStatus,
  LocalOverride,
  RoutineDto,
  RoutineExerciseInput,
  SessionDto,
  SessionExerciseDto,
  SessionStatus,
  SessionSummaryDto,
  WeightChangeDto,
  WorkoutDayResponse,
} from './types/workouts.ts';
import type { ExerciseEntryDto } from './types.ts';
import { LB_PER_KG } from './units.ts';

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

// --- Session -----------------------------------------------------------------------

export { LB_PER_KG };

/** Rounds away float residue (`60.3 + 2.5`), keeping far more precision than any input has. */
const tidy = (n: number) => Math.round(n * 1e6) / 1e6;

/**
 * One stepper tap on a weight held in kg: ±2.5 kg, or ±5 lb in imperial. The imperial step
 * starts from the shown pound value (kg → lb rounded to 0.1), so +5 then −5 lands back on the
 * same kg instead of creeping. Clamped to 0..1000 kg.
 */
export function stepWeightKg(kg: number, dir: 1 | -1, imperial: boolean): number {
  const next = imperial
    ? (Math.round(kg * LB_PER_KG * 10) / 10 + dir * 5) / LB_PER_KG
    : tidy(kg + dir * 2.5);
  return clamp(next, 0, WORKOUT_LIMITS.weightMaxKg);
}

/** The number a weight shows as in the user's unit: at most one decimal, no trailing `.0`. */
export function loadValue(kg: number, imperial: boolean): string {
  const v = Math.round((imperial ? kg * LB_PER_KG : kg) * 10) / 10;
  return String(v === 0 ? 0 : v);
}

/** `122.5 kg`, `100 kg`, `105 lb`. */
export function formatLoad(kg: number, imperial: boolean): string {
  return `${loadValue(kg, imperial)} ${imperial ? 'lb' : 'kg'}`;
}

/** Typed text in the user's unit → kg; null unless it is a number from 0 to 1000 kg. */
export function parseLoadInput(text: string, imperial: boolean): number | null {
  const s = text.trim().replace(',', '.');
  if (s === '') return null;
  const n = Number(s);
  if (!Number.isFinite(n)) return null;
  const kg = imperial ? n / LB_PER_KG : n;
  return kg >= 0 && kg <= WORKOUT_LIMITS.weightMaxKg ? kg : null;
}

/** What the steppers start at: the last logged set, else the exercise's weight and target reps. */
export function nextSetDefaults(ex: SessionExerciseDto): { weight_kg: number; reps: number } {
  const last = ex.sets.at(-1);
  return last
    ? { weight_kg: last.weight_kg, reps: last.reps }
    : { weight_kg: ex.weight_kg, reps: ex.target_reps };
}

/**
 * The exercise to focus after a set: the current one until it reaches its target, then the next
 * one (wrapping) still short of it. When every exercise is complete, the focus stays.
 */
export function nextFocusIndex(exs: SessionExerciseDto[], current: number): number {
  const complete = (e: SessionExerciseDto) => e.sets.length >= e.target_sets;
  const cur = exs[current];
  if (!cur || !complete(cur)) return current;
  for (let k = 1; k < exs.length; k++) {
    const i = (current + k) % exs.length;
    if (!complete(exs[i])) return i;
  }
  return current;
}

/** A rest timer, stored by its end time so it survives reloads and backgrounding. */
export interface RestTimer {
  endAt: number;
  durationSec: number;
  nextName: string | null;
}

/** Whole seconds left, never negative. */
export function restRemainingSec(endAt: number, nowMs: number): number {
  return Math.max(0, Math.ceil((endAt - nowMs) / 1000));
}

/** `90` → `1:30`, `5` → `0:05`, `600` → `10:00`. */
export function formatClock(sec: number): string {
  const s = Number.isFinite(sec) ? Math.max(0, Math.floor(sec)) : 0;
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

/** A timer read back from storage; null if malformed or it ended more than 10 minutes ago. */
export function restoreRest(saved: unknown, nowMs: number): RestTimer | null {
  if (typeof saved !== 'object' || saved === null) return null;
  const { endAt, durationSec, nextName } = saved as Record<string, unknown>;
  if (typeof endAt !== 'number' || !Number.isFinite(endAt)) return null;
  if (typeof durationSec !== 'number' || !Number.isFinite(durationSec) || durationSec <= 0) return null;
  if (nextName !== null && typeof nextName !== 'string') return null;
  if (nowMs - endAt > 600_000) return null;
  return { endAt, durationSec, nextName };
}

/** The exercise's own rest, else the user's default. */
export function restDuration(ex: SessionExerciseDto | undefined, defaultRestSec: number): number {
  return ex && ex.rest_sec > 0 ? ex.rest_sec : defaultRestSec;
}

// --- Routines ----------------------------------------------------------------------

/** The weekly default, Monday first: each day's first routine in list order, or null (rest). */
export function weekStrip(
  routines: RoutineDto[],
): { weekday: number; routineName: string | null; shortName: string | null; exerciseCount: number }[] {
  const ordered = sortRoutines(routines.filter((r) => !r.archived));
  return MONDAY_FIRST.map((weekday) => {
    const r = ordered.find((x) => x.weekdays.includes(weekday));
    return {
      weekday,
      routineName: r?.name ?? null,
      shortName: r ? r.short_name || defaultShortName(r.name, []) : null,
      exerciseCount: r?.exercises.length ?? 0,
    };
  });
}

/** A chosen weekday another routine also claims, and who trains that day (the first in order). */
export interface Clash {
  weekday: number;
  others: string[];
  winner: string;
}

/**
 * The clashes of a routine being edited (`editingId`, or null for a new one, which sorts last)
 * with the other active routines, Monday first. `name` is the edited routine's name as typed.
 */
export function clashWeekdays(
  routines: RoutineDto[],
  editingId: string | null,
  name: string,
  weekdays: number[],
): Clash[] {
  const ordered = sortRoutines(routines.filter((r) => !r.archived));
  const self = editingId === null ? -1 : ordered.findIndex((r) => r.id === editingId);
  const out: Clash[] = [];
  for (const weekday of MONDAY_FIRST) {
    if (!weekdays.includes(weekday)) continue;
    const claims = ordered
      .map((r, i) => ({ r, i }))
      .filter(({ r }) => r.id !== editingId && r.weekdays.includes(weekday));
    if (claims.length === 0) continue;
    out.push({
      weekday,
      others: claims.map(({ r }) => r.name),
      winner: self >= 0 && self < claims[0].i ? name : claims[0].r.name,
    });
  }
  return out;
}

/** A copy with the item at `from` moved to `to`; unchanged when either is out of range. */
export function moveItem<T>(list: T[], from: number, to: number): T[] {
  const next = [...list];
  const inRange = (i: number) => Number.isInteger(i) && i >= 0 && i < list.length;
  if (!inRange(from) || !inRange(to)) return next;
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
}

/** Only the fields of an edited routine that differ from the saved one (an update sends these). */
export function routinePatch(
  routine: RoutineDto,
  draft: { name: string; short_name?: string; weekdays: number[]; exercises: RoutineExerciseInput[] },
): { name?: string; short_name?: string; weekdays?: number[]; exercises?: RoutineExerciseInput[] } {
  const patch: { name?: string; short_name?: string; weekdays?: number[]; exercises?: RoutineExerciseInput[] } = {};
  if (draft.name !== routine.name) patch.name = draft.name;
  if (draft.short_name !== undefined && draft.short_name !== routine.short_name) patch.short_name = draft.short_name;
  const days = (d: number[]) => [...new Set(d)].sort((a, b) => a - b).join(',');
  if (days(draft.weekdays) !== days(routine.weekdays)) patch.weekdays = draft.weekdays;
  const saved = [...routine.exercises].sort((a, b) => a.position - b.position);
  const same =
    saved.length === draft.exercises.length &&
    saved.every((s, i) => {
      const d = draft.exercises[i];
      return (
        s.id === d.id &&
        s.name === d.name &&
        s.target_sets === d.target_sets &&
        s.target_reps === d.target_reps &&
        s.weight_kg === d.weight_kg &&
        s.rest_sec === d.rest_sec
      );
    });
  if (!same) patch.exercises = draft.exercises;
  return patch;
}

// --- Log ---------------------------------------------------------------------------------

/** Σ weight × reps over every logged set, in kg (the server's `volume_kg`). */
export function sessionVolumeKg(s: SessionDto): number {
  return s.exercises.reduce(
    (sum, e) => sum + e.sets.reduce((v, set) => v + set.weight_kg * set.reps, 0),
    0,
  );
}

export function setCount(s: SessionDto): number {
  return s.exercises.reduce((n, e) => n + e.sets.length, 0);
}

/**
 * The server's summaries with this device's sessions laid over them: a local day with a session
 * replaces the summary on its date, sessions in `deletedIds` are dropped, newest date first.
 */
export function mergeHistory(
  server: SessionSummaryDto[],
  localDays: WorkoutDayResponse[],
  deletedIds: string[],
): SessionSummaryDto[] {
  const deleted = new Set(deletedIds);
  const byDate = new Map<string, SessionSummaryDto>();
  for (const day of localDays) {
    const s = day.session;
    if (!s || deleted.has(s.id)) continue;
    const date = day.plan.date;
    byDate.set(date, {
      id: s.id,
      date,
      routine_name: s.routine_name,
      status: s.status,
      set_count: setCount(s),
      volume_kg: sessionVolumeKg(s),
    });
  }
  const kept = server.filter((s) => !deleted.has(s.id) && !byDate.has(s.date));
  return [...kept, ...byDate.values()].sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0));
}

export type LogRow =
  | { kind: 'session'; date: string; item: SessionSummaryDto }
  | { kind: 'cardio'; date: string; item: ExerciseEntryDto };

/** One list, newest date first; on a shared date the session comes before the cardio. */
export function historyRows(sessions: SessionSummaryDto[], cardio: ExerciseEntryDto[]): LogRow[] {
  const rows: LogRow[] = [
    ...sessions.map((item): LogRow => ({ kind: 'session', date: item.date, item })),
    ...cardio.map((item): LogRow => ({ kind: 'cardio', date: item.logged_date, item })),
  ];
  // Stable, so each kind keeps the order it came in.
  return rows.sort((a, b) => {
    if (a.date !== b.date) return a.date < b.date ? 1 : -1;
    return a.kind === b.kind ? 0 : a.kind === 'session' ? -1 : 1;
  });
}

export function sessionStatusLabel(s: SessionStatus): 'Done' | 'Active' | 'Not started' {
  if (s === 'done') return 'Done';
  if (s === 'in_progress') return 'Active';
  return 'Not started';
}

/** A session's volume in the user's unit, in whole units with grouping: `12,500 kg`. */
export function formatVolume(kg: number, imperial: boolean): string {
  const v = Math.round(imperial ? kg * LB_PER_KG : kg);
  return `${(v === 0 ? 0 : v).toLocaleString()} ${imperial ? 'lb' : 'kg'}`;
}

const SESSION_STATUSES: readonly SessionStatus[] = ['not_started', 'in_progress', 'done', 'rest'];

const finiteOr = (v: unknown, fallback: number) => {
  const n = typeof v === 'string' && v.trim() !== '' ? Number(v) : v;
  return typeof n === 'number' && Number.isFinite(n) ? n : fallback;
};

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null;

/**
 * The cached Log, read back from IndexedDB: rows without an id or a date are dropped, and fields
 * an older build or a damaged cache left out get safe values. Null unless it holds both lists.
 */
export function cleanHistory(raw: unknown): {
  sessions: SessionSummaryDto[];
  cardio: ExerciseEntryDto[];
  from: string | null;
} | null {
  if (!isRecord(raw) || !Array.isArray(raw.sessions) || !Array.isArray(raw.cardio)) return null;
  const sessions: SessionSummaryDto[] = [];
  for (const s of raw.sessions) {
    if (!isRecord(s) || typeof s.id !== 'string' || typeof s.date !== 'string') continue;
    sessions.push({
      id: s.id,
      date: s.date,
      routine_name: typeof s.routine_name === 'string' && s.routine_name ? s.routine_name : 'Workout',
      status: SESSION_STATUSES.includes(s.status as SessionStatus)
        ? (s.status as SessionStatus)
        : 'not_started',
      set_count: finiteOr(s.set_count, 0),
      volume_kg: finiteOr(s.volume_kg, 0),
    });
  }
  const cardio: ExerciseEntryDto[] = [];
  for (const e of raw.cardio) {
    if (!isRecord(e) || typeof e.id !== 'string' || typeof e.logged_date !== 'string') continue;
    const met = finiteOr(e.met_value, Number.NaN);
    cardio.push({
      id: e.id,
      client_uuid: typeof e.client_uuid === 'string' ? e.client_uuid : null,
      logged_date: e.logged_date,
      activity_name: typeof e.activity_name === 'string' && e.activity_name ? e.activity_name : 'Cardio',
      met_value: Number.isNaN(met) ? null : met,
      duration_min: finiteOr(e.duration_min, 0),
      calories_burned: finiteOr(e.calories_burned, 0),
    });
  }
  const from = typeof raw.from === 'string' ? raw.from : null;
  return { sessions, cardio, from };
}

/** The routine short name a name implies; mirrors the server's `derive_short_name`.
 *  First word, letters and digits only, 5 chars, "Day" if empty; on a clash, 4 chars + a digit 2..9. */
export function defaultShortName(name: string, taken: string[]): string {
  const word = name.trim().split(/\s+/)[0] ?? '';
  const chars = Array.from(word).filter((c) => /[\p{L}\p{N}]/u.test(c));
  const base = (chars.length > 0 ? chars.slice(0, 5).join('') : 'Day');
  if (!taken.includes(base)) return base;
  const stem = Array.from(base).slice(0, 4).join('');
  for (let d = 2; d <= 9; d += 1) {
    const c = `${stem}${d}`;
    if (!taken.includes(c)) return c;
  }
  return base;
}
