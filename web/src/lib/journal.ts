// The daily journal's rules: counting, limits, when to block typing, when to save. The server
// (crates/salo-server/src/routes/journal.rs) applies the same counts; both run shared fixtures.

export const JOURNAL_MAX_WORDS = 700;
export const JOURNAL_MAX_CHARS = 10_000;
/** The counter turns amber from here. */
export const JOURNAL_WARN_WORDS = 650;

// Exactly Rust's `char::is_whitespace` (Unicode White_Space). Not `\s`: that adds U+FEFF and
// drops U+0085, and the two sides would disagree about a 701st word.
const WS = '\\t\\n\\v\\f\\r \\u0085\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000';
const SPLIT = new RegExp(`[${WS}]+`, 'u');
const TRIM = new RegExp(`^[${WS}]+|[${WS}]+$`, 'gu');

/** Markdown marks; a run made only of them is not a word (so `| a | b |` is 2 words). */
const MARKS = new Set('#*_~`|-+=:>.![]()');

export function countWords(s: string): number {
  return s.split(SPLIT).filter((w) => w.length > 0 && ![...w].every((c) => MARKS.has(c))).length;
}

/** Unicode scalar values, as the server counts them (not UTF-16 units). */
export function countChars(s: string): number {
  return [...s].length;
}

export function trimJournal(s: string): string {
  return s.replace(TRIM, '');
}

export type JournalOver = { kind: 'words'; trim: number } | { kind: 'chars' };

export interface JournalStatus {
  words: number;
  tone: 'muted' | 'amber' | 'red';
  /** Why the text cannot be saved, or null when it can. Characters are checked first, as on the server. */
  over: JournalOver | null;
}

export function journalStatus(text: string): JournalStatus {
  const words = countWords(text);
  let over: JournalOver | null = null;
  if (countChars(trimJournal(text)) > JOURNAL_MAX_CHARS) over = { kind: 'chars' };
  else if (words > JOURNAL_MAX_WORDS) over = { kind: 'words', trim: words - JOURNAL_MAX_WORDS };
  const tone = over ? 'red' : words >= JOURNAL_WARN_WORDS ? 'amber' : 'muted';
  return { words, tone, over };
}

/** The textarea's value once `data` replaces the selection (UTF-16 offsets, as the DOM gives them). */
export function nextValue(value: string, selStart: number, selEnd: number, data: string): string {
  return value.slice(0, selStart) + data + value.slice(selEnd);
}

const BLOCKABLE = new Set(['insertText', 'insertLineBreak', 'insertParagraph']);

/**
 * True when a keystroke should be cancelled: it would take the text past a limit, or further past
 * it. Pastes, drops and keyboard composition are never blocked (composition cannot be cancelled);
 * they show red and are kept as a draft instead.
 */
export function blocksTyping(before: string, after: string, inputType: string): boolean {
  if (!BLOCKABLE.has(inputType)) return false;
  if (!journalStatus(after).over) return false;
  return countWords(after) > countWords(before) || countChars(after) > countChars(before);
}

/** What to do with the field's text, given the text last saved for the day (trimmed). */
export function saveDecision(text: string, lastSaved: string): 'skip' | 'save' | 'over' {
  if (journalStatus(text).over) return 'over';
  return trimJournal(text) === lastSaved ? 'skip' : 'save';
}

/**
 * Whether a newly loaded entry may replace the field: only while the field holds no unsaved edit
 * (the Evening recap's rule). `baseline` is the saved text the field was filled from.
 */
export function shouldRefill(draft: string, baseline: string, incoming: string): boolean {
  return trimJournal(draft) === baseline && incoming !== baseline;
}

export type JournalSaveState = 'saved' | 'saving' | 'local' | 'over';

export function journalSaveState(s: {
  over: boolean;
  dirty: boolean;
  queued: boolean;
  online: boolean;
}): JournalSaveState {
  if (s.over) return 'over';
  if (s.dirty) return 'saving';
  if (s.queued) return s.online ? 'saving' : 'local';
  return 'saved';
}

export function journalStatusLine(state: JournalSaveState, over: JournalOver | null): string {
  if (state === 'over' && over?.kind === 'chars') {
    return 'Not saved · too long — 10,000 characters at most';
  }
  if (state === 'over' && over?.kind === 'words') {
    return `Not saved · trim ${over.trim} word${over.trim === 1 ? '' : 's'} to save`;
  }
  if (state === 'local') return 'Saved on this phone · syncs when online';
  if (state === 'saving') return 'Saving…';
  return 'Saved';
}

export interface LoadDeps<E> {
  /** A save of this device's waits for the day (queued, or still being written). */
  queued: (date: string) => Promise<boolean>;
  fetch: (date: string) => Promise<E>;
  cached: (date: string) => Promise<E | undefined>;
}

/**
 * The day's entry as this device should show it. While a save of ours is queued the server copy
 * is older than ours, so the device copy (written by every save) is used and the server is not
 * asked. Offline, the device copy; with none, the entry is unknown (`failed`), never empty.
 */
export async function loadEntry<E>(
  date: string,
  deps: LoadDeps<E>,
): Promise<{ entry: E | undefined; failed: boolean }> {
  const cached = () => deps.cached(date).catch(() => undefined);
  if (await deps.queued(date)) return { entry: await cached(), failed: false };
  try {
    return { entry: await deps.fetch(date), failed: false };
  } catch {
    const entry = await cached();
    return { entry, failed: entry === undefined };
  }
}

/**
 * What the selected day shows. A day the server marks but whose text this device could not read
 * is `locked` (offline) or `loading`, never `empty`: an empty state there would invite writing
 * over an entry the owner cannot see.
 */
export function journalView(s: {
  text: string;
  known: boolean;
  remoteMark: boolean;
  failed: boolean;
}): 'card' | 'empty' | 'locked' | 'loading' {
  if (trimJournal(s.text) !== '') return 'card';
  if (s.known || !s.remoteMark) return 'empty';
  return s.failed ? 'locked' : 'loading';
}

/** How the journal sheet shows a day: formatted, or the field with Write / Preview tabs. */
export type JournalMode = 'read' | 'write' | 'preview';

/**
 * How the sheet opens a day: a written day reads formatted first; an empty day, one this device
 * cannot read yet (locked, as before), or a draft over a limit (never saved) opens the field.
 * Null while the day is loading.
 */
export function initialJournalMode(
  view: 'card' | 'empty' | 'locked' | 'loading',
  over = false,
): 'read' | 'write' | null {
  if (view === 'loading') return null;
  return view === 'card' && !over ? 'read' : 'write';
}
