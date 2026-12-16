import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createPendingDeletes } from './pendingDeletes.ts';

function fakeTimers() {
  let next = 0;
  const live = new Map<number, () => void>();
  return {
    set: (fn: () => void) => {
      const id = ++next;
      live.set(id, fn);
      return id;
    },
    clear: (id: unknown) => {
      live.delete(id as number);
    },
    runAll: () => {
      const fns = [...live.values()];
      live.clear();
      fns.forEach((fn) => fn());
    },
    count: () => live.size,
  };
}

test('restore_within_the_window_cancels_the_delete', () => {
  const t = fakeTimers();
  const pending = createPendingDeletes(t.set, t.clear);
  const sent: string[] = [];
  pending.schedule('q1', () => sent.push('q1'));
  assert.equal(pending.has('q1'), true);
  assert.equal(pending.cancel('q1'), true);
  assert.equal(pending.has('q1'), false);
  t.runAll();
  assert.deepEqual(sent, []);
  // Nothing pending: cancelling again says so.
  assert.equal(pending.cancel('q1'), false);
});

test('the_delete_runs_once_after_the_window', () => {
  const t = fakeTimers();
  const pending = createPendingDeletes(t.set, t.clear);
  const sent: string[] = [];
  pending.schedule('q1', () => sent.push('q1'));
  t.runAll();
  assert.deepEqual(sent, ['q1']);
  assert.equal(pending.has('q1'), false);
});

test('scheduling_again_replaces_the_earlier_timer', () => {
  const t = fakeTimers();
  const pending = createPendingDeletes(t.set, t.clear);
  const sent: string[] = [];
  pending.schedule('q1', () => sent.push('first'));
  pending.schedule('q1', () => sent.push('second'));
  assert.equal(t.count(), 1);
  t.runAll();
  assert.deepEqual(sent, ['second']);
});

test('user_reset_cancels_every_pending_delete', () => {
  const t = fakeTimers();
  const pending = createPendingDeletes(t.set, t.clear);
  const sent: string[] = [];
  pending.schedule('q1', () => sent.push('q1'));
  pending.schedule('q2', () => sent.push('q2'));
  pending.cancelAll();
  assert.equal(t.count(), 0);
  t.runAll();
  assert.deepEqual(sent, []);
  assert.equal(pending.has('q1') || pending.has('q2'), false);
});
