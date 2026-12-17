import { test } from 'node:test';
import assert from 'node:assert/strict';
import { coerceTab, migrateLegacyAppearance, navTabs, phaseLabel, restorePreferences } from './appearance.ts';

test('nav_tabs', () => {
  // Bottom bar: Train · Food · (+) · Plan · Profile. Nutrition-only swaps Plan and Profile for
  // Settings, which otherwise opens from Profile.
  assert.deepEqual(navTabs(false), ['workout', 'diet', 'plan', 'hero']);
  assert.deepEqual(navTabs(true), ['workout', 'diet', 'settings']);
});

test('legacy_theme', () => {
  assert.equal(migrateLegacyAppearance('light'), 'sandstone');
  assert.equal(migrateLegacyAppearance('dark'), 'walnut');
  assert.equal(migrateLegacyAppearance(null), 'walnut');
});

test('coerce_tab', () => {
  assert.equal(coerceTab('hero', true), 'diet');
  assert.equal(coerceTab('hero', false), 'hero');
  assert.equal(coerceTab('recipes', false), 'diet');
  assert.equal(coerceTab(null, false), 'diet');
  // Settings is a page off Profile, still a place to come back to; Weight now lives in Food.
  assert.equal(coerceTab('settings', false), 'settings');
  assert.equal(coerceTab('weight', false), 'diet');
});

test('nutrition_only_moves_off_hidden_tab', () => {
  assert.equal(coerceTab('plan', true), 'diet');
  assert.equal(coerceTab('hero', true), 'diet');
  assert.equal(coerceTab('settings', true), 'settings');
  assert.equal(coerceTab('plan', false), 'plan');
});

test('stored_preferences', () => {
  const defaults = {
    theme: 'walnut',
    light_mode: 'auto',
    window_light: true,
    default_rest_sec: 90,
    goal_weight_kg: null,
    updated_at: '1970-01-01T00:00:00+00:00',
  };
  // Fresh install, and a 0.1.x device on its first start after the update.
  assert.deepEqual(restorePreferences(null, null), defaults);
  assert.deepEqual(restorePreferences(null, 'light'), { ...defaults, theme: 'sandstone' });
  assert.deepEqual(restorePreferences(null, 'dark'), defaults);
  // A saved copy wins over a leftover legacy key.
  const saved = JSON.stringify({ ...defaults, light_mode: 'golden', window_light: false, goal_weight_kg: 72.5 });
  assert.deepEqual(restorePreferences(saved, 'light'), {
    ...defaults,
    light_mode: 'golden',
    window_light: false,
    goal_weight_kg: 72.5,
  });
  // Corrupt or foreign values fall back field by field.
  assert.deepEqual(restorePreferences('not json', null), defaults);
  assert.deepEqual(restorePreferences('null', 'light'), { ...defaults, theme: 'sandstone' });
  // A v0.2.0 device's saved copy: old light modes map onto the new ones and the theme.
  const old = (light_mode: string) => restorePreferences(JSON.stringify({ light_mode }), null);
  assert.deepEqual(old('dusk'), { ...defaults, light_mode: 'golden' });
  assert.deepEqual(old('day'), { ...defaults, light_mode: 'midday' });
  assert.deepEqual(old('dawn'), { ...defaults, light_mode: 'morning' });
  assert.deepEqual(old('sandstone'), { ...defaults, theme: 'sandstone' });
  assert.deepEqual(
    restorePreferences(JSON.stringify({ light_mode: 'sun', window_light: 'yes', default_rest_sec: 120 }), null),
    { ...defaults, default_rest_sec: 120 },
  );
});

test('phase_labels', () => {
  assert.equal(phaseLabel('dawn'), 'Dawn 05:00–06:29');
  assert.equal(phaseLabel('midday'), 'Midday 11:00–13:59');
  assert.equal(phaseLabel('golden'), 'Golden hour 17:30–18:59');
  assert.equal(phaseLabel('night'), 'Night 21:00–04:59');
});
