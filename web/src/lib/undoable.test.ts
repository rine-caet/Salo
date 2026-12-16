import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createUndoQueue, type Timers } from './undoable.ts';

/** Fake timers: `advance(ms)` runs every callback that falls due, in time order. */
function fakeTimers() {
  let now = 0;
  let seq = 0;
  const jobs = new Map<number, { at: number; fn: () => void }>();
  const timers: Timers = {
    set(fn, ms) {
      seq += 1;
      jobs.set(seq, { at: now + ms, fn });
      return seq;
    },
    clear(handle) {
      jobs.delete(handle as number);
    },
  };
  function advance(ms: number) {
    const until = now + ms;
    for (;;) {
      let next: [number, { at: number; fn: () => void }] | null = null;
      for (const job of jobs) {
        if (job[1].at <= until && (next === null || job[1].at < next[1].at)) next = job;
      }
      if (next === null) break;
      jobs.delete(next[0]);
      now = next[1].at;
      next[1].fn();
    }
    now = until;
  }
  return { timers, advance };
}

function counter() {
  let n = 0;
  const fn = () => {
    n += 1;
  };
  return { fn, count: () => n };
}

test('commits_after_window', () => {
  const t = fakeTimers();
  const q = createUndoQueue(t.timers);
  const commit = counter();
  const revert = counter();
  q.schedule(commit.fn, revert.fn);
  assert.equal(q.pending(), 1);
  t.advance(4999);
  assert.equal(commit.count(), 0);
  t.advance(1);
  assert.equal(commit.count(), 1);
  t.advance(10000);
  assert.equal(commit.count(), 1);
  assert.equal(revert.count(), 0);
  assert.equal(q.pending(), 0);
});

test('undo_reverts_and_never_commits', () => {
  const t = fakeTimers();
  const q = createUndoQueue(t.timers);
  const commit = counter();
  const revert = counter();
  const undo = q.schedule(commit.fn, revert.fn);
  t.advance(1000);
  undo();
  assert.equal(revert.count(), 1);
  assert.equal(q.pending(), 0);
  t.advance(10000);
  assert.equal(commit.count(), 0);
  undo();
  assert.equal(revert.count(), 1);
});

test('flush_commits_pending_once', () => {
  const t = fakeTimers();
  const q = createUndoQueue(t.timers);
  const a = counter();
  const b = counter();
  const revert = counter();
  const undoA = q.schedule(a.fn, revert.fn);
  t.advance(2000);
  q.schedule(b.fn, revert.fn);
  assert.equal(q.pending(), 2);
  q.flush();
  assert.equal(a.count(), 1);
  assert.equal(b.count(), 1);
  assert.equal(q.pending(), 0);
  t.advance(10000);
  q.flush();
  assert.equal(a.count(), 1);
  assert.equal(b.count(), 1);
  undoA();
  assert.equal(revert.count(), 0);
  assert.equal(q.pending(), 0);
});

test('undo_after_commit_is_noop', () => {
  const t = fakeTimers();
  const q = createUndoQueue(t.timers, 3000);
  const commit = counter();
  const revert = counter();
  const undo = q.schedule(commit.fn, revert.fn);
  t.advance(3000);
  assert.equal(commit.count(), 1);
  undo();
  assert.equal(revert.count(), 0);
  assert.equal(commit.count(), 1);
});

test('discard_drops_waiting_without_commit_or_revert', () => {
  const t = fakeTimers();
  const q = createUndoQueue(t.timers);
  const commit = counter();
  const revert = counter();
  const undo = q.schedule(commit.fn, revert.fn);
  q.schedule(commit.fn, revert.fn);
  assert.equal(q.pending(), 2);
  q.discard();
  assert.equal(q.pending(), 0);
  t.advance(10000);
  q.flush();
  undo();
  assert.equal(commit.count(), 0);
  assert.equal(revert.count(), 0);
  // The queue still works for the next session.
  q.schedule(commit.fn, revert.fn);
  t.advance(5000);
  assert.equal(commit.count(), 1);
});
