import { openDB, type DBSchema, type IDBPDatabase } from 'idb';
import { api } from './api';
import type { DiaryDayResponse, FoodDto } from './types';

export type SyncOpType =
  | 'upsert_diary'
  | 'quick_add_diary'
  | 'patch_diary'
  | 'delete_diary'
  | 'upsert_exercise'
  | 'delete_exercise'
  | 'create_routine'
  | 'update_routine'
  | 'delete_routine'
  | 'reorder_routines'
  | 'set_day_override'
  | 'swap_days'
  | 'reset_day_override'
  | 'start_session'
  | 'complete_session'
  | 'reopen_session'
  | 'delete_session'
  | 'save_routine_weights'
  | 'add_session_exercise'
  | 'update_session_exercise'
  | 'delete_session_exercise'
  | 'log_set'
  | 'update_set'
  | 'delete_set'
  | 'log_weight'
  | 'create_tag'
  | 'delete_tag'
  | 'create_habit'
  | 'update_habit'
  | 'delete_habit'
  | 'score_habit'
  | 'create_task'
  | 'update_task'
  | 'delete_task'
  | 'toggle_task'
  | 'update_hero_avatar'
  | 'update_hero_settings'
  | 'put_preferences';

export interface SyncOpRecord {
  id?: number;
  op: SyncOpType;
  payload: Record<string, unknown>;
  created_at: string;
}

interface KvCacheRecord {
  key: string;
  value: unknown;
  updated_at: string;
}

interface SaloOfflineSchema extends DBSchema {
  diary_cache: {
    key: string;
    value: DiaryDayResponse;
  };
  food_cache: {
    key: string;
    value: FoodDto;
  };
  sync_queue: {
    key: number;
    value: SyncOpRecord;
  };
  kv_cache: {
    key: string;
    value: KvCacheRecord;
  };
}

let dbPromise: Promise<IDBPDatabase<SaloOfflineSchema>> | null = null;
let flushInFlight: Promise<{ synced: number; remaining: number }> | null = null;

function getDb() {
  if (!dbPromise) {
    dbPromise = openDB<SaloOfflineSchema>('salo-offline-db', 2, {
      upgrade(db) {
        if (!db.objectStoreNames.contains('diary_cache')) {
          db.createObjectStore('diary_cache', { keyPath: 'date' });
        }
        if (!db.objectStoreNames.contains('food_cache')) {
          db.createObjectStore('food_cache', { keyPath: 'id' });
        }
        if (!db.objectStoreNames.contains('sync_queue')) {
          db.createObjectStore('sync_queue', { keyPath: 'id', autoIncrement: true });
        }
        if (!db.objectStoreNames.contains('kv_cache')) {
          db.createObjectStore('kv_cache', { keyPath: 'key' });
        }
      },
    });
  }
  return dbPromise;
}

export async function saveKvCache<T>(key: string, value: T): Promise<void> {
  const db = await getDb();
  await db.put('kv_cache', {
    key,
    value: JSON.parse(JSON.stringify(value)),
    updated_at: new Date().toISOString(),
  });
}

export async function getKvCache<T>(key: string): Promise<T | undefined> {
  const db = await getDb();
  const row = await db.get('kv_cache', key);
  return row ? (row.value as T) : undefined;
}

export async function cacheDiaryDay(day: DiaryDayResponse): Promise<void> {
  const db = await getDb();
  await db.put('diary_cache', JSON.parse(JSON.stringify(day)));
}

export async function getCachedDiaryDay(date: string): Promise<DiaryDayResponse | undefined> {
  const db = await getDb();
  return db.get('diary_cache', date);
}

export async function cacheFoods(foods: FoodDto[]): Promise<void> {
  if (foods.length === 0) return;
  const db = await getDb();
  const tx = db.transaction('food_cache', 'readwrite');
  for (const food of foods) {
    await tx.store.put(JSON.parse(JSON.stringify(food)));
  }
  await tx.done;
}

export async function searchCachedFoods(query: string): Promise<FoodDto[]> {
  const db = await getDb();
  const all = await db.getAll('food_cache');
  const q = query.trim().toLowerCase();
  if (!q) return all.slice(0, 30);
  return all
    .filter(
      (f) =>
        f.name.toLowerCase().includes(q) ||
        (f.brand?.toLowerCase().includes(q) ?? false) ||
        f.barcode === q,
    )
    .slice(0, 30);
}

export async function enqueueSyncOp(
  op: SyncOpType,
  payload: Record<string, unknown>,
): Promise<void> {
  const db = await getDb();
  await db.add('sync_queue', {
    op,
    payload: JSON.parse(JSON.stringify(payload)),
    created_at: new Date().toISOString(),
  });
}

export async function getQueueCount(): Promise<number> {
  const db = await getDb();
  return db.count('sync_queue');
}

/** True while an op of this type is still waiting in the outbox. */
export async function hasQueuedOp(op: SyncOpType): Promise<boolean> {
  const db = await getDb();
  const items = await db.getAll('sync_queue');
  return items.some((item) => item.op === op);
}

export async function flushSyncQueue(): Promise<{ synced: number; remaining: number }> {
  if (flushInFlight) return flushInFlight;

  flushInFlight = (async () => {
    const db = await getDb();
    const items = await db.getAll('sync_queue');
    if (items.length === 0) {
      return { synced: 0, remaining: 0 };
    }

    const operations = items.map((item) => ({ op: item.op, ...item.payload }));
    const res = await api.syncBatch(operations);

    // Delete only the exact item IDs sent in this batch so ops queued concurrently stay safe.
    const tx = db.transaction('sync_queue', 'readwrite');
    for (const item of items) {
      if (item.id !== undefined) {
        await tx.store.delete(item.id);
      }
    }
    await tx.done;

    const remaining = await getQueueCount();
    return { synced: res.processed + res.skipped_duplicates, remaining };
  })();

  try {
    return await flushInFlight;
  } finally {
    flushInFlight = null;
  }
}
