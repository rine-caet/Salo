import { openDB, type DBSchema, type IDBPDatabase } from 'idb';
import { api } from './api';
import {
  appendRejected,
  ownedBy,
  sortBatchOutcome,
  supersededIds,
  type RejectedOp,
} from './outbox';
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
  | 'update_custom_food'
  | 'create_custom_food'
  | 'delete_custom_food'
  | 'copy_food'
  | 'create_recipe'
  | 'update_recipe'
  | 'delete_recipe'
  | 'save_pantry_item'
  | 'unsave_pantry_item'
  | 'update_weight'
  | 'delete_weight'
  | 'create_milestone'
  | 'update_milestone'
  | 'delete_milestone'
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
  | 'save_recap_note'
  | 'save_journal'
  | 'add_water'
  | 'delete_water'
  | 'claim_hearth'
  | 'update_tapestry'
  | 'update_hero_avatar'
  | 'update_hero_settings'
  | 'put_preferences';

export interface SyncOpRecord {
  id?: number;
  op: SyncOpType;
  payload: Record<string, unknown>;
  created_at: string;
  /**
   * The user the op was queued for (`setOutboxUser`). Missing on ops queued by 0.1.x and null
   * on ops queued before anyone signed in: the next user to sync adopts those.
   */
  user_id?: string | null;
  /** A newer op with the same key replaces this one while both wait (`enqueueSyncOp`). */
  replace_key?: string;
}

/** What a flush did. */
export interface FlushResult {
  /** Ops the server applied, or skipped as already applied. */
  synced: number;
  /** This user's ops still waiting: queued during the flush, or all of them if it failed. */
  remaining: number;
  /** Ops the server refused: moved to the `sync_rejected` record and never sent again. */
  rejected: number;
}

/** The kv_cache key of the record of refused ops (see `RejectedOp`). */
export const SYNC_REJECTED_KEY = 'sync_rejected';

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
let flushInFlight: { userId: string; promise: Promise<FlushResult> } | null = null;
let outboxUser: string | null = null;
// Ops handed to enqueueSyncOp and not yet written: counted as queued, so a load that checks
// the queue right after a tap still sees the tap's op.
let enqueuesInFlight = 0;

/**
 * The user the outbox works for. Ops queued from now on are stamped with this id, and
 * `getQueueCount`, `hasQueuedOp` and `flushSyncQueue` see only this user's ops (and unstamped
 * ones). The store sets it when a user signs in and leaves it after sign-out, so an op that
 * arrives late from the old account stays that account's.
 */
export function setOutboxUser(userId: string | null): void {
  outboxUser = userId;
}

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

/** Queues an op for the outbox user (`setOutboxUser`). */
export async function enqueueSyncOp(
  op: SyncOpType,
  payload: Record<string, unknown>,
  opts: { replaceKey?: string } = {},
): Promise<void> {
  enqueuesInFlight += 1;
  try {
    const db = await getDb();
    const record: SyncOpRecord = {
      op,
      payload: JSON.parse(JSON.stringify(payload)),
      created_at: new Date().toISOString(),
      user_id: outboxUser,
    };
    if (opts.replaceKey === undefined) {
      await db.add('sync_queue', record);
    } else {
      // One op per key waits in the outbox: the newer replaces the older in one transaction.
      record.replace_key = opts.replaceKey;
      const tx = db.transaction('sync_queue', 'readwrite');
      for (const id of supersededIds(await tx.store.getAll(), opts.replaceKey, outboxUser)) {
        await tx.store.delete(id);
      }
      await tx.store.add(record);
      await tx.done;
    }
  } finally {
    enqueuesInFlight -= 1;
  }
}

async function queuedOpsOf(userId: string | null): Promise<SyncOpRecord[]> {
  const db = await getDb();
  return (await db.getAll('sync_queue')).filter((item) => ownedBy(item, userId));
}

/** The user's ops waiting in the outbox (by default the outbox user's, ops being written included). */
export async function getQueueCount(userId: string | null = outboxUser): Promise<number> {
  const writing = userId === outboxUser ? enqueuesInFlight : 0;
  return (await queuedOpsOf(userId)).length + writing;
}

/** True while an op of this type is still waiting in the outbox user's queue. */
export async function hasQueuedOp(op: SyncOpType): Promise<boolean> {
  return (await queuedOpsOf(outboxUser)).some((item) => item.op === op);
}

/** True while an op with this replace key is still waiting in the outbox user's queue. */
export async function hasQueuedKey(replaceKey: string): Promise<boolean> {
  return (await queuedOpsOf(outboxUser)).some((item) => item.replace_key === replaceKey);
}

/** Drops the user's waiting ops (unstamped ones count as theirs); returns how many. */
export async function dropQueuedOps(userId: string): Promise<number> {
  const db = await getDb();
  const tx = db.transaction('sync_queue', 'readwrite');
  let dropped = 0;
  for (const item of await tx.store.getAll()) {
    if (item.id !== undefined && ownedBy(item, userId)) {
      await tx.store.delete(item.id);
      dropped += 1;
    }
  }
  await tx.done;
  return dropped;
}

/** The user's refused ops, oldest first. */
export async function getSyncRejected(userId: string | null = outboxUser): Promise<RejectedOp[]> {
  const list = await getKvCache<RejectedOp[]>(SYNC_REJECTED_KEY);
  return Array.isArray(list) ? list.filter((e) => e.user_id === userId) : [];
}

/** Forgets the user's refused ops. */
export async function clearSyncRejected(userId: string): Promise<void> {
  const list = await getKvCache<RejectedOp[]>(SYNC_REJECTED_KEY);
  if (!Array.isArray(list)) return;
  await saveKvCache(
    SYNC_REJECTED_KEY,
    list.filter((e) => e.user_id !== userId),
  );
}

/**
 * Clears what this device keeps for the signed-in user: cached diary days, foods, and every
 * kv_cache key (quests snapshot, weights, stats, and the tab stores' keys) except
 * `sync_rejected`, whose entries are stamped per user and must outlive sign-out. The outbox is
 * left alone.
 */
export async function clearLocalCaches(): Promise<void> {
  const db = await getDb();
  const tx = db.transaction(['diary_cache', 'food_cache', 'kv_cache'], 'readwrite');
  const kv = tx.objectStore('kv_cache');
  const keys = (await kv.getAllKeys()).filter((key) => key !== SYNC_REJECTED_KEY);
  await Promise.all([
    tx.objectStore('diary_cache').clear(),
    tx.objectStore('food_cache').clear(),
    ...keys.map((key) => kv.delete(key)),
    tx.done,
  ]);
}

/**
 * Sends the user's waiting ops (by default the outbox user's) in one batch, with the stored
 * session's token: call it only for the user that token belongs to. Unstamped ops are stamped
 * with the user first. After a 2xx answer every sent op leaves the queue; the ones the server
 * refused go to the `sync_rejected` record in the same transaction. Rejects when the batch
 * fails as a whole (offline, 5xx), leaving the queue as it was.
 */
export async function flushSyncQueue(userId: string | null = outboxUser): Promise<FlushResult> {
  if (!userId) return { synced: 0, remaining: await getQueueCount(userId), rejected: 0 };
  while (flushInFlight) {
    if (flushInFlight.userId === userId) return flushInFlight.promise;
    await flushInFlight.promise.catch(() => undefined);
  }
  const promise = flushFor(userId);
  flushInFlight = { userId, promise };
  try {
    return await promise;
  } finally {
    if (flushInFlight?.promise === promise) flushInFlight = null;
  }
}

async function flushFor(userId: string): Promise<FlushResult> {
  const db = await getDb();

  // Ops queued by 0.1.x or before anyone signed in carry no user: this user adopts them.
  const adopt = db.transaction('sync_queue', 'readwrite');
  const items: SyncOpRecord[] = [];
  for (const item of await adopt.store.getAll()) {
    if (!ownedBy(item, userId)) continue;
    if (item.user_id == null) {
      item.user_id = userId;
      await adopt.store.put(item);
    }
    items.push(item);
  }
  await adopt.done;
  if (items.length === 0) return { synced: 0, remaining: 0, rejected: 0 };

  const res = await api.syncBatch(items.map((item) => ({ op: item.op, ...item.payload })));
  const errors = Array.isArray(res.errors) ? res.errors : [];
  const outcome = sortBatchOutcome(items, errors);
  const now = new Date().toISOString();
  const refused: RejectedOp[] = [
    ...outcome.rejected.map(({ op, error, ambiguous }) => ({
      op: op.op,
      payload: op.payload,
      error,
      ...(ambiguous ? { ambiguous } : {}),
      user_id: userId,
      queued_at: op.created_at,
      rejected_at: now,
    })),
    ...outcome.unmatched.map((error) => ({
      op: null,
      payload: null,
      error,
      user_id: userId,
      queued_at: null,
      rejected_at: now,
    })),
  ];

  // Delete only the exact ops sent in this batch, so ops queued meanwhile stay. The refused
  // ones are recorded in the same transaction, so none can vanish without a trace.
  const tx = db.transaction(['sync_queue', 'kv_cache'], 'readwrite');
  const queue = tx.objectStore('sync_queue');
  for (const item of items) {
    if (item.id !== undefined) await queue.delete(item.id);
  }
  if (refused.length > 0) {
    const kv = tx.objectStore('kv_cache');
    const row = await kv.get(SYNC_REJECTED_KEY);
    const kept = Array.isArray(row?.value) ? (row.value as RejectedOp[]) : [];
    await kv.put({
      key: SYNC_REJECTED_KEY,
      value: JSON.parse(JSON.stringify(appendRejected(kept, refused))),
      updated_at: now,
    });
  }
  await tx.done;

  return {
    synced: res.processed + res.skipped_duplicates,
    remaining: await getQueueCount(userId),
    rejected: errors.length,
  };
}
