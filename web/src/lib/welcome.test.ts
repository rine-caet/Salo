import { test } from 'node:test';
import assert from 'node:assert/strict';
import { authModeFor, welcomeVariant } from './welcome.ts';

test('welcome variant follows whether the server has accounts', () => {
  assert.equal(welcomeVariant(false), 'new-server');
  assert.equal(welcomeVariant(true), 'invited');
});

test('auth mode for each welcome choice', () => {
  assert.equal(authModeFor('sign-in', true), 'login');
  assert.equal(authModeFor('sign-in', false), 'register');
  assert.equal(authModeFor('join', true), 'register');
  assert.equal(authModeFor('set-up', false), 'register');
});
