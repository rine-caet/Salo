import { test } from 'node:test';
import assert from 'node:assert/strict';
import { coerceTab, migrateLegacyAppearance, navTabs, phaseLabel, restorePreferences } from './appearance.ts';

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

test('nutrition_only_moves_off_hidden_tab', () => {
  assert.equal(coerceTab('plan', true), 'diet');
  assert.equal(coerceTab('hero', true), 'diet');
  assert.equal(coerceTab('settings', true), 'settings');
  assert.equal(coerceTab('plan', false), 'plan');
});

test('stored_preferences', () => {
  const defaults = {
    light_mode: 'auto',
    window_light: true,
    default_rest_sec: 90,
    goal_weight_kg: null,
    updated_at: '1970-01-01T00:00:00+00:00',
  };
  // Fresh install, and a 0.1.x device on its first start after the update.
  assert.deepEqual(restorePreferences(null, null), defaults);
  assert.deepEqual(restorePreferences(null, 'light'), { ...defaults, light_mode: 'sandstone' });
  assert.deepEqual(restorePreferences(null, 'dark'), defaults);
  // A saved copy wins over a leftover legacy key.
  const saved = JSON.stringify({ ...defaults, light_mode: 'dusk', window_light: false, goal_weight_kg: 72.5 });
  assert.deepEqual(restorePreferences(saved, 'light'), {
    ...defaults,
    light_mode: 'dusk',
    window_light: false,
    goal_weight_kg: 72.5,
  });
  // Corrupt or foreign values fall back field by field.
  assert.deepEqual(restorePreferences('not json', null), defaults);
  assert.deepEqual(restorePreferences('null', 'light'), { ...defaults, light_mode: 'sandstone' });
  assert.deepEqual(
    restorePreferences(JSON.stringify({ light_mode: 'sun', window_light: 'yes', default_rest_sec: 120 }), null),
    { ...defaults, default_rest_sec: 120 },
  );
});

test('phase_labels', () => {
  assert.equal(phaseLabel('dawn'), 'Dawn 05:00–08:59');
  assert.equal(phaseLabel('day'), 'Day 09:00–16:59');
  assert.equal(phaseLabel('dusk'), 'Dusk 17:00–20:59');
  assert.equal(phaseLabel('night'), 'Night 21:00–04:59');
});
