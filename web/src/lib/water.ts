// Drinking water: sizes, figures and the per-day log behind the water store. Pure: the store
// passes in the queue, so tests can run it without Svelte.

import type { WaterEntryDto } from './types/water.ts';

export const CUP_ML = 150;
export const BOTTLE_ML = 500;
/** The most one entry may hold; the server refuses more. */
export const MAX_ENTRY_ML = 2000;
export const WATER_GOAL_RANGE = { min: 500, max: 6000 } as const;
export const GLASS_RANGE = { min: 50, max: 1000 } as const;

export function totalMl(entries: readonly { ml: number }[]): number {
  return entries.reduce((sum, e) => sum + e.ml, 0);
}

/** Litres with at most two decimals and no trailing zeros: 1250 → "1.25", 2000 → "2". */
export function litres(ml: number): string {
  return String(Math.round(ml / 10) / 100);
}

export function glassesToGo(totalMl: number, goalMl: number, glassMl: number): number {
  return Math.ceil(Math.max(0, goalMl - totalMl) / glassMl);
}

export function waterProgressText(totalMl: number, goalMl: number, glassMl: number): string {
  const n = glassesToGo(totalMl, goalMl, glassMl);
  if (n === 0) return 'Goal reached today';
  return n === 1 ? '1 more glass to go' : `${n} more glasses to go`;
}

/** Whole millilitres from 1 to 2000, as the server accepts. */
export function validEntryMl(n: number): boolean {
  return Number.isInteger(n) && n >= 1 && n <= MAX_ENTRY_ML;
}

/** The local clock time an entry was logged, as HH:MM; '' when the time cannot be read. */
export function entryTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}

export type WaterOp = 'add_water' | 'delete_water';

export interface WaterLogDeps {
  enqueue: (op: WaterOp, payload: Record<string, unknown>) => void | Promise<void>;
  newId?: () => string;
  now?: () => string;
  /** Called with the new days after every change, so a store can show them. */
  onChange?: (days: Record<string, WaterEntryDto[]>) => void;
}

export interface WaterLog {
  /** Each day's entries, oldest first, without hidden ones. */
  readonly days: Record<string, WaterEntryDto[]>;
  /** Newest first. */
  entriesFor(date: string): WaterEntryDto[];
  totalFor(date: string): number;
  /** Shows the entry now and queues it; returns its client id. Throws on a bad amount. */
  add(ml: number, date: string): string;
  /** Hides the entry now and queues the delete. Unknown ids change nothing. */
  remove(idOrUuid: string, date: string): void;
  /** Leaves the entry out of the day while its delete waits for the Undo window. */
  hide(idOrUuid: string, date: string): void;
  unhide(idOrUuid: string, date: string): void;
  /** Replaces the day with a server or cached copy. */
  setDay(date: string, entries: readonly WaterEntryDto[]): void;
  reset(): void;
}

const matches = (e: WaterEntryDto, id: string) => e.id === id || e.client_uuid === id;

export function createWaterLog(deps: WaterLogDeps): WaterLog {
  const newId = deps.newId ?? (() => crypto.randomUUID());
  const now = deps.now ?? (() => new Date().toISOString());
  let days: Record<string, WaterEntryDto[]> = {};
  /** Ids and client ids, so an entry stays hidden when the server copy replaces the local one. */
  let hidden = new Set<string>();
  const keys = (e: WaterEntryDto) => (e.client_uuid ? [e.id, e.client_uuid] : [e.id]);
  const isHidden = (e: WaterEntryDto) => keys(e).some((k) => hidden.has(k));
  let visible: Record<string, WaterEntryDto[]> = {};
  const emit = () => {
    visible = Object.fromEntries(
      Object.entries(days).map(([d, list]) => [d, list.filter((e) => !isHidden(e))]),
    );
    deps.onChange?.(visible);
  };
  const commit = (date: string, entries: WaterEntryDto[]) => {
    days = { ...days, [date]: entries };
    emit();
  };
  const find = (idOrUuid: string, date: string) => (days[date] ?? []).find((e) => matches(e, idOrUuid));
  return {
    get days() {
      return visible;
    },
    entriesFor: (date) => [...(visible[date] ?? [])].reverse(),
    totalFor: (date) => totalMl(visible[date] ?? []),
    add(ml, date) {
      if (!validEntryMl(ml)) throw new RangeError(`water entry must be 1 to ${MAX_ENTRY_ML} ml`);
      const id = newId();
      const created_at = now();
      commit(date, [...(days[date] ?? []), { id, client_uuid: id, date, ml, created_at }]);
      // The logged time travels with it: one synced later still shows when it was drunk.
      void deps.enqueue('add_water', { client_uuid: id, date, ml, created_at });
      return id;
    },
    remove(idOrUuid, date) {
      const target = find(idOrUuid, date);
      if (!target) return;
      hidden = new Set([...hidden].filter((k) => !keys(target).includes(k)));
      commit(date, (days[date] ?? []).filter((e) => e !== target));
      void deps.enqueue('delete_water', { id: target.client_uuid ?? target.id });
    },
    hide(idOrUuid, date) {
      const target = find(idOrUuid, date);
      if (!target || isHidden(target)) return;
      hidden = new Set([...hidden, ...keys(target)]);
      emit();
    },
    unhide(idOrUuid, date) {
      const target = find(idOrUuid, date);
      if (!target || !isHidden(target)) return;
      hidden = new Set([...hidden].filter((k) => !keys(target).includes(k)));
      emit();
    },
    setDay(date, entries) {
      const sorted = [...entries].sort((a, b) => a.created_at.localeCompare(b.created_at));
      commit(date, sorted);
    },
    reset() {
      days = {};
      hidden = new Set();
      emit();
    },
  };
}
