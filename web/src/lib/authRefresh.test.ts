import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createRefresher, refreshOutcome } from './authRefresh.ts';

test('refresh_outcome_ends_the_session_only_on_a_refusal_of_the_stored_token', () => {
  assert.equal(refreshOutcome(200, 'rt', 'rt'), 'refreshed');
  assert.equal(refreshOutcome(401, 'rt', 'rt'), 'expired');
  assert.equal(refreshOutcome(403, 'rt', 'rt'), 'expired');
  // Another tab rotated the token while this refresh was out: its new tokens are good.
  assert.equal(refreshOutcome(401, 'rt', 'rt2'), 'rotated-elsewhere');
  // A restarting server, a busy one, or no network keep the session for a later try.
  assert.equal(refreshOutcome(502, 'rt', 'rt'), 'failed');
  assert.equal(refreshOutcome(500, 'rt', 'rt'), 'failed');
  assert.equal(refreshOutcome(429, 'rt', 'rt'), 'failed');
  assert.equal(refreshOutcome(null, 'rt', 'rt'), 'failed');
  // Signed out in another tab meanwhile.
  assert.equal(refreshOutcome(401, 'rt', null), 'expired');
});

function harness(reply: (token: string) => Promise<{ status: number; json(): Promise<unknown> }>) {
  const store = { rt: 'rt' as string | null, saved: [] as unknown[], cleared: 0, expired: 0, posts: 0 };
  const refresh = createRefresher({
    readRefreshToken: () => store.rt,
    post: (token) => {
      store.posts += 1;
      return reply(token);
    },
    save: (body) => {
      store.saved.push(body);
      store.rt = (body as { refresh_token: string }).refresh_token;
    },
    clear: () => {
      store.cleared += 1;
      store.rt = null;
    },
    onExpired: () => {
      store.expired += 1;
    },
  });
  return { store, refresh };
}

const json = (status: number, body: unknown = {}) => ({ status, json: async () => body });

test('refresher_saves_new_tokens', async () => {
  const { store, refresh } = harness(async () => json(200, { refresh_token: 'rt2' }));
  assert.equal(await refresh(), true);
  assert.equal(store.rt, 'rt2');
  assert.equal(store.cleared, 0);
});

test('refresher_signs_out_on_401_with_the_same_stored_token', async () => {
  const { store, refresh } = harness(async () => json(401));
  assert.equal(await refresh(), false);
  assert.equal(store.cleared, 1);
  assert.equal(store.expired, 1);
});

test('refresher_keeps_the_session_on_502_and_network_errors', async () => {
  const bad = harness(async () => json(502));
  assert.equal(await bad.refresh(), false);
  assert.equal(bad.store.rt, 'rt');
  assert.equal(bad.store.cleared + bad.store.expired, 0);

  const offline = harness(async () => {
    throw new TypeError('Failed to fetch');
  });
  assert.equal(await offline.refresh(), false);
  assert.equal(offline.store.rt, 'rt');
  assert.equal(offline.store.cleared + offline.store.expired, 0);
});

test('refresher_keeps_tokens_another_tab_rotated_and_retries_with_them', async () => {
  const { store, refresh } = harness(async () => {
    store.rt = 'rt-from-tab-b';
    return json(401, { error: 'refresh token has been revoked' });
  });
  assert.equal(await refresh(), true);
  assert.equal(store.rt, 'rt-from-tab-b');
  assert.equal(store.cleared + store.expired, 0);
});

test('refresher_runs_one_refresh_at_a_time', async () => {
  let release: () => void = () => undefined;
  const { store, refresh } = harness(
    () => new Promise((r) => (release = () => r(json(200, { refresh_token: 'rt2' })))),
  );
  const a = refresh();
  const b = refresh();
  release();
  assert.deepEqual(await Promise.all([a, b]), [true, true]);
  assert.equal(store.posts, 1);
});

test('refresher_without_a_token_does_nothing', async () => {
  const { store, refresh } = harness(async () => json(200));
  store.rt = null;
  assert.equal(await refresh(), false);
  assert.equal(store.posts, 0);
  assert.equal(store.expired, 0);
});
