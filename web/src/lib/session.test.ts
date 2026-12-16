import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createResetHooks, createSessionEpoch, signOutSteps, type SignOutDeps } from './session.ts';

test('a_check_holds_while_the_session_lasts', () => {
  const epoch = createSessionEpoch();
  const live = epoch.capture();
  assert.equal(live(), true);
  assert.equal(live(), true);
});

test('sign_out_ends_every_earlier_check', () => {
  const epoch = createSessionEpoch();
  const before = epoch.capture();
  epoch.bump();
  const after = epoch.capture();
  assert.equal(before(), false);
  assert.equal(after(), true);
  epoch.bump();
  assert.equal(after(), false);
});

test('a_late_response_is_dropped', async () => {
  // A load started for account A answers after A signed out: its result must not land.
  const epoch = createSessionEpoch();
  let shown: string | null = null;
  let answer!: (v: string) => void;
  const load = (async () => {
    const live = epoch.capture();
    const data = await new Promise<string>((r) => (answer = r));
    if (live()) shown = data;
  })();
  epoch.bump();
  answer('account A diary');
  await load;
  assert.equal(shown, null);
});

test('reset_hooks_all_run', async () => {
  const hooks = createResetHooks();
  const ran: string[] = [];
  hooks.add(() => void ran.push('diet'));
  hooks.add(async () => {
    await Promise.resolve();
    ran.push('workout');
  });
  await hooks.run();
  assert.deepEqual(ran.sort(), ['diet', 'workout']);
});

test('a_failing_hook_does_not_stop_the_others', async () => {
  const hooks = createResetHooks();
  const ran: string[] = [];
  hooks.add(() => {
    throw new Error('broken store');
  });
  hooks.add(async () => {
    throw new Error('broken async store');
  });
  hooks.add(() => void ran.push('hero'));
  await hooks.run();
  assert.deepEqual(ran, ['hero']);
});

test('a_hook_can_unregister', async () => {
  const hooks = createResetHooks();
  let calls = 0;
  const off = hooks.add(() => void calls++);
  await hooks.run();
  off();
  await hooks.run();
  assert.equal(calls, 1);
});

test('the_run_waits_for_async_hooks', async () => {
  const hooks = createResetHooks();
  let done = false;
  hooks.add(async () => {
    await new Promise((r) => setTimeout(r, 5));
    done = true;
  });
  await hooks.run();
  assert.equal(done, true);
});

// --- Sign-out order -------------------------------------------------------------------------

/** A fake outbox and server: ops go out only with a live token while online. */
function signOutWorld(opts: { online: boolean; waiting?: string[]; refuse?: number }) {
  const w = {
    online: opts.online,
    token: true,
    queue: [...(opts.waiting ?? [])],
    sent: [] as string[],
    calls: [] as string[],
    hooks: [] as (() => void | Promise<void>)[],
  };
  const deps = (over: Partial<SignOutDeps> = {}): SignOutDeps => ({
    userId: 'a',
    discardUnsynced: false,
    canFlush: true,
    async flush() {
      w.calls.push('flush');
      if (!w.online || !w.token) throw new Error('offline');
      w.sent.push(...w.queue);
      w.queue = [];
      return { rejected: opts.refuse ?? 0 };
    },
    async queued() {
      w.calls.push('queued');
      return w.queue.length;
    },
    endSession() {
      w.calls.push('endSession');
    },
    async runResetHooks() {
      w.calls.push('hooks');
      for (const h of w.hooks) await h();
    },
    async logout() {
      w.calls.push('logout');
      w.token = false;
    },
    async clearLocal() {
      w.calls.push('clearLocal');
    },
    async dropQueued() {
      w.calls.push('dropQueued');
      const n = w.queue.length;
      w.queue = [];
      return n;
    },
    ...over,
  });
  return { w, deps };
}

test('an_op_a_reset_hook_queues_is_sent_before_logout', async () => {
  // The reviewer's case: nothing waiting, then a store's reset hook commits its deferred
  // delete (Plan 5's Undo window). It must reach the server with the old token.
  const { w, deps } = signOutWorld({ online: true });
  w.hooks.push(() => void w.queue.push('delete_set'));
  const res = await signOutSteps(deps());
  assert.deepEqual(res, { signedOut: true, unsynced: 0, rejected: 0 });
  assert.deepEqual(w.sent, ['delete_set']);
  assert.deepEqual(w.queue, []);
});

test('an_op_a_reset_hook_queues_offline_waits_for_the_next_sign_in', async () => {
  const { w, deps } = signOutWorld({ online: false });
  w.hooks.push(() => void w.queue.push('delete_set'));
  const res = await signOutSteps(deps());
  assert.equal(res.signedOut, true);
  assert.deepEqual(w.queue, ['delete_set'], 'kept in the outbox, stamped to its user');
  assert.ok(!w.calls.includes('dropQueued'));
});

test('an_op_queued_during_logout_is_kept', async () => {
  const { w, deps } = signOutWorld({ online: true });
  const res = await signOutSteps(
    deps({
      async logout() {
        w.calls.push('logout');
        w.queue.push('score_habit');
        w.token = false;
      },
    }),
  );
  assert.equal(res.signedOut, true);
  assert.deepEqual(w.queue, ['score_habit']);
});

test('waiting_changes_stop_sign_out_until_discarded', async () => {
  const { w, deps } = signOutWorld({ online: false, waiting: ['log_weight'] });
  const first = await signOutSteps(deps());
  assert.deepEqual(first, { signedOut: false, unsynced: 1, rejected: 0 });
  assert.ok(!w.calls.includes('logout') && !w.calls.includes('hooks'));
  w.hooks.push(() => void w.queue.push('delete_set'));
  const second = await signOutSteps(deps({ discardUnsynced: true }));
  assert.deepEqual(second, { signedOut: true, unsynced: 1, rejected: 0 });
  assert.deepEqual(w.queue, [], 'discarding drops what is left, the hook op included');
});

test('the_last_flush_runs_after_the_hooks_and_before_logout', async () => {
  const { w, deps } = signOutWorld({ online: true });
  await signOutSteps(deps());
  assert.deepEqual(w.calls, ['flush', 'queued', 'endSession', 'hooks', 'flush', 'logout', 'clearLocal']);
});

test('refusals_from_both_flushes_are_reported', async () => {
  const { w, deps } = signOutWorld({ online: true, waiting: ['log_weight'], refuse: 1 });
  w.hooks.push(() => void w.queue.push('delete_set'));
  const res = await signOutSteps(deps());
  assert.equal(res.rejected, 2);
});

test('no_user_just_clears', async () => {
  const { w, deps } = signOutWorld({ online: true });
  const res = await signOutSteps(deps({ userId: null }));
  assert.deepEqual(res, { signedOut: true, unsynced: 0, rejected: 0 });
  assert.deepEqual(w.calls, ['endSession', 'hooks', 'logout', 'clearLocal']);
});
