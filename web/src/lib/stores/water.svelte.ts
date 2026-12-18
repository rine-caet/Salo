import { untrack } from 'svelte';
import { waterApi } from '../api/water';
import { currentDay } from '../currentDay.svelte';
import { getKvCache, hasQueuedOp, saveKvCache } from '../offline';
import { salo } from '../state.svelte';
import { undoQueue } from './undo';
import type { WaterEntryDto } from '../types/water';
import { createWaterLog, totalMl } from '../water';

// Device key (kv_cache), wiped with the rest of kv_cache on sign-out or an account switch.
const dayKey = (date: string) => `water:${date}`;

async function waterQueued(): Promise<boolean> {
  try {
    return (await hasQueuedOp('add_water')) || (await hasQueuedOp('delete_water'));
  } catch {
    return false;
  }
}

/**
 * Water drunk per local day. Adds and removes show at once and go through the outbox; a server
 * read never replaces a day while this device has water changes waiting to sync. The water
 * reward reaches the hero with the reload that follows every sync.
 */
class WaterStore {
  days = $state<Record<string, WaterEntryDto[]>>({});
  /** Bumped by every add or remove, so a read that started earlier cannot undo it. */
  private edits = 0;
  private log = createWaterLog({
    enqueue: (op, payload) => salo.commitMutation(op, payload),
    onChange: (days) => {
      this.days = days;
    },
  });

  constructor() {
    salo.onUserReset(() => this.reset());
  }

  reset(): void {
    this.edits = 0;
    this.log.reset();
  }

  /** Newest first. */
  entriesFor(date: string): WaterEntryDto[] {
    return [...(this.days[date] ?? [])].reverse();
  }

  totalFor(date: string): number {
    return totalMl(this.days[date] ?? []);
  }

  /**
   * Shows this device's copy of the day first, then the server's. Nothing here is read
   * reactively: an effect that calls `load` must not re-run when the reply lands, or it would
   * fetch the day again and again.
   */
  async load(date: string): Promise<void> {
    const live = salo.captureSession();
    const before = this.edits;
    if (untrack(() => this.days[date]) === undefined) {
      const cached = await getKvCache<WaterEntryDto[]>(dayKey(date)).catch(() => undefined);
      if (live() && this.edits === before && Array.isArray(cached)) this.log.setDay(date, cached);
    }
    try {
      const server = await waterApi.get(date);
      if (!live() || this.edits !== before || (await waterQueued())) return;
      // A change made while the queue was being read is newer too.
      if (this.edits !== before) return;
      this.log.setDay(date, server.entries);
      void saveKvCache(dayKey(date), server.entries).catch(() => {});
    } catch {
      // offline or an older server: keep what is shown
    }
  }

  /** Logs `ml` on `date` (today by default); returns the entry's client id, for Undo. */
  add(ml: number, date: string = currentDay.value): string {
    this.edits += 1;
    const id = this.log.add(ml, date);
    this.persist(date);
    return id;
  }

  remove(idOrUuid: string, date: string): void {
    this.edits += 1;
    this.log.remove(idOrUuid, date);
    this.persist(date);
  }

  /**
   * Hides the entry now; the delete queues when the Undo window closes, never if undone.
   * Returns the Undo for the toast.
   */
  removeLater(idOrUuid: string, date: string): () => void {
    this.log.hide(idOrUuid, date);
    return undoQueue.schedule(
      () => this.remove(idOrUuid, date),
      () => this.log.unhide(idOrUuid, date),
    );
  }

  private persist(date: string): void {
    void saveKvCache(dayKey(date), this.days[date] ?? []).catch(() => {});
  }
}

export const water = new WaterStore();
