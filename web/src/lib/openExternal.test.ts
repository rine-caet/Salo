import { afterEach, test } from 'node:test';
import assert from 'node:assert/strict';
import { openExternal } from './openExternal.ts';

const g = globalThis as unknown as { window?: unknown };
afterEach(() => {
  delete g.window;
});

test('open_external_uses_tauri_when_present', () => {
  const calls: unknown[][] = [];
  let opened = false;
  g.window = {
    __TAURI_INTERNALS__: { invoke: (...a: unknown[]) => (calls.push(a), Promise.resolve()) },
    open: () => (opened = true),
  };
  openExternal('https://e.com/a');
  assert.deepEqual(calls, [['plugin:opener|open_url', { url: 'https://e.com/a' }]]);
  assert.equal(opened, false);
});

test('open_external_uses_a_new_tab_in_the_browser', () => {
  const calls: unknown[][] = [];
  g.window = { open: (...a: unknown[]) => calls.push(a) };
  openExternal('https://e.com/a');
  assert.deepEqual(calls, [['https://e.com/a', '_blank', 'noopener,noreferrer']]);
});

test('open_external_ignores_unsafe_schemes', () => {
  const calls: unknown[][] = [];
  g.window = {
    __TAURI_INTERNALS__: { invoke: (...a: unknown[]) => (calls.push(a), Promise.resolve()) },
    open: (...a: unknown[]) => calls.push(a),
  };
  openExternal('javascript:alert(1)');
  openExternal('file:///etc/passwd');
  openExternal('not a url');
  assert.equal(calls.length, 0);
  openExternal('mailto:a@e.com');
  openExternal('http://e.com');
  assert.equal(calls.length, 2);
});
