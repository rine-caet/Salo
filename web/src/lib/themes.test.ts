import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cssDeclarations, parseColor, resolveColour } from './contrast.ts';
import { lightFor } from './light.ts';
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
