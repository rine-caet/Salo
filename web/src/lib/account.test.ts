import { test } from 'node:test';
import assert from 'node:assert/strict';
import { inviteStatus, passwordProblem } from './account.ts';
import { cameraError, friendlyError } from './errors.ts';

test('password_needs_8_characters_and_a_matching_repeat', () => {
  assert.equal(passwordProblem('short', 'short'), 'Use at least 8 characters.');
  assert.equal(passwordProblem('long enough', 'long enougH'), 'The two passwords are not the same.');
  assert.equal(passwordProblem('long enough', 'long enough'), null);
  // Characters, not bytes: 8 letters of any script are enough.
  assert.equal(passwordProblem('пароль12', 'пароль12'), null);
  assert.equal(passwordProblem('🌿🌿🌿🌿🌿🌿🌿', '🌿🌿🌿🌿🌿🌿🌿'), 'Use at least 8 characters.');
});

test('invite_status_says_used_expired_or_ready', () => {
  const now = Date.parse('2026-12-24T12:00:00Z');
  const inv = (used_by: string | null, expires_at: string) => ({
    code: 'SALO-AAAA-BBBB',
    created_at: '2026-12-20T12:00:00Z',
    expires_at,
    used_by,
  });
  assert.deepEqual(inviteStatus(inv('u2', '2026-12-30T00:00:00Z'), now), { label: 'Used', usable: false });
  assert.deepEqual(inviteStatus(inv('u2', '2026-12-01T00:00:00Z'), now), { label: 'Used', usable: false });
  assert.deepEqual(inviteStatus(inv(null, '2026-12-24T11:59:59Z'), now), { label: 'Expired', usable: false });
  assert.deepEqual(inviteStatus(inv(null, '2026-12-30T00:00:00Z'), now), { label: 'Not used yet', usable: true });
  // A date the app cannot read is not called expired.
  assert.deepEqual(inviteStatus(inv(null, 'soon'), now), { label: 'Not used yet', usable: true });
});

const apiError = (status: number, message: string) => Object.assign(new Error(message), { status });

test('network_errors_read_plainly', () => {
  const unreachable = friendlyError(new TypeError('Failed to fetch'), 'fallback');
  assert.match(unreachable, /^Can’t reach your Salo server/);
  assert.match(friendlyError(new DOMException('timed out', 'TimeoutError'), 'x'), /^Can’t reach/);
  assert.match(friendlyError(new SyntaxError('Unexpected token <'), 'x'), /isn’t a Salo server/);
  assert.match(friendlyError(apiError(502, 'Request failed (502)'), 'x'), /^Your Salo server had a problem/);
  assert.match(friendlyError(apiError(503, 'database is locked'), 'x'), /^Your Salo server had a problem/);
  assert.match(friendlyError(apiError(429, 'too many attempts'), 'x'), /^Too many tries/);
  assert.match(friendlyError(apiError(404, 'Server responded with HTTP 404'), 'x'), /isn’t a Salo server/);
});

test('server_messages_keep_their_words_in_sentence_case', () => {
  assert.equal(
    friendlyError(apiError(401, 'invalid username or password'), 'x'),
    'Invalid username or password.',
  );
  assert.equal(friendlyError(apiError(400, 'Invite code has expired.'), 'x'), 'Invite code has expired.');
  // A bare status (a 422 from a form the server could not read) falls back.
  assert.equal(friendlyError(apiError(422, 'Request failed (422)'), 'Check the numbers.'), 'Check the numbers.');
  // App errors (a too-old server, an empty address) pass through.
  assert.equal(friendlyError(new Error('Enter a server address'), 'x'), 'Enter a server address');
  assert.equal(friendlyError('nope', 'Something went wrong.'), 'Something went wrong.');
});

test('camera_errors_read_plainly', () => {
  const named = (name: string, message = '') => Object.assign(new Error(message), { name });
  assert.deepEqual(cameraError(named('NotAllowedError', 'Permission denied')), {
    message: 'Salo isn’t allowed to use the camera. Allow it in the browser or phone settings, or type the barcode below.',
    needsSettings: true,
  });
  assert.match(cameraError(named('NotFoundError')).message, /^No camera found/);
  assert.match(cameraError(named('OverconstrainedError')).message, /^No camera found/);
  assert.match(cameraError(named('NotReadableError', 'Could not start video source')).message, /another app/);
  assert.match(cameraError('NotAllowedError: Permission dismissed').message, /isn’t allowed/);
  assert.match(cameraError(new Error('weird html5-qrcode failure')).message, /^The camera didn’t start/);
  assert.equal(cameraError(new Error('weird')).needsSettings, false);
});
