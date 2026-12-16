import { test } from 'node:test';
import assert from 'node:assert/strict';
import { coerceTab, migrateLegacyAppearance, navTabs } from './appearance.ts';

test('nav_tabs', () => {
  assert.deepEqual(navTabs(false), ['workout', 'diet', 'weight', 'plan', 'hero', 'settings']);
  assert.deepEqual(navTabs(true), ['workout', 'diet', 'weight', 'settings']);
});

test('legacy_theme', () => {
  assert.equal(migrateLegacyAppearance('light'), 'sandstone');
  assert.equal(migrateLegacyAppearance('dark'), 'auto');
  assert.equal(migrateLegacyAppearance(null), 'auto');
});

test('coerce_tab', () => {
  assert.equal(coerceTab('hero', true), 'diet');
  assert.equal(coerceTab('hero', false), 'hero');
  assert.equal(coerceTab('recipes', false), 'diet');
  assert.equal(coerceTab(null, false), 'diet');
});
