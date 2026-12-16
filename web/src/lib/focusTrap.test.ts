import { test } from 'node:test';
import assert from 'node:assert/strict';
import { trapTab } from './focusTrap.ts';

test('tab_inside_the_sheet_is_left_to_the_browser', () => {
  assert.equal(trapTab(3, 0, false), null);
  assert.equal(trapTab(3, 1, false), null);
  assert.equal(trapTab(3, 1, true), null);
  assert.equal(trapTab(3, 2, true), null);
});

test('tab_wraps_at_either_end', () => {
  assert.equal(trapTab(3, 2, false), 0);
  assert.equal(trapTab(3, 0, true), 2);
  assert.equal(trapTab(1, 0, false), 0);
  assert.equal(trapTab(1, 0, true), 0);
});

test('focus_outside_the_list_comes_back_in', () => {
  // The sheet itself (tabindex -1) or anything behind it.
  assert.equal(trapTab(3, -1, false), 0);
  assert.equal(trapTab(3, -1, true), 2);
});

test('a_sheet_with_nothing_to_focus_keeps_focus', () => {
  assert.equal(trapTab(0, -1, false), -1);
  assert.equal(trapTab(0, -1, true), -1);
});
