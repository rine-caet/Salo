import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createResetHooks, createSessionEpoch } from './session.ts';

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
