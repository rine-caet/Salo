// The Workout tab's offline-first store. Every write applies a pure reducer (workoutLocal.ts) to
// the local copy, caches it in IndexedDB and queues the reducer's ops for /sync/batch. Reads come
// from the server only while nothing local is waiting to sync; the server's copy then replaces the
// local one outright (a merged session may carry other exercise ids than the ones made here).
import { workoutsApi } from '../api/workouts';
import { onDayChange } from '../currentDay.svelte';
import { applyLocalReward } from '../localRpg';
import { enqueueSyncOp, getKvCache, getQueueCount, saveKvCache } from '../offline';
import { cancelRestNotification, scheduleRestNotification } from '../restNotify';
import { salo } from '../state.svelte';
import type { ExerciseEntryDto } from '../types';
import type {
  DayPlanDto,
  LocalOverride,
  OverrideChoice,
  QueuedOp,
  RoutineDto,
  RoutineExerciseInput,
  SessionExerciseDto,
  SessionExerciseInput,
  SessionSummaryDto,
  WeightChangeDto,
  WorkoutDayResponse,
  WorkoutHistoryResponse,
} from '../types/workouts';
import { formatFriendlyDate, shiftIsoDate, todayIsoDate } from '../units';
import {
  clampExercise,
  clampSet,
  cleanHistory,
  cleanName,
  localWeightChanges,
  mergeHistory,
  planStatus,
  previewFromRoutine,
  resolvePlanLocal,
  restoreRest,
  type RestTimer,
  SESSION_COINS,
  SESSION_XP,
  SET_COINS,
  SET_XP,
  sortRoutines,
  toggleWeekday as toggledWeekdays,
} from '../workout';
import * as reduce from '../workoutLocal';

type ExercisePatch = Partial<
  Pick<SessionExerciseDto, 'name' | 'target_sets' | 'target_reps' | 'weight_kg' | 'rest_sec'>
>;
type RoutinePatch = { name?: string; short_name?: string; weekdays?: number[]; exercises?: RoutineExerciseInput[] };
type LogLists = { sessions: SessionSummaryDto[]; cardio: ExerciseEntryDto[] };

/** Deletes wait this long behind their Undo toast (the toast shows for 5 s). */
const UNDO_MS = 5100;

/** The rest timer outlives reloads here (it belongs to the device, like the sync queue). */
const REST_KEY = 'salo_rest_timer';

const newId = () => crypto.randomUUID();
const nowIso = () => new Date().toISOString();

/** A real calendar date written YYYY-MM-DD. */
function isIsoDate(s: string): boolean {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(s);
  if (!m) return false;
  const d = new Date(Date.UTC(Number(m[1]), Number(m[2]) - 1, Number(m[3])));
  return d.getUTCMonth() === Number(m[2]) - 1 && d.getUTCDate() === Number(m[3]);
}

class WorkoutStore {
  date = $state(todayIsoDate());
  subTab = $state<'session' | 'routines' | 'log'>('session');
  /** The day for `date`. */
  day = $state<WorkoutDayResponse | null>(null);
  /** Active routines, sorted. */
  routines = $state<RoutineDto[]>([]);
  overrides = $state<Record<string, LocalOverride>>({});
  /** Focused exercise index for `date`. */
  focus = $state(0);
  weightPrompt = $state<{
    sessionId: string;
    routineName: string;
    changes: WeightChangeDto[];
  } | null>(null);
  loading = $state(false);
  /** The running or just-finished rest timer; null when idle. */
  rest = $state<RestTimer | null>(null);
  /** The Log as shown: the server's history with this device's changes over it; null until read. */
  history = $state<WorkoutHistoryResponse | null>(null);
  /** The earliest date the Log has read. */
  historyFrom = $state<string | null>(null);
  historyLoading = $state(false);
  /** A date whose override sheet should open once its day shows (from the Plan tab). */
  overrideRequest = $state<string | null>(null);
  /** The Routines sub-tab should open a new routine's editor (from a day with none to pick). */
  newRoutineRequest = $state(false);

  /** Every day loaded or changed this session, by date: what the reducers read. */
  private days = new Map<string, WorkoutDayResponse>();
  private initUser: string | null = null;
  private initPromise: Promise<void> | null = null;
  /** Bumped by `reset()`, so work started for the previous user drops its result. */
  private generation = 0;
  /** Bumped by every local change, so a server copy fetched meanwhile never replaces it. */
  private edits = 0;
  private loadSeq = 0;
  /** Ops reach IndexedDB in call order, even on rapid taps. */
  private chain: Promise<void> = Promise.resolve();
  private deferred = new Map<number, { timer: ReturnType<typeof setTimeout>; commit: () => void }>();
  private deferredSeq = 0;
  private listening = false;
  /** The Log as the server last sent it (plus cardio logged here); cached in IndexedDB. */
  private serverHistory: LogLists | null = null;
  /** The server's history has been read: the IndexedDB copy is older and no longer wanted. */
  private historyFetched = false;
  /** Dates whose session changed here since the server's history was read. */
  private dirtyDates = new Set<string>();
  /** Deleted here: kept out of the Log even when a cached or older server copy still lists them. */
  private deletedSessions = new Set<string>();
  private deletedCardio = new Set<string>();
  /** Bumped by every Log change made here, so a history fetched meanwhile never replaces it. */
  private historyEdits = 0;
  private historySeq = 0;

  /** True while the session and this store's state are the ones the async work started under. */
  private capture(): () => boolean {
    const generation = this.generation;
    const session = salo.captureSession();
    return () => generation === this.generation && session();
  }

  private get user(): string {
    return salo.user?.id ?? 'anon';
  }

  private dayKey(date: string): string {
    return `workout_day:${this.user}:${date}`;
  }

  private get routinesKey(): string {
    return `workout_routines:${this.user}`;
  }

  private get overridesKey(): string {
    return `workout_overrides:${this.user}`;
  }

  private get historyKey(): string {
    return `workout_history:${this.user}`;
  }

  // --- Loading -------------------------------------------------------------------

  constructor() {
    // Sign-out or another account: the pending deletes go out (stamped to the leaving user; a
    // "Sign out anyway" drops them with the rest of their outbox), then nothing of theirs stays.
    salo.onUserReset(async () => {
      this.flushDeferred();
      await this.chain;
      this.reset();
    });
    // An app left open past midnight follows "today" when it was showing today.
    onDayChange((day, previous) => {
      if (this.initUser !== null && this.date === previous) void this.load(day);
    });
  }

  /** The user the store holds data for; null until `init()` or after `reset()`. */
  get loadedUser(): string | null {
    return this.initUser;
  }

  init(): Promise<void> {
    const user = this.user;
    if (this.initPromise && this.initUser === user) return this.initPromise;
    if (this.initUser !== null) this.reset();
    this.initUser = user;
    this.listenForHide();
    this.restoreRestTimer();
    const live = this.capture();
    const edits = this.edits;
    this.initPromise = (async () => {
      const [routines, overrides] = await Promise.all([
        getKvCache<RoutineDto[]>(this.routinesKey),
        getKvCache<Record<string, LocalOverride>>(this.overridesKey),
      ]);
      if (!live()) return;
      if (this.edits === edits) {
        if (routines) this.routines = sortRoutines(routines);
        if (overrides) this.overrides = overrides;
      }
      await Promise.all([this.load(this.date), this.loadRoutines()]);
    })();
    return this.initPromise;
  }

  reset(): void {
    this.flushDeferred();
    this.generation += 1;
    this.initUser = null;
    this.initPromise = null;
    this.days.clear();
    this.date = todayIsoDate();
    this.subTab = 'session';
    this.day = null;
    this.routines = [];
    this.overrides = {};
    this.focus = 0;
    this.weightPrompt = null;
    this.loading = false;
    this.history = null;
    this.historyFrom = null;
    this.historyLoading = false;
    this.overrideRequest = null;
    this.newRoutineRequest = false;
    this.serverHistory = null;
    this.historyFetched = false;
    this.dirtyDates.clear();
    this.deletedSessions.clear();
    this.deletedCardio.clear();
    this.skipRest();
  }

  setDate(iso: string): Promise<void> {
    return this.load(iso);
  }

  /** Shows the Routines sub-tab with a new routine's editor open. */
  openNewRoutine(): void {
    this.subTab = 'routines';
    this.newRoutineRequest = true;
  }

  /** Shows `date` on the Session sub-tab with its override sheet open. */
  openOverride(date: string): void {
    if (!isIsoDate(date)) return;
    this.subTab = 'session';
    this.overrideRequest = date;
    void this.load(date);
  }

  async load(date: string): Promise<void> {
    const seq = ++this.loadSeq;
    const live = this.capture();
    if (date !== this.date) {
      this.date = date;
      this.focus = 0;
    }
    this.showDay(date);
    if (!this.days.has(date)) {
      const cached = await getKvCache<WorkoutDayResponse>(this.dayKey(date));
      if (!live()) return;
      if (cached && !this.days.has(date)) this.days.set(date, this.fromCache(cached));
      this.showDay(date);
    }

    if (await this.hasLocalWork()) {
      if (!live()) return;
      if (!this.days.has(date)) this.putDay(this.localDay(date), false);
      if (seq === this.loadSeq) this.loading = false;
      return;
    }

    const edits = this.edits;
    if (seq === this.loadSeq) this.loading = true;
    try {
      const fresh = await workoutsApi.getDay(date);
      if (!live()) return;
      if (this.edits === edits) {
        this.recordPlan(fresh.plan);
        this.putDay(fresh);
      } else if (!this.days.has(date)) {
        // Changed locally meanwhile, so this copy may be stale; afterSync() loads it again.
        this.putDay(this.localDay(date), false);
      }
    } catch {
      // Offline: keep what is shown. With nothing cached, the local routines say what the day is.
      if (live() && !this.days.has(date)) {
        this.putDay(this.localDay(date), false);
      }
    } finally {
      if (seq === this.loadSeq) this.loading = false;
    }
  }

  async loadRoutines(): Promise<void> {
    const live = this.capture();
    if (await this.hasLocalWork()) return;
    const edits = this.edits;
    try {
      const list = await workoutsApi.listRoutines(todayIsoDate());
      if (!live() || this.edits !== edits) return;
      this.routines = sortRoutines(list);
      void saveKvCache(this.routinesKey, list);
    } catch {
      // Offline: keep the cached routines.
    }
  }

  /** The sync queue drained: the server's copy is the truth again. */
  async afterSync(): Promise<void> {
    await Promise.all([
      this.load(this.date),
      this.loadRoutines(),
      this.subTab === 'log' ? this.loadHistory() : undefined,
    ]);
  }

  async planFor(date: string): Promise<DayPlanDto> {
    const live = this.capture();
    const known = this.days.get(date);
    if (known) return known.plan;
    const stored = await getKvCache<WorkoutDayResponse>(this.dayKey(date));
    if (stored) {
      const cached = this.fromCache(stored);
      if (live() && !this.days.has(date)) this.days.set(date, cached);
      return cached.plan;
    }
    if (!(await this.hasLocalWork())) {
      const edits = this.edits;
      try {
        const fresh = await workoutsApi.getDay(date);
        if (live() && this.edits === edits) {
          this.recordPlan(fresh.plan);
          this.putDay(fresh);
        }
        return fresh.plan;
      } catch {
        // Offline: resolve locally.
      }
    }
    return resolvePlanLocal(date, this.routines, this.overrides[date] ?? null);
  }

  // --- Session -------------------------------------------------------------------

  logSet(exerciseIndex: number, weightKg: number, reps: number): void {
    const day = this.current();
    const set = clampSet(weightKg, reps);
    if (!day || !set) return;
    const change = reduce.logSet(day, exerciseIndex, set.weight_kg, set.reps, newId, nowIso());
    if (!this.commitDay(change)) return;
    // Silent: the set chip is the feedback. The server's snapshot reconciles after sync.
    this.rewardSilently(SET_XP, SET_COINS);
  }

  updateSet(setId: string, patch: { weight_kg?: number; reps?: number }): void {
    const day = this.current();
    const set = day?.session?.exercises.flatMap((e) => e.sets).find((s) => s.id === setId);
    if (!day || !set) return;
    const valid = clampSet(patch.weight_kg ?? set.weight_kg, patch.reps ?? set.reps);
    if (!valid) return;
    const changed: { weight_kg?: number; reps?: number } = {};
    if (patch.weight_kg !== undefined && valid.weight_kg !== set.weight_kg) {
      changed.weight_kg = valid.weight_kg;
    }
    if (patch.reps !== undefined && valid.reps !== set.reps) changed.reps = valid.reps;
    if (Object.keys(changed).length === 0) return;
    this.commitDay(reduce.updateSet(day, setId, changed));
  }

  /**
   * Removed at once; the delete is queued after the Undo window, and the set's reward comes off
   * then. Undo puts the same set back in its place and queues nothing.
   */
  deleteSet(setId: string): void {
    const date = this.date;
    const day = this.current();
    const session = day?.session;
    const exercise = session?.exercises.find((e) => e.sets.some((s) => s.id === setId));
    if (!day || !session || !exercise) return;
    const position = exercise.sets.findIndex((s) => s.id === setId);
    const removed = exercise.sets[position];
    const change = reduce.deleteSet(day, setId);
    if (change.ops.length === 0) return;
    this.edits += 1;
    this.dirtyDates.add(date);
    this.putDay(change.day);
    this.defer(
      'Set removed',
      change.ops,
      () => {
        const now = this.days.get(date);
        if (!now?.session || now.session.id !== session.id) return;
        this.edits += 1;
        this.putDay(reduce.restoreSet(now, exercise.id, position, removed));
      },
      // The server takes the set's reward back with the delete.
      () => this.rewardSilently(-SET_XP, -SET_COINS),
    );
  }

  markDone(): void {
    const day = this.current();
    if (!day || day.session?.status === 'done') return;
    const change = reduce.markDone(day, newId, nowIso());
    if (!this.commitDay(change) || !change.day.session) return;
    this.skipRest();
    if (salo.heroProfile) {
      salo.applyRpgDelta(applyLocalReward(salo.heroProfile, SESSION_XP, SESSION_COINS));
    }
    const session = change.day.session;
    const changes = localWeightChanges(session, this.plainRoutines());
    if (changes.length > 0) {
      this.weightPrompt = { sessionId: session.id, routineName: session.routine_name, changes };
    }
  }

  /** The server takes the session's reward back on reopen (Mark Done grants it again). */
  reopen(): void {
    const day = this.current();
    if (day?.session?.status !== 'done') return;
    if (this.commitDay(reduce.reopen(day))) this.rewardSilently(-SESSION_XP, -SESSION_COINS);
  }

  addExercise(input: Omit<SessionExerciseInput, 'id' | 'source_routine_exercise_id'>): void {
    const day = this.current();
    const valid = clampExercise(input);
    if (!day || !valid) return;
    this.commitDay(reduce.addExercise(day, valid, newId, nowIso()));
  }

  updateExercise(index: number, patch: ExercisePatch): void {
    const day = this.current();
    const ex = day ? (day.session?.exercises ?? day.preview)[index] : undefined;
    if (!day || !ex) return;
    const valid = clampExercise({
      name: patch.name ?? ex.name,
      target_sets: patch.target_sets ?? ex.target_sets,
      target_reps: patch.target_reps ?? ex.target_reps,
      weight_kg: patch.weight_kg ?? ex.weight_kg,
      rest_sec: patch.rest_sec ?? ex.rest_sec,
    });
    if (!valid) return;
    const changed: ExercisePatch = {};
    if (patch.name !== undefined && valid.name !== ex.name) changed.name = valid.name;
    if (patch.target_sets !== undefined && valid.target_sets !== ex.target_sets) {
      changed.target_sets = valid.target_sets;
    }
    if (patch.target_reps !== undefined && valid.target_reps !== ex.target_reps) {
      changed.target_reps = valid.target_reps;
    }
    if (patch.weight_kg !== undefined && valid.weight_kg !== ex.weight_kg) {
      changed.weight_kg = valid.weight_kg;
    }
    if (patch.rest_sec !== undefined && valid.rest_sec !== ex.rest_sec) changed.rest_sec = valid.rest_sec;
    if (Object.keys(changed).length === 0) return;
    this.commitDay(reduce.updateExercise(day, index, changed, newId, nowIso()));
  }

  /** Removed at once; the delete is queued after the Undo window. */
  removeExercise(index: number): void {
    const date = this.date;
    let day = this.current();
    if (!day || !(day.session?.exercises ?? day.preview)[index]) return;
    if (!day.session) {
      // The start is queued now, so ops made during the Undo window find the session.
      const start = reduce.startSession(day, newId, nowIso());
      this.commitDay(start);
      day = start.day;
    }
    const sessionId = day.session!.id;
    const removed = day.session!.exercises[index];
    const change = reduce.removeExercise(day, index, newId, nowIso());
    this.edits += 1;
    this.dirtyDates.add(date);
    this.putDay(change.day);
    this.defer(`Removed ${removed.name}`, change.ops, () => {
      const now = this.days.get(date);
      if (!now?.session || now.session.id !== sessionId) return;
      const exercises = [...now.session.exercises];
      exercises.splice(Math.min(index, exercises.length), 0, removed);
      this.edits += 1;
      this.putDay({ ...now, session: { ...now.session, exercises } });
    });
  }

  saveWeights(): void {
    const prompt = $state.snapshot(this.weightPrompt);
    if (!prompt) return;
    this.weightPrompt = null;
    const { routines, op } = reduce.saveWeights(prompt.sessionId, prompt.changes, this.plainRoutines());
    this.setRoutines(routines);
    this.queue([op]);
  }

  // --- Rest timer -------------------------------------------------------------------

  /** Starts (or restarts) the timer and schedules its "Rest over" notification. */
  startRest(sec: number, nextName: string | null): void {
    if (!Number.isFinite(sec) || sec <= 0) return;
    const durationSec = Math.round(sec);
    this.setRest({ endAt: Date.now() + durationSec * 1000, durationSec, nextName });
  }

  /** Adds time to a running timer; a finished one starts again from now. */
  addRest(sec: number): void {
    const rest = this.rest;
    if (!rest || !Number.isFinite(sec) || sec <= 0) return;
    const now = Date.now();
    this.setRest(
      rest.endAt > now
        ? { ...rest, endAt: rest.endAt + sec * 1000, durationSec: rest.durationSec + sec }
        : { ...rest, endAt: now + sec * 1000, durationSec: sec },
    );
  }

  /** Shifts a running timer by `sec` (negative shortens it); one that would end now is skipped. */
  adjustRest(sec: number): void {
    const rest = this.rest;
    const now = Date.now();
    if (!rest || !Number.isFinite(sec) || rest.endAt <= now) return;
    const endAt = rest.endAt + sec * 1000;
    if (endAt <= now) return this.skipRest();
    this.setRest({ ...rest, endAt, durationSec: Math.max(1, rest.durationSec + sec) });
  }

  skipRest(): void {
    this.rest = null;
    try {
      localStorage.removeItem(REST_KEY);
    } catch {
      // Storage unavailable: the timer just does not outlive a reload.
    }
    void cancelRestNotification();
  }

  private setRest(rest: RestTimer) {
    this.rest = rest;
    try {
      localStorage.setItem(REST_KEY, JSON.stringify(rest));
    } catch {
      // Storage unavailable: the timer just does not outlive a reload.
    }
    void scheduleRestNotification(rest.endAt, rest.nextName);
  }

  /** A timer saved before a reload: still running, "Ready", or cleared 10 minutes after the end. */
  private restoreRestTimer() {
    let raw: string | null = null;
    let saved: unknown = null;
    try {
      raw = localStorage.getItem(REST_KEY);
      saved = JSON.parse(raw ?? 'null');
    } catch {
      saved = null;
    }
    const rest = restoreRest(saved, Date.now());
    if (!rest) {
      if (raw !== null) this.skipRest();
      return;
    }
    this.rest = rest;
    // A web timeout does not outlive the page; the native schedule is simply replaced.
    if (rest.endAt > Date.now()) void scheduleRestNotification(rest.endAt, rest.nextName);
  }

  // --- Day overrides ----------------------------------------------------------------

  async applyOverride(date: string, choice: OverrideChoice): Promise<void> {
    // The server refuses a bad date and skips a routine it does not hold as active.
    if (!isIsoDate(date) || (choice.kind === 'swap' && !isIsoDate(choice.other))) return;
    if (choice.kind === 'routine' && !this.routines.some((r) => r.id === choice.routine_id)) return;
    const live = this.capture();
    const plan = await this.planFor(date);
    const swapBack = choice.kind === 'swap' && choice.other === plan.swapped_with_date;
    const otherPlan =
      choice.kind === 'swap' && !swapBack && choice.other !== date
        ? await this.planFor(choice.other)
        : null;
    if (!live()) return;
    const ops = reduce.overrideOps(plan, choice);
    if (ops.length === 0) return;

    const overrides = $state.snapshot(this.overrides);
    const touched = [date];
    switch (choice.kind) {
      case 'routine':
        overrides[date] = { kind: 'routine', routine_id: choice.routine_id, swapped_with_date: null };
        break;
      case 'rest':
        overrides[date] = { kind: 'rest', routine_id: null, swapped_with_date: null };
        break;
      case 'swap':
        touched.push(choice.other);
        if (otherPlan) {
          const active = new Set(this.routines.map((r) => r.id));
          [overrides[date], overrides[choice.other]] = reduce.swapLocalOverrides(plan, otherPlan, active);
        } else {
          delete overrides[date];
          delete overrides[choice.other];
        }
        break;
      case 'reset':
        delete overrides[date];
        if (plan.swapped_with_date) {
          delete overrides[plan.swapped_with_date];
          touched.push(plan.swapped_with_date);
        }
        break;
    }
    this.edits += 1;
    this.queue(ops);
    this.setOverrides(overrides);
    for (const d of touched) {
      const day = this.days.get(d);
      if (day) this.putDay(this.replan(day, true));
    }
  }

  // --- Routines -----------------------------------------------------------------------

  createRoutine(input: { name: string; short_name?: string; weekdays: number[]; exercises: RoutineExerciseInput[] }): void {
    const routines = this.plainRoutines();
    const valid = this.validRoutinePatch(input, routines, null);
    if (!valid?.name) return;
    const { routine, op } = reduce.createRoutine(
      { name: valid.name, short_name: input.short_name, weekdays: input.weekdays, exercises: valid.exercises ?? [] },
      routines,
      newId,
      todayIsoDate(),
      nowIso(),
    );
    this.setRoutines([...routines, routine]);
    this.queue([op]);
  }

  updateRoutine(id: string, patch: RoutinePatch): void {
    const routines = this.plainRoutines();
    const routine = routines.find((r) => r.id === id);
    const valid = routine ? this.validRoutinePatch(patch, routines, id) : null;
    if (!routine || !valid || Object.keys(valid).length === 0) return;
    const { routine: next, op } = reduce.updateRoutine(routine, valid, todayIsoDate(), nowIso());
    this.setRoutines(routines.map((r) => (r.id === id ? next : r)));
    this.queue([op]);
  }

  toggleWeekday(id: string, weekday: number): void {
    const routine = this.routines.find((r) => r.id === id);
    if (!routine || !Number.isInteger(weekday) || weekday < 0 || weekday > 6) return;
    this.updateRoutine(id, { weekdays: toggledWeekdays(routine.weekdays, weekday) });
  }

  /** Removed at once; archived on the server after the Undo window (it cannot be un-archived). */
  deleteRoutine(id: string): void {
    const routines = this.plainRoutines();
    const routine = routines.find((r) => r.id === id);
    if (!routine) return;
    const op = reduce.deleteRoutineOp(id, todayIsoDate());
    this.setRoutines(routines.filter((r) => r.id !== id));
    this.defer(`Deleted ${routine.name}`, [op], () => {
      this.setRoutines([...this.plainRoutines(), routine]);
    });
  }

  moveRoutine(id: string, dir: -1 | 1): void {
    const routines = this.plainRoutines();
    const i = routines.findIndex((r) => r.id === id);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= routines.length) return;
    const ids = routines.map((r) => r.id);
    [ids[i], ids[j]] = [ids[j], ids[i]];
    const { routines: next, op } = reduce.reorderRoutines(routines, ids, todayIsoDate());
    this.setRoutines(next);
    this.queue([op]);
  }

  // --- Log ------------------------------------------------------------------------------

  /**
   * Shows the cached Log at once, then reads the server's (the 90 days to today, or with `extend`
   * the 90 days before `historyFrom`) only while nothing local waits to sync.
   */
  async loadHistory(extend = false): Promise<void> {
    const live = this.capture();
    const seq = ++this.historySeq;
    if (this.serverHistory === null) {
      const cached = cleanHistory(await getKvCache<unknown>(this.historyKey));
      if (!live()) return;
      if (cached && !this.historyFetched) {
        // Cardio logged while the cache was being read stays in front of it.
        const meanwhile = this.serverHistory as LogLists | null;
        const added = meanwhile?.cardio ?? [];
        const ids = new Set(added.map((c) => c.id));
        this.serverHistory = {
          sessions: meanwhile?.sessions.length ? meanwhile.sessions : cached.sessions,
          cardio: [...added, ...cached.cardio.filter((c) => !ids.has(c.id))],
        };
        if (cached.from && (this.historyFrom === null || cached.from < this.historyFrom)) {
          this.historyFrom = cached.from;
        }
      }
    }
    if (await this.hasLocalWork()) {
      if (!live()) return;
      // The cache may predate sets logged here in an earlier app session: lay every known day over it.
      for (const [date, day] of this.days) if (day.session) this.dirtyDates.add(date);
      this.serverHistory ??= { sessions: [], cardio: [] };
      this.showHistory();
      if (extend) salo.toast('Earlier history loads once your changes sync');
      return;
    }

    const today = todayIsoDate();
    const windowFrom = shiftIsoDate(today, -89);
    const base = this.historyFrom && this.historyFrom < windowFrom ? this.historyFrom : windowFrom;
    const range = extend
      ? { from: shiftIsoDate(base, -90), to: shiftIsoDate(base, -1) }
      : { from: windowFrom, to: today };
    const edits = this.edits;
    const historyEdits = this.historyEdits;
    this.showHistory();
    if (seq === this.historySeq) this.historyLoading = true;
    try {
      const fresh = await workoutsApi.getHistory({ ...range, today });
      if (!live()) return;
      if (this.historyEdits !== historyEdits) {
        // Changed here meanwhile, so this copy may be stale; the next sync reads it again.
        this.showHistory();
        return;
      }
      const old = this.serverHistory ?? { sessions: [], cardio: [] };
      const outside = (date: string) => date < range.from || date > range.to;
      this.serverHistory = {
        sessions: [...fresh.sessions, ...old.sessions.filter((s) => outside(s.date))],
        cardio: [...fresh.cardio, ...old.cardio.filter((c) => outside(c.logged_date))],
      };
      this.historyFetched = true;
      if (this.historyFrom === null || range.from < this.historyFrom) this.historyFrom = range.from;
      // The server holds every change made before the request: only later ones need laying over.
      if (!extend && this.edits === edits) {
        this.dirtyDates.clear();
        // Nothing waits to sync, so a delete the server refused shows again.
        this.deletedSessions.clear();
        this.deletedCardio.clear();
      }
      this.saveHistory();
    } catch {
      if (!live()) return;
      // Offline with nothing cached: an empty Log, not an endless "Loading".
      this.serverHistory ??= { sessions: [], cardio: [] };
      if (extend) salo.toast('Could not load earlier history');
    } finally {
      if (seq === this.historySeq) this.historyLoading = false;
    }
    this.showHistory();
  }

  /** The day for a date: from memory or the cache, else the server, else the local routines. */
  async dayFor(date: string): Promise<WorkoutDayResponse> {
    const live = this.capture();
    const known = this.days.get(date);
    if (known) return known;
    const stored = await getKvCache<WorkoutDayResponse>(this.dayKey(date));
    if (stored) {
      const cached = this.fromCache(stored);
      if (live() && !this.days.has(date)) this.days.set(date, cached);
      return this.days.get(date) ?? cached;
    }
    if (!(await this.hasLocalWork())) {
      const edits = this.edits;
      try {
        const fresh = await workoutsApi.getDay(date);
        if (live() && this.edits === edits) {
          this.recordPlan(fresh.plan);
          this.putDay(fresh);
        }
        return fresh;
      } catch {
        // Offline: resolve locally.
      }
    }
    return this.days.get(date) ?? this.localDay(date);
  }

  /**
   * Removed from the Log (and from its day) at once; `delete_session` is queued after the Undo
   * window. Undo puts the day back as it was, unless a new session started there meanwhile.
   */
  deleteSession(date: string, sessionId: string): void {
    if (this.deletedSessions.has(sessionId)) return;
    const summary = this.history?.sessions.find((s) => s.id === sessionId);
    const known = this.days.get(date)?.session;
    const name = known?.id === sessionId ? known.routine_name : summary?.routine_name;
    const user = this.user;
    this.historyEdits += 1;
    this.deletedSessions.add(sessionId);
    const restoreDay = this.dropSessionFromDay(date, sessionId);
    this.showHistory();

    const ops: QueuedOp[] = [{ op: 'delete_session', payload: { id: sessionId } }];
    this.defer(
      `Deleted ${name ?? 'session'} · ${formatFriendlyDate(date, todayIsoDate())}`,
      ops,
      () => {
        this.historyEdits += 1;
        this.deletedSessions.delete(sessionId);
        restoreDay();
        this.showHistory();
      },
      () => {
        // A sign-out flushes this before the reset: the next user's cache is not touched.
        if (!this.serverHistory || this.user !== user) return;
        this.serverHistory = {
          ...this.serverHistory,
          sessions: this.serverHistory.sessions.filter((s) => s.id !== sessionId),
        };
        this.saveHistory();
      },
    );
  }

  /** Cardio just logged from the Log, shown before the server lists it. */
  addCardioLocal(e: ExerciseEntryDto): void {
    this.historyEdits += 1;
    const old = this.serverHistory ?? { sessions: [], cardio: [] };
    this.serverHistory = { ...old, cardio: [e, ...old.cardio.filter((c) => c.id !== e.id)] };
    this.saveHistory();
    this.showHistory();
  }

  /** Removed from the Log at once; deleted (feeding the Diet budget too) after the Undo window. */
  deleteCardio(e: ExerciseEntryDto): void {
    if (this.deletedCardio.has(e.id)) return;
    const user = this.user;
    this.historyEdits += 1;
    this.deletedCardio.add(e.id);
    this.showHistory();
    this.defer(
      `Deleted ${e.activity_name}`,
      [],
      () => {
        this.historyEdits += 1;
        this.deletedCardio.delete(e.id);
        this.showHistory();
      },
      () => {
        salo.deleteExerciseEntryLocal(e);
        if (!this.serverHistory || this.user !== user) return;
        this.serverHistory = {
          ...this.serverHistory,
          cardio: this.serverHistory.cardio.filter((c) => c.id !== e.id),
        };
        this.saveHistory();
      },
    );
  }

  /**
   * The session leaves its day (in memory, else in the cache), which then shows its plan again.
   * Returns the undo: the day as it was, unless a new session started there meanwhile.
   */
  private dropSessionFromDay(date: string, sessionId: string): () => void {
    const strip = (day: WorkoutDayResponse) =>
      this.replan(reduce.deleteSession(day, []).day, false);
    const live = this.capture();
    const known = this.days.get(date);
    if (known) {
      if (known.session?.id !== sessionId) return () => {};
      this.edits += 1;
      this.putDay(strip(known));
      return () => {
        const now = this.days.get(date);
        if (!live() || !now || now.session) return;
        this.edits += 1;
        this.putDay(known);
      };
    }
    let stored: WorkoutDayResponse | undefined;
    const patched = getKvCache<WorkoutDayResponse>(this.dayKey(date)).then(async (day) => {
      if (!live() || this.days.has(date)) return;
      if (day?.session?.id !== sessionId || !this.deletedSessions.has(sessionId)) return;
      stored = day;
      await saveKvCache(this.dayKey(date), strip(this.fromCache(day)));
    });
    return () => {
      void patched.then(() => {
        if (!stored || !live() || this.days.has(date)) return;
        void saveKvCache(this.dayKey(date), stored);
      });
    };
  }

  private showHistory() {
    const server = this.serverHistory;
    if (!server) return;
    const from = this.historyFrom;
    const today = todayIsoDate();
    const local = [...this.dirtyDates]
      .filter((d) => (from === null || d >= from) && d <= today)
      .map((d) => this.days.get(d))
      .filter((d): d is WorkoutDayResponse => d !== undefined);
    this.history = {
      sessions: mergeHistory(server.sessions, local, [...this.deletedSessions]),
      cardio: server.cardio.filter((c) => !this.deletedCardio.has(c.id)),
    };
  }

  private saveHistory() {
    if (!this.serverHistory) return;
    void saveKvCache(this.historyKey, { ...this.serverHistory, from: this.historyFrom });
  }

  // --- Internals ------------------------------------------------------------------------

  /** A local XP and coin change with no toast; the server's snapshot reconciles after sync. */
  private rewardSilently(xp: number, coins: number) {
    const hero = salo.heroProfile;
    if (!hero) return;
    const d = applyLocalReward(hero, xp, coins);
    salo.heroProfile = {
      ...hero,
      level: d.level,
      xp: d.xp,
      xp_to_next: d.xp_to_next,
      coins: d.coins,
      hp: d.hp,
      max_hp: d.max_hp,
    };
  }

  private current(): WorkoutDayResponse | null {
    return this.days.get(this.date) ?? null;
  }

  private plainRoutines(): RoutineDto[] {
    return $state.snapshot(this.routines);
  }

  private showDay(date: string) {
    if (date === this.date) this.day = this.days.get(date) ?? null;
  }

  private putDay(day: WorkoutDayResponse, persist = true) {
    const date = day.plan.date;
    this.days.set(date, day);
    if (date === this.date) {
      this.day = day;
      const count = (day.session?.exercises ?? day.preview).length;
      if (this.focus >= count) this.focus = Math.max(0, count - 1);
    }
    if (persist) void saveKvCache(this.dayKey(date), day);
    if (this.dirtyDates.has(date)) this.showHistory();
  }

  /** Applies a reducer's result; false when it changed nothing. */
  private commitDay(change: reduce.DayChange): boolean {
    if (change.ops.length === 0) return false;
    this.edits += 1;
    this.dirtyDates.add(change.day.plan.date);
    this.putDay(change.day);
    this.queue(change.ops);
    return true;
  }

  /** New routines; unstarted days follow them (their plans only from today on). */
  private setRoutines(list: RoutineDto[]) {
    this.edits += 1;
    this.routines = sortRoutines(list);
    void saveKvCache(this.routinesKey, this.routines);
    const today = todayIsoDate();
    for (const day of [...this.days.values()]) {
      if (!day.session) this.putDay(this.replan(day, day.plan.date >= today));
    }
  }

  private setOverrides(next: Record<string, LocalOverride>) {
    this.overrides = next;
    void saveKvCache(this.overridesKey, next);
  }

  /** Keeps `overrides` in step with a plan the server sent. */
  private recordPlan(plan: DayPlanDto) {
    const known = this.overrides[plan.date];
    if (plan.source === 'override') {
      const next: LocalOverride = {
        kind: plan.kind === 'routine' ? 'routine' : 'rest',
        routine_id: plan.routine_id,
        swapped_with_date: plan.swapped_with_date,
      };
      if (
        known?.kind === next.kind &&
        known.routine_id === next.routine_id &&
        known.swapped_with_date === next.swapped_with_date
      ) {
        return;
      }
      this.setOverrides({ ...$state.snapshot(this.overrides), [plan.date]: next });
    } else if (known) {
      const next = $state.snapshot(this.overrides);
      delete next[plan.date];
      this.setOverrides(next);
    }
  }

  /** The day as the local routines and overrides say, for a date the server has not sent. */
  private localDay(date: string): WorkoutDayResponse {
    const plan = resolvePlanLocal(date, this.routines, this.overrides[date] ?? null);
    const routine =
      plan.kind === 'routine' ? this.routines.find((r) => r.id === plan.routine_id) : undefined;
    return {
      plan,
      status: planStatus(plan),
      session: null,
      preview: routine ? previewFromRoutine($state.snapshot(routine), []) : [],
    };
  }

  /** The day re-resolved from the local routines and overrides (see `replanDay`). */
  private replan(day: WorkoutDayResponse, resolvePlan: boolean): WorkoutDayResponse {
    return reduce.replanDay(
      day,
      this.plainRoutines(),
      $state.snapshot(this.overrides),
      resolvePlan,
    );
  }

  /**
   * A day read from IndexedDB, which an earlier app session may have cached before routine or
   * override changes that only re-planned the days then in memory.
   */
  private fromCache(day: WorkoutDayResponse): WorkoutDayResponse {
    return reduce.refreshCachedDay(
      day,
      this.plainRoutines(),
      $state.snapshot(this.overrides),
      todayIsoDate(),
    );
  }

  /**
   * The patch as the server accepts it (trimmed name, clamped exercises), or null when it would
   * refuse it: a bad name, an exercise without a name, or an exercise id that is empty, repeated
   * or used by another routine.
   */
  private validRoutinePatch(
    patch: RoutinePatch,
    routines: RoutineDto[],
    routineId: string | null,
  ): RoutinePatch | null {
    const valid: RoutinePatch = {};
    if (patch.name !== undefined) {
      const name = cleanName(patch.name);
      if (name === null) return null;
      valid.name = name;
    }
    if (patch.short_name !== undefined) valid.short_name = patch.short_name;
    if (patch.weekdays !== undefined) valid.weekdays = patch.weekdays;
    if (patch.exercises !== undefined) {
      const exercises: RoutineExerciseInput[] = [];
      for (const e of patch.exercises) {
        const ex = clampExercise({ ...e, id: e.id.trim() });
        if (!ex) return null;
        exercises.push(ex);
      }
      const ids = new Set(exercises.map((e) => e.id));
      const taken = routines
        .filter((r) => r.id !== routineId)
        .some((r) => r.exercises.some((e) => ids.has(e.id)));
      if (ids.has('') || ids.size !== exercises.length || taken) return null;
      valid.exercises = exercises;
    }
    return valid;
  }

  /** Whether local changes have not reached the server: deferred, being queued or queued. */
  private async hasLocalWork(): Promise<boolean> {
    if (this.deferred.size > 0) return true;
    await this.chain;
    return this.deferred.size > 0 || (await getQueueCount()) > 0;
  }

  private queue(ops: QueuedOp[]) {
    if (ops.length === 0) return;
    this.chain = this.chain.then(async () => {
      try {
        for (const { op, payload } of ops) await enqueueSyncOp(op, payload);
        salo.queuedCount = await getQueueCount();
        salo.scheduleSync(300);
      } catch {
        salo.toast('Could not save that change on this device');
      }
    });
  }

  /**
   * The change is applied already; its ops are queued (and `onCommit` runs) after the Undo window
   * unless Undo runs.
   */
  private defer(msg: string, ops: QueuedOp[], undo: () => void, onCommit?: () => void) {
    const key = ++this.deferredSeq;
    const commit = () => {
      const entry = this.deferred.get(key);
      if (!entry) return;
      clearTimeout(entry.timer);
      this.deferred.delete(key);
      this.queue(ops);
      onCommit?.();
    };
    this.deferred.set(key, { timer: setTimeout(commit, UNDO_MS), commit });
    salo.toast(msg, {
      undo: () => {
        const entry = this.deferred.get(key);
        if (!entry) return;
        clearTimeout(entry.timer);
        this.deferred.delete(key);
        undo();
      },
    });
  }

  private flushDeferred() {
    for (const { commit } of [...this.deferred.values()]) commit();
  }

  private listenForHide() {
    if (this.listening || typeof document === 'undefined') return;
    this.listening = true;
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'hidden') this.flushDeferred();
    });
    window.addEventListener('pagehide', () => this.flushDeferred());
  }
}

export const workouts = new WorkoutStore();
