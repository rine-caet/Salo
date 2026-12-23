import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  appendRejected,
  createFlushRunner,
  loadServerCopy,
  outboxStatus,
  ownedBy,
  sortBatchOutcome,
  supersededIds,
  type RejectedOp,
} from './outbox.ts';

const op = (name: string, payload: Record<string, unknown> = {}, user_id?: string | null) => ({
  op: name,
  payload,
  user_id,
});

test('ops_belong_to_their_stamped_user', () => {
  assert.equal(ownedBy(op('log_weight', {}, 'a'), 'a'), true);
  assert.equal(ownedBy(op('log_weight', {}, 'a'), 'b'), false);
  // Signed out: nobody owns a stamped op.
  assert.equal(ownedBy(op('log_weight', {}, 'a'), null), false);
});

test('unstamped_ops_go_to_whoever_syncs_next', () => {
  // Queued by 0.1.x (no field) or before anyone signed in (null).
  assert.equal(ownedBy(op('upsert_diary'), 'b'), true);
  assert.equal(ownedBy(op('put_preferences', {}, null), 'b'), true);
  assert.equal(ownedBy(op('put_preferences', {}, null), null), true);
});

test('filters_a_mixed_outbox_to_one_user', () => {
  const queue = [op('a1', {}, 'a'), op('b1', {}, 'b'), op('legacy'), op('a2', {}, 'a')];
  assert.deepEqual(
    queue.filter((o) => ownedBy(o, 'a')).map((o) => o.op),
    ['a1', 'legacy', 'a2'],
  );
  assert.deepEqual(
    queue.filter((o) => ownedBy(o, 'b')).map((o) => o.op),
    ['b1', 'legacy'],
  );
});

test('no_errors_rejects_nothing', () => {
  const sent = [op('upsert_diary', { id: 'x' }), op('log_weight')];
  assert.deepEqual(sortBatchOutcome(sent, []), { rejected: [], unmatched: [] });
});

test('index_errors_name_their_op', () => {
  const sent = [op('upsert_diary', { id: 'x' }), op('log_weight'), op('put_preferences')];
  const out = sortBatchOutcome(sent, [
    'op[1]: validation error: weight out of range',
    'op[2]: invalid operation: unknown variant `put_prefs`',
  ]);
  assert.deepEqual(
    out.rejected.map((r) => [r.op.op, r.error]),
    [
      ['log_weight', 'op[1]: validation error: weight out of range'],
      ['put_preferences', 'op[2]: invalid operation: unknown variant `put_prefs`'],
    ],
  );
  assert.deepEqual(out.unmatched, []);
});

const refused = (out: ReturnType<typeof sortBatchOutcome<ReturnType<typeof op>>>) =>
  out.rejected.map((r) => `${r.op.op}${r.ambiguous ? '?' : ''}`);

test('index_names_the_malformed_op_that_shares_an_id', () => {
  // The reviewer's case, as a current server reports it: create_habit h1 applied, the
  // update_habit h1 after it malformed.
  const sent = [op('create_habit', { id: 'h1' }), op('update_habit', { id: 'h1' })];
  const out = sortBatchOutcome(sent, ['op[1]: invalid operation: invalid type: integer `42`, expected a string']);
  assert.deepEqual(refused(out), ['update_habit']);
  assert.deepEqual(out.unmatched, []);
});

test('an_old_id_error_marks_every_op_it_could_name', () => {
  // The same case from an older server, which named the op by its id: either op could be
  // the refused one, so both are recorded as possibly refused, the applied create included.
  const sent = [op('create_habit', { id: 'h1' }), op('update_habit', { id: 'h1' })];
  const out = sortBatchOutcome(sent, ['h1: invalid operation: invalid type: integer `42`, expected a string']);
  assert.deepEqual(refused(out), ['create_habit?', 'update_habit?']);
  assert.ok(out.rejected.every((r) => r.error.startsWith('h1: invalid operation: ')));
  assert.deepEqual(out.unmatched, []);
});

test('an_old_id_error_with_one_candidate_is_certain', () => {
  const sent = [op('create_habit', { id: 'h1' }), op('score_habit', { id: 'h2' }), op('log_weight')];
  const out = sortBatchOutcome(sent, ['h2: invalid operation: missing field `direction`']);
  assert.deepEqual(refused(out), ['score_habit']);
});

test('index_errors_bound_an_old_id_error', () => {
  // Errors come in batch order: the id error's op sits between op[1] and op[3], so the h1
  // ops outside that range were applied and must not be marked.
  const sent = [
    op('create_habit', { id: 'h1' }),
    op('log_weight'),
    op('update_habit', { id: 'h1' }),
    op('log_weight'),
    op('score_habit', { id: 'h1' }),
  ];
  const out = sortBatchOutcome(sent, [
    'op[1]: validation error: weight out of range',
    'h1: invalid operation: missing field `title`',
    'op[3]: validation error: weight out of range',
  ]);
  assert.deepEqual(refused(out), ['log_weight', 'update_habit', 'log_weight']);
});

test('errors_that_match_nothing_are_kept', () => {
  const sent = [op('log_weight')];
  const out = sortBatchOutcome(sent, ['op[7]: database error', 'zzz: invalid operation: bad', 'something odd']);
  assert.deepEqual(out.rejected, []);
  assert.deepEqual(out.unmatched, ['op[7]: database error', 'zzz: invalid operation: bad', 'something odd']);
});

test('an_op_is_rejected_once', () => {
  const sent = [op('log_weight', { id: 'w' })];
  const out = sortBatchOutcome(sent, ['op[0]: database error', 'w: invalid operation: bad']);
  assert.equal(out.rejected.length, 1);
  assert.deepEqual(out.unmatched, ['w: invalid operation: bad']);
});

test('rejected_record_keeps_the_newest', () => {
  const entry = (n: number): RejectedOp => ({
    op: 'log_weight',
    payload: { n },
    error: `e${n}`,
    user_id: 'a',
    queued_at: null,
    rejected_at: '2026-12-17T00:00:00Z',
  });
  const kept = appendRejected([entry(1), entry(2)], [entry(3), entry(4)], 3);
  assert.deepEqual(kept.map((e) => e.error), ['e2', 'e3', 'e4']);
  assert.equal(appendRejected([], [entry(1)]).length, 1);
});

const base = { online: true, queued: 0, syncing: false, failed: false, slow: false };

test('banner_hides_brief_queue_moments', () => {
  assert.equal(outboxStatus(base), null);
  // An online write sits in the queue for a moment: nothing shows.
  assert.equal(outboxStatus({ ...base, queued: 1 }), null);
  assert.equal(outboxStatus({ ...base, queued: 2, syncing: true }), null);
});

test('banner_says_syncing_once_the_queue_is_slow', () => {
  assert.deepEqual(outboxStatus({ ...base, queued: 1, slow: true }), {
    text: 'Syncing… · 1 change waiting',
    action: false,
  });
});

test('banner_says_not_synced_only_after_a_failed_flush', () => {
  assert.deepEqual(outboxStatus({ ...base, queued: 3, failed: true }), {
    text: 'Not synced · 3 changes waiting',
    action: true,
  });
  assert.deepEqual(outboxStatus({ ...base, queued: 3, failed: true, syncing: true }), {
    text: 'Syncing… · 3 changes waiting',
    action: false,
  });
  // A failed flush with nothing left waiting shows nothing.
  assert.equal(outboxStatus({ ...base, failed: true }), null);
});

test('banner_says_offline', () => {
  assert.deepEqual(outboxStatus({ ...base, online: false }), { text: 'Offline', action: true });
  assert.deepEqual(outboxStatus({ ...base, online: false, queued: 2 }), {
    text: 'Offline · 2 changes waiting',
    action: true,
  });
  assert.deepEqual(outboxStatus({ ...base, online: false, queued: 2, syncing: true }), {
    text: 'Syncing… · 2 changes waiting',
    action: false,
  });
});

/** A store with a quests snapshot in flight: `tick()` is a local change made meanwhile. */
function snapshotRace() {
  let edits = 0;
  let queued = 0;
  let live = true;
  let answer!: (v: string) => void;
  const applied: string[] = [];
  const load = loadServerCopy({
    fetch: () => new Promise<string>((r) => (answer = r)),
    live: () => live,
    edits: () => edits,
    queued: async () => queued,
    apply: (copy) => void applied.push(copy),
  });
  return {
    load,
    applied,
    answer: (v: string) => answer(v),
    tick: () => {
      edits += 1;
      queued += 1;
    },
    synced: () => (queued = 0),
    signOut: () => (live = false),
    started: () => new Promise((r) => setTimeout(r, 0)),
  };
}

test('server_copy_applies_when_nothing_changed', async () => {
  const s = snapshotRace();
  await s.started();
  s.answer('server');
  assert.equal(await s.load, true);
  assert.deepEqual(s.applied, ['server']);
});

test('tick_during_the_request_keeps_the_local_state', async () => {
  // The quest ticked while the snapshot was on its way must not show as un-ticked.
  const s = snapshotRace();
  await s.started();
  s.tick();
  s.answer('server, before the tick');
  assert.equal(await s.load, false);
  assert.deepEqual(s.applied, []);
});

test('an_edit_already_synced_still_counts', async () => {
  // The tick reached the server before the snapshot answered: the copy may predate it.
  const s = snapshotRace();
  await s.started();
  s.tick();
  s.synced();
  s.answer('server');
  assert.equal(await s.load, false);
});

test('a_waiting_outbox_skips_the_request', async () => {
  let fetched = 0;
  const applied = await loadServerCopy({
    fetch: async () => void fetched++,
    live: () => true,
    edits: () => 0,
    queued: async () => 1,
    apply: () => {},
  });
  assert.equal(applied, false);
  assert.equal(fetched, 0);
});

test('a_copy_for_a_signed_out_user_is_dropped', async () => {
  const s = snapshotRace();
  await s.started();
  s.signOut();
  s.answer('account A');
  assert.equal(await s.load, false);
  assert.deepEqual(s.applied, []);
});

test('a_newer_journal_save_replaces_the_queued_one_for_that_day', () => {
  const rec = (id: number, key: string | undefined, user_id: string | null = 'a') => ({
    id,
    op: 'save_journal',
    payload: {},
    user_id,
    replace_key: key,
  });
  const queue = [
    rec(1, 'journal:2026-12-05'),
    rec(2, 'journal:2026-12-06'),
    rec(3, undefined),
    rec(4, 'journal:2026-12-05', 'b'),
    rec(5, 'journal:2026-12-05', null),
  ];
  // Same day, same user (unstamped ops are adopted by whoever syncs): replaced.
  assert.deepEqual(supersededIds(queue, 'journal:2026-12-05', 'a'), [1, 5]);
  // Another day adds a second op; ops without a key are never removed.
  assert.deepEqual(supersededIds(queue, 'journal:2026-12-07', 'a'), []);
});

/** A fake flush: sends what is queued for the user, slowly, and leaves what arrives meanwhile. */
function fakeOutbox() {
  const queue: { user: string; tag: string }[] = [];
  const sent: string[][] = [];
  let fail = false;
  const run = async (user: string) => {
    const batch = queue.filter((o) => o.user === user);
    await new Promise((r) => setTimeout(r, 20));
    if (fail) throw new Error('offline');
    sent.push(batch.map((o) => o.tag));
    for (const o of batch) queue.splice(queue.indexOf(o), 1);
    return { synced: batch.length, remaining: queue.filter((o) => o.user === user).length };
  };
  return {
    queue,
    sent,
    run,
    failNext: () => {
      fail = true;
    },
  };
}

test('a_change_queued_during_a_flush_is_sent_by_the_flush_that_joins_it', async () => {
  const box = fakeOutbox();
  const flush = createFlushRunner(box.run);
  box.queue.push({ user: 'u1', tag: 'A' });
  const first = flush('u1');
  await new Promise((r) => setTimeout(r, 5));
  box.queue.push({ user: 'u1', tag: 'B' }); // tapped while A is on its way
  const second = flush('u1'); // B's timer joins the running flush
  const [r1, r2] = await Promise.all([first, second]);
  assert.deepEqual(box.sent, [['A'], ['B']]);
  assert.equal(r1.remaining, 1);
  assert.equal(r2.remaining, 0);
  assert.equal(box.queue.length, 0);
});

test('a_joined_flush_with_nothing_new_is_not_run_again', async () => {
  const box = fakeOutbox();
  const flush = createFlushRunner(box.run);
  box.queue.push({ user: 'u1', tag: 'A' });
  const [r1, r2] = await Promise.all([flush('u1'), flush('u1')]);
  assert.deepEqual(box.sent, [['A']]);
  assert.deepEqual(r1, r2);
});

test('a_joined_flush_that_fails_rejects_both_callers', async () => {
  const box = fakeOutbox();
  const flush = createFlushRunner(box.run);
  box.queue.push({ user: 'u1', tag: 'A' });
  box.failNext();
  const results = await Promise.allSettled([flush('u1'), flush('u1')]);
  assert.deepEqual(
    results.map((r) => r.status),
    ['rejected', 'rejected'],
  );
  assert.equal(box.queue.length, 1);
});

test('another_users_flush_waits_for_the_running_one', async () => {
  const box = fakeOutbox();
  const flush = createFlushRunner(box.run);
  box.queue.push({ user: 'u1', tag: 'A' }, { user: 'u2', tag: 'X' });
  await Promise.all([flush('u1'), flush('u2')]);
  assert.deepEqual(box.sent, [['A'], ['X']]);
});
