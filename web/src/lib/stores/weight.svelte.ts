// The Weight tab's store: every weigh-in and milestone. Each write changes the local copy first,
// then queues its sync op through `salo.commitMutation`; deletes wait out the Undo window.

import { weightApi } from '../api/weight';
import { getKvCache, getQueueCount, saveKvCache } from '../offline';
import { loadServerCopy } from '../outbox';
import { salo } from '../state.svelte';
import type { WeightLogDto } from '../types';
import type { MilestoneDto, WeightPoint } from '../types/weight';
import { formatWeight, todayIsoDate } from '../units';
import {
  dayLabel,
  latestPerDate,
  normalizeMilestones,
  normalizeWeightLogs,
  noteOnDate,
  upsertLocalWeigh,
} from '../weight';
import { flushWaiting, undoQueue } from './undo';

const LOGS_KEY = 'weights_all';
const MILESTONES_KEY = 'milestones_cache';
/** 0.1.x kept the last 90 days here; read once when there is no newer copy. */
const LEGACY_LOGS_KEY = 'weights_cache';

/** The keys a weigh-in can be known by: its server id and the id its client gave it. */
function keysOf(l: WeightLogDto): string[] {
  return l.client_uuid && l.client_uuid !== l.id ? [l.id, l.client_uuid] : [l.id];
}

/** Whether the weigh-in is known by one of `keys` (its server id or its client id). */
function knownBy(l: WeightLogDto, keys: Set<string>): boolean {
  return keys.has(l.id) || (l.client_uuid !== null && keys.has(l.client_uuid));
}

/** Cached rows first, then any made here before the cache was read, each id once. */
function mergeById<T extends { id: string }>(cached: T[], local: T[]): T[] {
  const ids = new Set(local.map((x) => x.id));
  return [...cached.filter((x) => !ids.has(x.id)), ...local];
}

function imperial(): boolean {
  return salo.profile?.unit_system === 'imperial';
}

export class WeightStore {
  logs = $state<WeightLogDto[]>([]);
  milestones = $state<MilestoneDto[]>([]);
  /** Ids of weigh-ins and milestones hidden while their Undo window runs. */
  pendingDeletes = $state<Set<string>>(new Set());

  #restored = false;
  #loading: Promise<void> | null = null;
  /** Bumped by every local change, so an answer that left before it is not applied over it. */
  #edits = 0;

  #points = $derived.by<WeightPoint[]>(() => {
    const hidden = this.pendingDeletes;
    return latestPerDate(this.logs.filter((l) => !knownBy(l, hidden)));
  });

  #shownMilestones = $derived.by<MilestoneDto[]>(() => {
    const hidden = this.pendingDeletes;
    return this.milestones.filter((m) => !hidden.has(m.id));
  });

  /** One point per date (its latest weigh-in), oldest first, without those waiting to be deleted. */
  get points(): WeightPoint[] {
    return this.#points;
  }

  /** Milestones in the order they were made, without those waiting to be deleted. */
  get shownMilestones(): MilestoneDto[] {
    return this.#shownMilestones;
  }

  /** The latest weigh-in's weight, or null before the first one. */
  get latestKg(): number | null {
    const p = this.#points;
    return p.length > 0 ? p[p.length - 1].kg : null;
  }

  /**
   * The offline copy first; then the server's, unless changes are still waiting to sync. Calls
   * made while one runs share it.
   */
  load(): Promise<void> {
    if (!this.#loading) {
      const loading: Promise<void> = this.#load().finally(() => {
        // A reset may have started another load since.
        if (this.#loading === loading) this.#loading = null;
      });
      this.#loading = loading;
    }
    return this.#loading;
  }

  async #load() {
    // Everything read after sign-out or an account switch belongs to the old account: dropped.
    const live = salo.captureSession();
    if (!this.#restored) {
      this.#restored = true;
      await this.#restore(live);
      if (!live()) return;
    }
    // A change made or queued while the requests were out is newer than their answer.
    await loadServerCopy({
      fetch: () => Promise.allSettled([weightApi.getAll(), weightApi.listMilestones()]),
      live,
      edits: () => this.#edits,
      queued: () => getQueueCount(),
      apply: ([logs, milestones]) => {
        if (!live()) return;
        if (logs.status === 'fulfilled') this.#setLogs(normalizeWeightLogs(logs.value?.logs));
        if (milestones.status === 'fulfilled') this.#setMilestones(normalizeMilestones(milestones.value));
      },
    });
  }

  /**
   * Forgets the signed-in user's weigh-ins and milestones (sign-out or another account; see
   * `onUserReset`). The device copies go with the kv_cache wipe that follows; `#edits` moves on,
   * so an answer still on its way is dropped, and the next `load` restores afresh.
   */
  reset() {
    this.logs = [];
    this.milestones = [];
    this.pendingDeletes = new Set();
    this.#restored = false;
    this.#loading = null;
    this.#edits += 1;
  }

  async #restore(live: () => boolean) {
    try {
      const [logs, legacy, milestones] = await Promise.all([
        getKvCache<unknown>(LOGS_KEY),
        getKvCache<unknown>(LEGACY_LOGS_KEY),
        getKvCache<unknown>(MILESTONES_KEY),
      ]);
      if (!live()) return;
      const cachedLogs = logs !== undefined ? logs : legacy;
      if (cachedLogs !== undefined) {
        this.logs = mergeById(normalizeWeightLogs(cachedLogs), this.logs);
      }
      if (milestones !== undefined) {
        this.milestones = mergeById(normalizeMilestones(milestones), this.milestones);
      }
    } catch {
      // no offline copy
    }
  }

  /** Logs a weigh-in; a date that already has one takes the new weight instead and keeps its note. */
  logWeight(kg: number, date: string) {
    this.#settleDeletesOn(date);
    const clientUuid = crypto.randomUUID();
    // The server's same-date POST writes the payload's note, so send the one already there.
    const note = noteOnDate(this.logs, date);
    this.#setLogs(upsertLocalWeigh(this.logs, date, kg, clientUuid));
    this.#syncProfileWeight();
    void salo.commitMutation('log_weight', {
      client_uuid: clientUuid,
      logged_date: date,
      weight_kg: kg,
      note,
    });
  }

  /** Edits one weigh-in. Refuses (false, with a toast) to move it onto a date that has another. */
  updateWeight(e: WeightLogDto, patch: { weight_kg?: number; logged_date?: string; note?: string }): boolean {
    const date = patch.logged_date;
    // The row may have taken its server id since the sheet opened: match it by either id.
    const keys = new Set(keysOf(e));
    if (date !== undefined && date !== e.logged_date) {
      this.#settleDeletesOn(date);
      if (this.logs.some((l) => !knownBy(l, keys) && l.logged_date === date)) {
        salo.toast(`A weigh-in already exists on ${dayLabel(date, todayIsoDate())}`);
        return false;
      }
    }
    if (Object.keys(patch).length === 0) return true;
    const changed: Partial<WeightLogDto> = {};
    if (patch.weight_kg !== undefined) {
      changed.weight_kg = patch.weight_kg;
      changed.moving_avg_7d = patch.weight_kg;
    }
    if (date !== undefined) changed.logged_date = date;
    if (patch.note !== undefined) changed.note = patch.note.trim() || null;
    this.#setLogs(this.logs.map((l) => (knownBy(l, keys) ? { ...l, ...changed } : l)));
    this.#syncProfileWeight();
    void salo.commitMutation('update_weight', { id: e.client_uuid ?? e.id, ...patch });
    return true;
  }

  /** Hides the weigh-in now; the delete queues when the Undo window closes, never if undone. */
  deleteWeight(e: WeightLogDto) {
    const keys = keysOf(e);
    this.#hide(keys);
    const undo = undoQueue.schedule(
      () => {
        const known = new Set(keys);
        this.#setLogs(this.logs.filter((l) => !knownBy(l, known)));
        this.#unhide(keys);
        this.#syncProfileWeight();
        void salo.commitMutation('delete_weight', { id: e.client_uuid ?? e.id });
      },
      () => this.#unhide(keys),
    );
    salo.toast(`Removed ${formatWeight(e.weight_kg, imperial())}`, { undo });
  }

  /** The weight a new milestone starts from: the latest weigh-in up to today, else the profile's. */
  milestoneStartKg(today = todayIsoDate()): number | null {
    const before = this.#points.filter((p) => p.date <= today);
    if (before.length > 0) return before[before.length - 1].kg;
    return salo.profile?.current_weight_kg ?? null;
  }

  /** Adds a milestone; false (with a toast) when there is no weight yet to start it from. */
  createMilestone(a: { label: string; target_kg: number; target_date: string | null }): boolean {
    const today = todayIsoDate();
    const start = this.milestoneStartKg(today);
    if (start === null) {
      salo.toast('Log a weigh-in first');
      return false;
    }
    const id = crypto.randomUUID();
    const label = a.label.trim();
    const now = new Date().toISOString();
    this.#setMilestones([
      ...this.milestones,
      {
        id,
        label,
        target_kg: a.target_kg,
        start_kg: start,
        target_date: a.target_date,
        reached_on: null,
        created_at: now,
        updated_at: now,
      },
    ]);
    void salo.commitMutation('create_milestone', {
      id,
      label,
      target_kg: a.target_kg,
      target_date: a.target_date,
      today,
    });
    return true;
  }

  /** `target_date: null` clears the date; a field left out stays as it is. */
  updateMilestone(m: MilestoneDto, patch: { label?: string; target_kg?: number; target_date?: string | null }) {
    if (Object.keys(patch).length === 0) return;
    const sent = patch.label !== undefined ? { ...patch, label: patch.label.trim() } : patch;
    const changed: Partial<MilestoneDto> = { ...sent, updated_at: new Date().toISOString() };
    // The server works out the new target's date on its next read; until then, the latest weight decides.
    if (patch.target_kg !== undefined) changed.reached_on = null;
    this.#setMilestones(this.milestones.map((x) => (x.id === m.id ? { ...x, ...changed } : x)));
    void salo.commitMutation('update_milestone', { id: m.id, ...sent });
  }

  /** Hides the milestone now; the delete queues when the Undo window closes, never if undone. */
  deleteMilestone(m: MilestoneDto) {
    const keys = [m.id];
    this.#hide(keys);
    const undo = undoQueue.schedule(
      () => {
        this.#setMilestones(this.milestones.filter((x) => x.id !== m.id));
        this.#unhide(keys);
        void salo.commitMutation('delete_milestone', { id: m.id });
      },
      () => this.#unhide(keys),
    );
    salo.toast(`Removed ${m.label}`, { undo });
  }

  /** Deletes waiting on this date commit now, so a new or moved weigh-in never merges into one. */
  #settleDeletesOn(date: string) {
    const hidden = this.pendingDeletes;
    if (this.logs.some((l) => l.logged_date === date && knownBy(l, hidden))) flushWaiting();
  }

  /** The profile follows the newest weigh-in, as the server's does; it keeps its value when none is left. */
  #syncProfileWeight() {
    const kg = this.latestKg;
    const p = salo.profile;
    if (p && kg !== null && p.current_weight_kg !== kg) salo.profile = { ...p, current_weight_kg: kg };
  }

  #hide(keys: string[]) {
    this.pendingDeletes = new Set([...this.pendingDeletes, ...keys]);
  }

  #unhide(keys: string[]) {
    const next = new Set(this.pendingDeletes);
    for (const k of keys) next.delete(k);
    this.pendingDeletes = next;
  }

  #setLogs(next: WeightLogDto[]) {
    this.#edits += 1;
    this.logs = next;
    void saveKvCache(LOGS_KEY, next).catch(() => {});
  }

  #setMilestones(next: MilestoneDto[]) {
    this.#edits += 1;
    this.milestones = next;
    void saveKvCache(MILESTONES_KEY, next).catch(() => {});
  }
}

export const weightStore = new WeightStore();
salo.onUserReset(() => weightStore.reset());
salo.onRefused(() => weightStore.load());
