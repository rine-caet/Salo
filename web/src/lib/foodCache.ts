// Takes foods out of the offline search cache, so a deleted food stops turning up in offline
// search, ingredient search and the barcode fallback. `offline.ts` owns the database and creates
// its stores; this opens it at whatever version it has, only deletes, and closes again.

import { openDB } from 'idb';
import type { FoodDto } from './types';

const DB_NAME = 'salo-offline-db';
const STORE = 'food_cache';

/** Drops these ids, plus every cached food `stale` picks (judged inside the same transaction). */
export async function dropCachedFoods(
  ids: Iterable<string>,
  stale?: (food: FoodDto) => boolean,
): Promise<void> {
  const drop = new Set(ids);
  if (typeof indexedDB === 'undefined' || (drop.size === 0 && !stale)) return;
  const db = await openDB(DB_NAME);
  try {
    if (!db.objectStoreNames.contains(STORE)) return;
    const tx = db.transaction(STORE, 'readwrite');
    if (stale) {
      for (const food of (await tx.store.getAll()) as FoodDto[]) {
        if (food && typeof food.id === 'string' && stale(food)) drop.add(food.id);
      }
    }
    await Promise.all([...[...drop].map((id) => tx.store.delete(id)), tx.done]);
  } finally {
    db.close();
  }
}
