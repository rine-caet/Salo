import { test } from 'node:test';
import assert from 'node:assert/strict';
import { coerceTab, migrateLegacyAppearance, navTabs, phaseLabel, restorePreferences } from './appearance.ts';

test('nav_tabs', () => {
  // Bottom bar: Home · Train · Food · Plan · Profile; (+) floats above it. Nutrition-only swaps
  // Plan and Profile for Settings, which otherwise opens from Profile.
  assert.deepEqual(navTabs(false), ['home', 'workout', 'diet', 'plan', 'hero']);
  assert.deepEqual(navTabs(true), ['home', 'workout', 'diet', 'settings']);
});

test('legacy_theme', () => {
  assert.equal(migrateLegacyAppearance('light'), 'sandstone');
  assert.equal(migrateLegacyAppearance('dark'), 'walnut');
  assert.equal(migrateLegacyAppearance(null), 'walnut');
});

test('coerce_tab', () => {
  assert.equal(coerceTab('hero', true), 'home');
  assert.equal(coerceTab('hero', false), 'hero');
  assert.equal(coerceTab('home', true), 'home');
  assert.equal(coerceTab('recipes', false), 'home');
  assert.equal(coerceTab(null, false), 'home');
  // Settings is a page off Profile, still a place to come back to; Weight now lives in Food.
  assert.equal(coerceTab('settings', false), 'settings');
  assert.equal(coerceTab('weight', false), 'home');
});

test('nutrition_only_moves_off_hidden_tab', () => {
  assert.equal(coerceTab('plan', true), 'home');
  assert.equal(coerceTab('hero', true), 'home');
  assert.equal(coerceTab('settings', true), 'settings');
  assert.equal(coerceTab('plan', false), 'plan');
});

test('stored_preferences', () => {
  const defaults = {
    theme: 'meadow',
    light_mode: 'auto',
    window_light: true,
    default_rest_sec: 90,
    goal_weight_kg: null,
    water_goal_ml: 2000,
    glass_ml: 250,
    home_layout: null,
    home_used: [],
    updated_at: '1970-01-01T00:00:00+00:00',
  };
  // Fresh install, and a 0.1.x device on its first start after the update.
  assert.deepEqual(restorePreferences(null, null), defaults);
  assert.deepEqual(restorePreferences(null, 'light'), { ...defaults, theme: 'sandstone' });
  assert.deepEqual(restorePreferences(null, 'dark'), { ...defaults, theme: 'walnut' });
  // Every new theme survives the device's saved copy.
  assert.equal(restorePreferences(JSON.stringify({ theme: 'heather' }), null).theme, 'heather');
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
  // A saved copy is an existing account's: with no theme in it, it stays on Walnut.
  assert.deepEqual(old('dusk'), { ...defaults, theme: 'walnut', light_mode: 'golden' });
  assert.deepEqual(old('day'), { ...defaults, theme: 'walnut', light_mode: 'midday' });
  assert.deepEqual(old('dawn'), { ...defaults, theme: 'walnut', light_mode: 'morning' });
  assert.deepEqual(old('sandstone'), { ...defaults, theme: 'sandstone' });
  assert.deepEqual(
    restorePreferences(JSON.stringify({ light_mode: 'sun', window_light: 'yes', default_rest_sec: 120 }), null),
    { ...defaults, theme: 'walnut', default_rest_sec: 120 },
  );
});

test('phase_labels', () => {
  assert.equal(phaseLabel('dawn'), 'Dawn 05:00–06:29');
  assert.equal(phaseLabel('midday'), 'Midday 11:00–13:59');
  assert.equal(phaseLabel('golden'), 'Golden hour 17:30–18:59');
  assert.equal(phaseLabel('night'), 'Night 21:00–04:59');
});

test('restore keeps water and Home fields and drops bad ones', () => {
  const good = restorePreferences(
    JSON.stringify({
      water_goal_ml: 2500,
      glass_ml: 300,
      home_layout: [{ id: 'food', shown: true }, { id: 'water', shown: false }],
      home_used: ['food'],
    }),
    null,
  );
  assert.equal(good.water_goal_ml, 2500);
  assert.equal(good.glass_ml, 300);
  assert.deepEqual(good.home_layout, [{ id: 'food', shown: true }, { id: 'water', shown: false }]);
  assert.deepEqual(good.home_used, ['food']);

  const bad = restorePreferences(
    JSON.stringify({
      water_goal_ml: 'lots',
      glass_ml: 9999,
      home_layout: [{ id: 3 }, { id: 'quests', shown: 'yes' }, { id: 'boss', shown: true }],
      home_used: ['food', 7],
    }),
    null,
  );
  assert.equal(bad.water_goal_ml, 2000);
  assert.equal(bad.glass_ml, 250);
  assert.deepEqual(bad.home_layout, [{ id: 'boss', shown: true }]);
  assert.deepEqual(bad.home_used, ['food']);
  assert.equal(restorePreferences(JSON.stringify({ home_layout: 'x' }), null).home_layout, null);
});
