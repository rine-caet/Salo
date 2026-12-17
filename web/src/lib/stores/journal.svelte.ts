import { journalApi } from '../api/journal';
import {
  countWords,
  journalSaveState,
  journalStatus,
  journalView,
  loadEntry,
  saveDecision,
  trimJournal,
} from '../journal';
import type { JournalSaveState } from '../journal';
import { getKvCache, hasQueuedKey, saveKvCache } from '../offline';
import { salo } from '../state.svelte';
import type { JournalEntryDto } from '../types/journal';

// Device keys (kv_cache), wiped with the rest of kv_cache on sign-out or an account switch.
const DRAFTS_KEY = 'journal_drafts';
const entryKey = (date: string) => `journal:${date}`;
const replaceKey = (date: string) => `journal:${date}`;
const DRAFT_PERSIST_MS = 300;

/**
 * Journal entries and the drafts typed into them. A draft is text not yet saved: waiting for
 * autosave, or over a limit (then it is never sent, only kept here until it fits). Saves go
 * through the outbox, one per day: a newer save replaces a queued one.
 */
class JournalStore {
  /** Server copies, with this device's saves laid over them. */
  entries = $state<Record<string, JournalEntryDto>>({});
  drafts = $state<Record<string, string>>({});
  /** Days the server's calendar marks as written (only ever set true; entries win once read). */
  remoteMarks = $state<Record<string, true>>({});
  /** Days whose entry could not be read: offline, with no copy on this device. */
  failed = $state<Record<string, true>>({});
  private ready: Promise<void> | null = null;
  private persistTimer: ReturnType<typeof setTimeout> | null = null;
  /** Bumped by every save, so a server read that started earlier cannot undo it. */
  private saves: Record<string, number> = {};
  /** Saves still being written to the outbox, which `hasQueuedKey` cannot see yet. */
  private enqueuing: Record<string, number> = {};

  constructor() {
    salo.onUserReset(() => this.reset());
  }

  reset(): void {
    if (this.persistTimer) clearTimeout(this.persistTimer);
    this.persistTimer = null;
    this.entries = {};
    this.drafts = {};
    this.remoteMarks = {};
    this.failed = {};
    this.saves = {};
    this.enqueuing = {};
    this.ready = null;
  }

  /** Restores drafts kept on this device. Runs once; later calls return the same promise. */
  init(): Promise<void> {
    this.ready ??= (async () => {
      const live = salo.captureSession();
      const saved = await getKvCache<Record<string, string>>(DRAFTS_KEY).catch(() => undefined);
      if (!live() || !saved || typeof saved !== 'object') return;
      this.drafts = { ...saved, ...this.drafts };
    })();
    return this.ready;
  }

  entry(date: string): JournalEntryDto | undefined {
    return this.entries[date];
  }

  /** The saved text for the day (trimmed), or '' when it has none or has not loaded. */
  savedBody(date: string): string {
    return this.entries[date]?.body ?? '';
  }

  /** What the editor shows: the draft if there is one, else the saved text. */
  text(date: string): string {
    return this.drafts[date] ?? this.savedBody(date);
  }

  /** Whether the day has an entry, as far as this device knows; undefined when not loaded. */
  hasEntry(date: string): boolean | undefined {
    const e = this.entries[date];
    return e ? e.body !== '' : undefined;
  }

  /** What the selected day shows (see `journalView`). */
  view(date: string): 'card' | 'empty' | 'locked' | 'loading' {
    return journalView({
      text: this.text(date),
      known: this.entries[date] !== undefined,
      remoteMark: this.remoteMarks[date] === true,
      failed: this.failed[date] === true,
    });
  }

  /** Remembers the server's calendar marks, so an unread entry is never shown as empty. */
  markRemote(dates: readonly string[]): void {
    for (const d of dates) if (this.remoteMarks[d] !== true) this.remoteMarks[d] = true;
  }

  /**
   * The day's entry: the server copy, or this device's while one of its saves is queued (the
   * device copy is newer, and it survives a restart). A save made meanwhile wins over the read.
   */
  async load(date: string): Promise<void> {
    await this.init();
    const live = salo.captureSession();
    const seq = this.saves[date] ?? 0;
    const { entry, failed } = await loadEntry<JournalEntryDto>(date, {
      queued: async (d) =>
        (this.enqueuing[d] ?? 0) > 0 || (await hasQueuedKey(replaceKey(d)).catch(() => false)),
      fetch: (d) => journalApi.get(d),
      cached: (d) => getKvCache<JournalEntryDto>(entryKey(d)),
    });
    if (!live() || (this.saves[date] ?? 0) !== seq) return;
    if (failed) {
      this.failed[date] = true;
      return;
    }
    delete this.failed[date];
    if (!entry) return;
    this.entries[date] = entry;
    void saveKvCache(entryKey(date), entry);
  }

  setDraft(date: string, text: string): void {
    this.drafts[date] = text;
    this.persistDrafts();
  }

  /**
   * Saves the day's draft when it fits and changed. Over a limit nothing is queued and the draft
   * stays. A saved draft is dropped (the editor keeps its own copy of what was typed).
   */
  save(date: string): 'skip' | 'saved' | 'over' {
    const draft = this.drafts[date];
    if (draft === undefined) return 'skip';
    const decision = saveDecision(draft, this.savedBody(date));
    if (decision === 'over') return 'over';
    delete this.drafts[date];
    this.persistDrafts();
    if (decision === 'skip') return 'skip';

    const body = trimJournal(draft);
    this.saves[date] = (this.saves[date] ?? 0) + 1;
    const entry: JournalEntryDto = {
      date,
      body,
      word_count: countWords(body),
      updated_at: body === '' ? null : new Date().toISOString(),
    };
    this.entries[date] = entry;
    void saveKvCache(entryKey(date), entry);
    this.enqueuing[date] = (this.enqueuing[date] ?? 0) + 1;
    void salo
      .commitMutation('save_journal', { date, body }, { replaceKey: replaceKey(date) })
      .finally(() => {
        this.enqueuing[date] = (this.enqueuing[date] ?? 1) - 1;
      });
    return 'saved';
  }

  /** The editor's status for `text`, which may differ from the stored draft while typing. */
  status(date: string, text: string): JournalSaveState {
    return journalSaveState({
      over: journalStatus(text).over !== null,
      dirty: trimJournal(text) !== this.savedBody(date),
      queued: salo.queuedCount > 0,
      online: salo.online,
    });
  }

  private persistDrafts(): void {
    if (this.persistTimer) clearTimeout(this.persistTimer);
    this.persistTimer = setTimeout(() => {
      this.persistTimer = null;
      void saveKvCache(DRAFTS_KEY, { ...this.drafts });
    }, DRAFT_PERSIST_MS);
  }
}

export const journalStore = new JournalStore();
