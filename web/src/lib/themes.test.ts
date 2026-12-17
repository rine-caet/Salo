import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cssDeclarations, parseColor, resolveColour } from './contrast.ts';
import { LIGHT_VAR_NAMES, lightFor } from './light.ts';
import { DEFAULT_NEW_THEME, THEME_LIST, themeMeta } from './themes.ts';

const fsModule = 'node:fs';
const { readFileSync } = (await import(fsModule)) as {
  readFileSync(path: URL, encoding: 'utf8'): string;
};
const css = readFileSync(new URL('../app.css', import.meta.url), 'utf8');
const root = cssDeclarations(css, ':root');
const tokensOf = (id: string) => ({ ...root, ...cssDeclarations(css, `[data-theme="${id}"]`) });
const hex = (c: string) => {
  const [r, g, b] = parseColor(c).rgb;
  return '#' + [r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
};

test('nine_themes_in_picker_order', () => {
  assert.deepEqual(
    THEME_LIST.map((t) => [t.id, t.label, t.kind]),
    [
      ['meadow', 'Meadow linen', 'light'],
      ['sandstone', 'Sandstone', 'light'],
      ['honey', 'Honey oak', 'light'],
      ['terracotta', 'Terracotta', 'light'],
      ['driftwood', 'Driftwood', 'light'],
      ['rainy', 'Rainy window', 'dark'],
      ['heather', 'Heather', 'dark'],
      ['mossy', 'Mossy cabin', 'dark'],
      ['walnut', 'Walnut', 'dark'],
    ],
  );
  assert.equal(DEFAULT_NEW_THEME, 'meadow');
  assert.equal(themeMeta('rainy').label, 'Rainy window');
});

test('swatches_match_tokens', () => {
  for (const t of THEME_LIST) {
    const tokens = tokensOf(t.id);
    assert.equal(t.swatch.button, hex(resolveColour(tokens['--sage-btn'], tokens)), `${t.id} button`);
    assert.equal(t.swatch.ink, hex(resolveColour(tokens['--amber-ink'], tokens)), `${t.id} ink`);
    const midday = lightFor('midday', 720, t.id);
    assert.equal(t.swatch.canvas, hex(midday['--canvas']), `${t.id} canvas`);
    assert.equal(t.swatch.card, hex(midday['--card']), `${t.id} card`);
  }
});

test('light_themes_declare_light_color_scheme', () => {
  for (const t of THEME_LIST) {
    const scheme = tokensOf(t.id)['color-scheme'];
    assert.equal(scheme, t.kind === 'light' ? 'light' : 'dark', t.id);
  }
});

test('light_variables_are_set_on_the_root_only', () => {
  // WindowLight writes the time-of-day surfaces on <html>; a copy on .salo-shell would hide them
  // from the app and freeze it at that value all day.
  for (const t of THEME_LIST) {
    const shell = cssDeclarations(css, `[data-theme="${t.id}"] .salo-shell`);
    const frozen = LIGHT_VAR_NAMES.filter((n) => n in shell);
    assert.deepEqual(frozen, [], `${t.id} sets light variables on .salo-shell`);
  }
});

test('light_themes_css_surfaces_match_the_light', () => {
  // The static surfaces paint before the light starts; on light themes they are the light's own.
  for (const t of THEME_LIST.filter((x) => x.kind === 'light')) {
    const tokens = tokensOf(t.id);
    const midday = lightFor('midday', 720, t.id);
    for (const k of ['--canvas', '--card', '--raised'] as const) {
      assert.equal(hex(tokens[k]), hex(midday[k]), `${t.id} ${k}`);
    }
  }
});
