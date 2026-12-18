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

export type WaterOp = 'add_water' | 'delete_water';

export interface WaterLogDeps {
  enqueue: (op: WaterOp, payload: Record<string, unknown>) => void | Promise<void>;
  newId?: () => string;
  now?: () => string;
  /** Called with the new days after every change, so a store can show them. */
  onChange?: (days: Record<string, WaterEntryDto[]>) => void;
}

export interface WaterLog {
  readonly days: Record<string, WaterEntryDto[]>;
  /** Newest first. */
  entriesFor(date: string): WaterEntryDto[];
  totalFor(date: string): number;
  /** Shows the entry now and queues it; returns its client id. Throws on a bad amount. */
  add(ml: number, date: string): string;
  /** Hides the entry now and queues the delete. Unknown ids change nothing. */
  remove(idOrUuid: string, date: string): void;
  /** Replaces the day with a server or cached copy. */
  setDay(date: string, entries: readonly WaterEntryDto[]): void;
  reset(): void;
}

const matches = (e: WaterEntryDto, id: string) => e.id === id || e.client_uuid === id;

export function createWaterLog(deps: WaterLogDeps): WaterLog {
  const newId = deps.newId ?? (() => crypto.randomUUID());
  const now = deps.now ?? (() => new Date().toISOString());
  let days: Record<string, WaterEntryDto[]> = {};
  const commit = (date: string, entries: WaterEntryDto[]) => {
    days = { ...days, [date]: entries };
    deps.onChange?.(days);
  };
  return {
    get days() {
      return days;
    },
    entriesFor: (date) => [...(days[date] ?? [])].reverse(),
    totalFor: (date) => totalMl(days[date] ?? []),
    add(ml, date) {
      if (!validEntryMl(ml)) throw new RangeError(`water entry must be 1 to ${MAX_ENTRY_ML} ml`);
      const id = newId();
      commit(date, [...(days[date] ?? []), { id, client_uuid: id, date, ml, created_at: now() }]);
      void deps.enqueue('add_water', { client_uuid: id, date, ml });
      return id;
    },
    remove(idOrUuid, date) {
      const entries = days[date] ?? [];
      const target = entries.find((e) => matches(e, idOrUuid));
      if (!target) return;
      commit(date, entries.filter((e) => e !== target));
      void deps.enqueue('delete_water', { id: target.client_uuid ?? target.id });
    },
    setDay(date, entries) {
      const sorted = [...entries].sort((a, b) => a.created_at.localeCompare(b.created_at));
      commit(date, sorted);
    },
    reset() {
      days = {};
      deps.onChange?.(days);
    },
  };
}
