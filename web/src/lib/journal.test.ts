import { test } from 'node:test';
import assert from 'node:assert/strict';
import type { JournalEntryDto } from './types/journal.ts';
import {
  JOURNAL_MAX_CHARS,
  JOURNAL_MAX_WORDS,
  JOURNAL_WARN_WORDS,
  blocksTyping,
  countChars,
  countWords,
  initialJournalMode,
  journalSaveState,
  journalStatus,
  journalStatusLine,
  journalView,
  loadEntry,
  nextValue,
  saveDecision,
  shouldRefill,
  trimJournal,
} from './journal.ts';

const words = (n: number) => Array(n).fill('a').join(' ');

test('limits_match_the_server', () => {
  assert.equal(JOURNAL_MAX_WORDS, 700);
  assert.equal(JOURNAL_MAX_CHARS, 10_000);
  assert.equal(JOURNAL_WARN_WORDS, 650);
});

// The same fixtures as crates/salo-server/tests/journal_api.rs `journal_word_fixtures`.
test('word_fixtures_shared_with_server', () => {
  assert.equal(countWords('a\u0085b'), 2);
  assert.equal(countWords('a﻿b'), 1);
  assert.equal(countWords('🙂 🙂'), 2);
  assert.equal(countWords('今日はいい天気'), 1);
  assert.equal(countWords(' \n\t '), 0);
  assert.equal(countWords('one  two　three'), 3);
  // Markdown marks are not words.
  assert.equal(countWords('| Mon | 5 km |'), 3);
  assert.equal(countWords('|---|:---:|'), 0);
  assert.equal(countWords('# Title'), 1);
  assert.equal(countWords('- item'), 1);
  assert.equal(countWords('> quote'), 1);
  assert.equal(countWords('**bold** _it_'), 2);
  assert.equal(countWords('- [ ] todo'), 1);
  assert.equal(countWords('- [x] done'), 2);
  assert.equal(countWords('a - b'), 2);
});

test('chars_count_code_points', () => {
  assert.equal(countChars('🙂'), 1);
  assert.equal(countChars('é'.repeat(3)), 3);
});

test('trim_uses_the_server_whitespace', () => {
  assert.equal(trimJournal('\u0085 hi 　'), 'hi');
  assert.equal(trimJournal('﻿hi'), '﻿hi');
});

test('status_tones_and_overflow', () => {
  assert.equal(journalStatus(words(649)).tone, 'muted');
  assert.equal(journalStatus(words(649)).over, null);
  assert.equal(journalStatus(words(650)).tone, 'amber');
  assert.equal(journalStatus(words(700)).over, null);
  const pasted = journalStatus(words(742));
  assert.equal(pasted.tone, 'red');
  assert.equal(pasted.words, 742);
  assert.deepEqual(pasted.over, { kind: 'words', trim: 42 });
  const long = journalStatus('x'.repeat(10_001));
  assert.equal(long.tone, 'red');
  assert.deepEqual(long.over, { kind: 'chars' });
  assert.equal(journalStatus('x'.repeat(10_000)).over, null);
});

test('next_value_splices_the_selection', () => {
  assert.equal(nextValue('hello world', 6, 11, 'there'), 'hello there');
  assert.equal(nextValue('ab', 1, 1, 'X'), 'aXb');
});

test('typing_stops_at_the_701st_word', () => {
  const at700 = words(700);
  assert.equal(blocksTyping(at700, at700 + ' ', 'insertText'), false);
  assert.equal(blocksTyping(at700 + ' ', at700 + ' b', 'insertText'), true);
  assert.equal(blocksTyping(at700 + ' ', at700 + '\nb', 'insertLineBreak'), true);
  const at742 = words(742);
  assert.equal(blocksTyping(at742, at742.slice(0, -1), 'deleteContentBackward'), false);
  assert.equal(blocksTyping(at742, at742 + 'b', 'insertText'), true);
});

test('pastes_and_composition_are_never_blocked', () => {
  assert.equal(blocksTyping(words(10), words(742), 'insertFromPaste'), false);
  assert.equal(blocksTyping(words(700), words(701), 'insertCompositionText'), false);
});

test('save_decision', () => {
  assert.equal(saveDecision('Hello', 'Hello'), 'skip');
  assert.equal(saveDecision('Hello  \n', 'Hello'), 'skip');
  assert.equal(saveDecision('Hello there', 'Hello'), 'save');
  assert.equal(saveDecision(words(742), 'Hello'), 'over');
  assert.equal(saveDecision('', 'Hello'), 'save');
  assert.equal(saveDecision('   ', ''), 'skip');
});

test('refill_only_when_nothing_is_unsaved', () => {
  // Untouched field, new server text: take it.
  assert.equal(shouldRefill('old', 'old', 'new'), true);
  // Only trailing whitespace typed: still counts as untouched.
  assert.equal(shouldRefill('old \n', 'old', 'new'), true);
  // Unsaved typing wins over a late load.
  assert.equal(shouldRefill('old and more', 'old', 'new'), false);
  // Nothing new arrived.
  assert.equal(shouldRefill('old', 'old', 'old'), false);
});

test('save_state', () => {
  const s = (o: Partial<Parameters<typeof journalSaveState>[0]>) =>
    journalSaveState({ over: false, dirty: false, queued: false, online: true, ...o });
  assert.equal(s({}), 'saved');
  assert.equal(s({ dirty: true }), 'saving');
  assert.equal(s({ queued: true }), 'saving');
  assert.equal(s({ queued: true, online: false }), 'local');
  assert.equal(s({ over: true, dirty: true, queued: true, online: false }), 'over');
});

test('status_line_copy', () => {
  assert.equal(journalStatusLine('saved', null), 'Saved');
  assert.equal(journalStatusLine('saving', null), 'Saving…');
  assert.equal(journalStatusLine('local', null), 'Saved on this phone · syncs when online');
  assert.equal(
    journalStatusLine('over', { kind: 'words', trim: 42 }),
    'Not saved · trim 42 words to save',
  );
  assert.equal(
    journalStatusLine('over', { kind: 'words', trim: 1 }),
    'Not saved · trim 1 word to save',
  );
  assert.equal(
    journalStatusLine('over', { kind: 'chars' }),
    'Not saved · too long — 10,000 characters at most',
  );
});

const dto = (body: string): JournalEntryDto => ({
  date: '2026-12-14',
  body,
  word_count: countWords(body),
  updated_at: body ? '2026-12-14T20:00:00Z' : null,
});

test('a_queued_save_loads_from_the_device_not_the_server', async () => {
  // Written offline, app restarted, still offline (or the startup sync still running).
  let fetched = 0;
  const r = await loadEntry('2026-12-14', {
    queued: async () => true,
    fetch: async () => {
      fetched += 1;
      return dto('older server text');
    },
    cached: async () => dto('written offline'),
  });
  assert.equal(fetched, 0);
  assert.equal(r.entry?.body, 'written offline');
  assert.equal(r.failed, false);
});

test('online_takes_the_server_copy', async () => {
  const r = await loadEntry('2026-12-14', {
    queued: async () => false,
    fetch: async () => dto('from the server'),
    cached: async () => dto('stale'),
  });
  assert.equal(r.entry?.body, 'from the server');
});

test('offline_falls_back_to_the_device_copy', async () => {
  const r = await loadEntry('2026-12-14', {
    queued: async () => false,
    fetch: async () => {
      throw new Error('offline');
    },
    cached: async () => dto('kept'),
  });
  assert.equal(r.entry?.body, 'kept');
  assert.equal(r.failed, false);
});

test('offline_with_no_copy_is_unknown_not_empty', async () => {
  const r = await loadEntry('2026-12-14', {
    queued: async () => false,
    fetch: async () => {
      throw new Error('offline');
    },
    cached: async () => undefined,
  });
  assert.equal(r.entry, undefined);
  assert.equal(r.failed, true);
});

test('journal_view_never_invites_writing_over_an_unread_entry', () => {
  const v = (o: Partial<Parameters<typeof journalView>[0]>) =>
    journalView({ text: '', known: true, remoteMark: false, failed: false, ...o });
  assert.equal(v({ text: 'A quiet walk.' }), 'card');
  assert.equal(v({}), 'empty');
  // Offline, the server marks the day but its text never reached this device.
  assert.equal(v({ known: false, remoteMark: true, failed: true }), 'locked');
  assert.equal(v({ known: false, remoteMark: true }), 'loading');
  assert.equal(v({ known: false }), 'empty');
  // Only the server's whitespace counts as empty (U+FEFF is a word there).
  assert.equal(v({ text: '\ufeff' }), 'card');
  assert.equal(v({ text: ' \u0085 ' }), 'empty');
});

test('initial_mode_reads_a_written_day', () => {
  assert.equal(initialJournalMode('card'), 'read');
  assert.equal(initialJournalMode('empty'), 'write');
  assert.equal(initialJournalMode('locked'), 'write');
  assert.equal(initialJournalMode('loading'), null);
  // A draft over a limit is never saved: it opens in the field, red, not as a finished entry.
  assert.equal(initialJournalMode('card', true), 'write');
  assert.equal(initialJournalMode('loading', true), null);
});
