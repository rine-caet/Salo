import { test } from 'node:test';
import assert from 'node:assert/strict';
import { isTextEntry, navHidden } from './navLayout.ts';

test('nav_hides_while_the_keyboard_is_open', () => {
  assert.equal(navHidden(500, 844), true);
  assert.equal(navHidden(844, 844), false);
  assert.equal(navHidden(700, 844), false);
  assert.equal(navHidden(0, 0), false);
});

// The Android WebView resizes the whole page for the keyboard, so the bar also hides while a
// text field has focus.
test('text_entry_hides_the_nav', () => {
  assert.equal(isTextEntry({ tagName: 'INPUT', type: 'text', isContentEditable: false }), true);
  assert.equal(isTextEntry({ tagName: 'INPUT', type: 'number', isContentEditable: false }), true);
  assert.equal(isTextEntry({ tagName: 'TEXTAREA', type: '', isContentEditable: false }), true);
  assert.equal(isTextEntry({ tagName: 'DIV', type: '', isContentEditable: true }), true);
  assert.equal(isTextEntry({ tagName: 'INPUT', type: 'checkbox', isContentEditable: false }), false);
  assert.equal(isTextEntry({ tagName: 'BUTTON', type: 'button', isContentEditable: false }), false);
  assert.equal(isTextEntry(null), false);
});
