import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  REQUIRED_API_LEVEL,
  SERVER_TOO_OLD_MESSAGE,
  ServerTooOldError,
  isServerTooOld,
  readyToSend,
  syncGate,
} from './serverVersion.ts';

test('too_old', () => {
  // A 0.1.x server sends no api_level at all.
  assert.equal(isServerTooOld({}), true);
  assert.equal(isServerTooOld({ api_level: null }), true);
  assert.equal(isServerTooOld({ api_level: 1 }), true);
  // 0.2.0 servers reject the 0.3.0 theme and light modes.
  assert.equal(isServerTooOld({ api_level: 2 }), true);
  // 0.3.0 servers refuse save_journal, and refused ops are dropped.
  assert.equal(isServerTooOld({ api_level: 3 }), true);
  // 0.3.1 servers refuse the six new theme names, which drops the whole preferences op.
  assert.equal(isServerTooOld({ api_level: 4 }), true);
  assert.equal(REQUIRED_API_LEVEL, 7);
});

test('level 5 server is too old', () => {
  // 0.3.3 servers refuse add_water and drop the new preference fields.
  assert.equal(isServerTooOld({ api_level: 5 }), true);
});

test('level 6 server is too old', () => {
  // 0.4.0-pre4 servers count journal words differently and can refuse an entry the app allows.
  assert.equal(isServerTooOld({ api_level: 6 }), true);
  assert.equal(isServerTooOld({ api_level: 7 }), false);
});

test('message_exact', () => {
  assert.equal(
    SERVER_TOO_OLD_MESSAGE,
    'Your Salo server is older than this app — update the server',
  );
});

test('too_old_error_carries_message_and_version', () => {
  const err = new ServerTooOldError('0.1.1');
  assert.ok(err instanceof Error);
  assert.equal(err.message, SERVER_TOO_OLD_MESSAGE);
  assert.equal(err.version, '0.1.1');
});

// An app that started offline does not know its server's level yet: it asks before sending any
// op, so a queued add_water never reaches a 0.3.3 server.
test('sync asks the server level first when it is unknown', () => {
  assert.equal(syncGate(null, false), 'check');
  assert.equal(syncGate(6, false), 'go');
  assert.equal(syncGate(5, true), 'stop');
  assert.equal(syncGate(null, true), 'stop');
});

// Pull-to-refresh and sign-out flush too: they ask first when the level is unknown.
test('ready_to_send_checks_an_unknown_server_first', async () => {
  let checks = 0;
  const state = (level: number | null, tooOld: boolean, after?: { level: number; tooOld: boolean }) => {
    const s = { level, tooOld };
    return {
      apiLevel: () => s.level,
      tooOld: () => s.tooOld,
      check: async () => {
        checks += 1;
        if (!after) return false;
        s.level = after.level;
        s.tooOld = after.tooOld;
        return true;
      },
    };
  };
  assert.equal(await readyToSend(state(7, false)), true);
  assert.equal(checks, 0);
  assert.equal(await readyToSend(state(5, true)), false);
  assert.equal(checks, 0);
  // Unknown and unreachable: nothing goes out.
  assert.equal(await readyToSend(state(null, false)), false);
  assert.equal(checks, 1);
  // Unknown, then too old: nothing goes out.
  assert.equal(await readyToSend(state(null, false, { level: 6, tooOld: true })), false);
  assert.equal(await readyToSend(state(null, false, { level: 7, tooOld: false })), true);
  assert.equal(checks, 3);
});
