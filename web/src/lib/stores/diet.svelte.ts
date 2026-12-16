// The Diet tab's store. Every write changes the local day first, then queues its sync op
// through `salo.commitMutation`; deletes wait out the Undo window before they queue.

import { api } from '../api';
import {
  applyEntryPatch,
  measureFor,
  recalcSummary,
  scaleNutrients,
  sortChronological,
  unitLabel,
} from '../diet';
import { cacheDiaryDay, getCachedDiaryDay, getKvCache, saveKvCache } from '../offline';
import { salo } from '../state.svelte';
import type { DiaryDayResponse, DiarySummaryDto, FoodDto, MealSlot } from '../types';
import type { DietEntry, EntryPatch, Macros, PortionUnit, ServingOption } from '../types/diet';
import { shiftIsoDate } from '../units';
import { undoQueue } from './undo';

const FOOD_INDEX_KEY = 'diet_food_index';

/** The keys a row can be known by: its server id and the id its client gave it. */
function keysOf(entry: DietEntry): string[] {
  return entry.client_uuid ? [entry.id, entry.client_uuid] : [entry.id];
}

function matches(entry: DietEntry, keys: Set<string> | string[]): boolean {
  const set = keys instanceof Set ? keys : new Set(keys);
  return set.has(entry.id) || (entry.client_uuid !== null && set.has(entry.client_uuid));
}

function fallbackTargetKcal(): number {
  return salo.targets?.target_kcal ?? 0;
}

export class DietStore {
  /** Ids of rows hidden while their Undo window runs. */
  pendingDeletes = $state<Set<string>>(new Set());

  /** Foods by id, so the entry sheet can change an entry's unit; also kept offline. */
  private foodIndex = $state.raw<Record<string, FoodDto>>({});
  private foodIndexRestored = false;

  #entries = $derived.by<DietEntry[]>(() => {
    const day = salo.diary;
    if (!day) return [];
    const hidden = this.pendingDeletes;
    return sortChronological((day.entries as DietEntry[]).filter((e) => !matches(e, hidden)));
  });

  #summary = $derived.by<DiarySummaryDto | null>(() => {
    const day = salo.diary;
    if (!day) return null;
    return recalcSummary({ ...day, entries: this.#entries }, fallbackTargetKcal());
  });

  /** The shown day's rows, oldest first, without the ones waiting to be deleted. */
  get entries(): DietEntry[] {
    return this.#entries;
  }

  /** The shown day's totals over `entries` (and the day's exercise). */
  get summary(): DiarySummaryDto | null {
    return this.#summary;
  }

  rememberFoods(foods: FoodDto[]) {
    if (foods.length === 0) return;
    const next = { ...this.foodIndex };
    for (const food of foods) next[food.id] = food;
    this.foodIndex = next;
    void saveKvCache(FOOD_INDEX_KEY, next).catch(() => {});
  }

  findFood(id: string | null): FoodDto | null {
    return id ? (this.foodIndex[id] ?? null) : null;
  }

  /** The offline copy first, then the server's recent foods (skipped quietly when offline). */
  async ensureFoodIndex() {
    // An answer that lands after sign-out or an account switch belongs to the old account.
    const live = salo.captureSession();
    if (!this.foodIndexRestored) {
      this.foodIndexRestored = true;
      try {
        const cached = await getKvCache<Record<string, FoodDto>>(FOOD_INDEX_KEY);
        if (!live()) return;
        if (cached) {
          const hadNewer = Object.keys(this.foodIndex).length > 0;
          this.foodIndex = { ...cached, ...this.foodIndex };
          if (hadNewer) void saveKvCache(FOOD_INDEX_KEY, this.foodIndex).catch(() => {});
        }
      } catch {
        // no offline copy
      }
    }
    try {
      const recent = await api.recentFoods();
      if (!live()) return;
      this.rememberFoods(recent);
    } catch {
      // offline: the cached index stands
    }
  }

  /** Forgets the signed-in user's rows and foods (sign-out or another account; see `onUserReset`). */
  reset() {
    this.pendingDeletes = new Set();
    this.foodIndex = {};
    this.foodIndexRestored = false;
  }

  logFood(a: {
    date: string;
    meal: MealSlot;
    food: FoodDto;
    amount: number;
    unit: PortionUnit;
    serving: ServingOption | null;
  }) {
    const id = crypto.randomUUID();
    const unit = measureFor(a.unit, a.serving);
    const portion_label = unitLabel(a.unit, a.serving);
    const s = scaleNutrients(a.food.nutrients_per_100, a.amount, unit);
    const entry: DietEntry = {
      id,
      client_uuid: id,
      logged_date: a.date,
      meal_slot: a.meal,
      food_id: a.food.id,
      food_name: a.food.name,
      food_source: a.food.source,
      portion_label,
      amount: a.amount,
      gram_weight: s.grams,
      kcal: s.kcal,
      protein_g: s.protein_g,
      carbs_g: s.carbs_g,
      fat_g: s.fat_g,
      fiber_g: s.fiber_g,
      sugar_g: s.sugar_g,
      sodium_mg: s.sodium_mg,
      portion_unit: a.unit,
      macros_overridden: false,
      created_at: new Date().toISOString(),
    };
    const payload = {
      client_uuid: id,
      logged_date: a.date,
      meal_slot: a.meal,
      food_id: a.food.id,
      portion_label,
      amount: a.amount,
      unit,
      portion_unit: a.unit,
    };
    salo.logDiaryEntryOptimistic(entry, payload);
    this.rememberFoods([a.food]);
  }

  quickAdd(a: { date: string; meal: MealSlot; label: string | null } & Macros) {
    const id = crypto.randomUUID();
    const label = a.label?.trim() || null;
    const entry: DietEntry = {
      id,
      client_uuid: id,
      logged_date: a.date,
      meal_slot: a.meal,
      food_id: null,
      food_name: label ?? 'Quick Add',
      food_source: 'quick_add',
      portion_label: 'Quick Add',
      amount: 1,
      gram_weight: 0,
      kcal: a.kcal,
      protein_g: a.protein_g,
      carbs_g: a.carbs_g,
      fat_g: a.fat_g,
      fiber_g: 0,
      sugar_g: 0,
      sodium_mg: 0,
      portion_unit: null,
      macros_overridden: false,
      created_at: new Date().toISOString(),
    };
    salo.logQuickAddOptimistic(entry, {
      client_uuid: id,
      logged_date: a.date,
      meal_slot: a.meal,
      label,
      kcal: a.kcal,
      protein_g: a.protein_g,
      carbs_g: a.carbs_g,
      fat_g: a.fat_g,
    });
  }

  patchEntry(entry: DietEntry, patch: EntryPatch) {
    if (Object.keys(patch).length === 0) return;
    const next = applyEntryPatch(entry, patch, this.findFood(entry.food_id));
    const day = salo.diary;
    if (day && day.date === entry.logged_date) {
      const keys = keysOf(entry);
      // The row may have taken its server id since the sheet opened: it keeps that id.
      day.entries = day.entries.map((e) => (matches(e, keys) ? { ...next, id: e.id } : e));
      day.summary = recalcSummary(day, fallbackTargetKcal());
      void cacheDiaryDay(day);
    }
    void salo.commitMutation('patch_diary', { id: entry.client_uuid ?? entry.id, ...patch });
  }

  /** Hides the row now; the delete queues when the Undo window closes, never if undone. */
  deleteEntry(entry: DietEntry) {
    const keys = keysOf(entry);
    this.pendingDeletes = new Set([...this.pendingDeletes, ...keys]);
    const unhide = () => {
      const next = new Set(this.pendingDeletes);
      for (const k of keys) next.delete(k);
      this.pendingDeletes = next;
    };
    const undo = undoQueue.schedule(
      () => {
        void this.removeLocal(entry, keys);
        unhide();
        void salo.commitMutation('delete_diary', { id: entry.client_uuid ?? entry.id });
      },
      unhide,
    );
    salo.toast(`Removed ${entry.food_name}`, { undo });
  }

  /** Drops the row from its day, whether that day is on screen or only cached. */
  private async removeLocal(entry: DietEntry, keys: string[]) {
    const drop = (day: DiaryDayResponse) => {
      day.entries = day.entries.filter((e) => !matches(e, keys));
      day.summary = recalcSummary(day, fallbackTargetKcal());
    };
    const shown = salo.diary;
    if (shown && shown.date === entry.logged_date) {
      drop(shown);
      await cacheDiaryDay(shown);
      return;
    }
    const live = salo.captureSession();
    const cached = await getCachedDiaryDay(entry.logged_date);
    if (cached && live()) {
      drop(cached);
      await cacheDiaryDay(cached);
    }
  }

  /** Server-side copy of the day before into the shown day; needs a connection. */
  async copyYesterday() {
    const to = salo.activeDate;
    const from = shiftIsoDate(to, -1);
    // Waiting changes go first, so the copy sees them and the reload below is not skipped.
    if (salo.queuedCount > 0) await salo.syncNow(true);
    try {
      const res = await api.copyDay(from, to);
      if (res.copied > 0) {
        if (salo.activeDate === to) await salo.loadDiary(to);
        salo.toast(`Copied ${res.copied} item${res.copied === 1 ? '' : 's'} from yesterday`);
      } else {
        salo.toast('Nothing logged yesterday to copy');
      }
    } catch {
      salo.toast('Copying requires server connection');
    }
  }
}

export const diet = new DietStore();
salo.onUserReset(() => diet.reset());
