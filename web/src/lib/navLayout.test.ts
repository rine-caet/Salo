import { test } from 'node:test';
import assert from 'node:assert/strict';
import { navHidden } from './navLayout.ts';

test('nav_hides_while_the_keyboard_is_open', () => {
  assert.equal(navHidden(500, 844), true);
  assert.equal(navHidden(844, 844), false);
  assert.equal(navHidden(700, 844), false);
  assert.equal(navHidden(0, 0), false);
});
