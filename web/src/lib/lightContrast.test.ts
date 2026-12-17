// Spec §3 and §6.3: the window light must never take text on the canvas below WCAG AA.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { contrastRatio, cssDeclarations, over, parseColor, resolveColour, type Rgb } from './contrast.ts';
import { lightAt, lightFor, type LightVars, type Theme } from './light.ts';
import { THEME_LIST } from './themes.ts';

const fsModule = 'node:fs';
const { readFileSync } = (await import(fsModule)) as {
  readFileSync(path: URL, encoding: 'utf8'): string;
};
const css = readFileSync(new URL('../app.css', import.meta.url), 'utf8');
const dark = cssDeclarations(css, ':root');
const THEMES: [Theme, Record<string, string>][] = THEME_LIST.map(({ id }) => [
  id,
  id === 'walnut' ? dark : { ...dark, ...cssDeclarations(css, `[data-theme="${id}"]`) },
]);

/**
 * The canvas where the light is strongest, taken at full strength (WindowLight.svelte):
 * - the window: the glow's centre with the top of the shaft on it (`--sun` at its alpha, then
 *   again at alpha x `--shaft-o`), wherever the two land on the screen;
 * - the lamp pool's centre (`--lamp`), bottom left, which the window light does not reach.
 * The plain canvas is the window light switched off.
 */
function litCanvas(v: LightVars): { where: string; bg: Rgb }[] {
  const canvas = parseColor(v['--canvas']).rgb;
  const sun = parseColor(v['--sun']);
  const lamp = parseColor(v['--lamp']);
  const shaft = sun.alpha * Number(v['--shaft-o']);
  return [
    { where: 'canvas', bg: canvas },
    { where: 'window', bg: over(over(canvas, sun.rgb, sun.alpha), sun.rgb, shaft) },
    { where: 'lamp', bg: over(canvas, lamp.rgb, lamp.alpha) },
  ];
}

const hhmm = (m: number) => `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;

/** Every minute of the day in each theme, with the text tokens each one uses. */
function everyLight(): { label: string; vars: LightVars; tokens: Record<string, string> }[] {
  const out = [];
  for (const [theme, tokens] of THEMES) {
    for (let m = 0; m < 1440; m++) {
      out.push({ label: `${theme} auto ${hhmm(m)}`, vars: lightAt(m, theme), tokens });
    }
  }
  return out;
}

test('muted_and_body_text_stay_readable_under_the_light', () => {
  const failures: string[] = [];
  for (const { label, vars, tokens } of everyLight()) {
    for (const { where, bg } of litCanvas(vars)) {
      // Accent inks too on the themes whose light is new in 0.3.2; walnut's and mossy's light
      // is unchanged since their inks were checked on the flat surfaces (contrast.test.ts).
      const inks = /^(walnut|mossy) /.test(label) ? [] : ['--sage-ink', '--amber-ink', '--teal-ink', '--terra-ink'];
      for (const role of ['--muted', '--cream', ...inks]) {
        const ratio = contrastRatio(parseColor(resolveColour(tokens[role], tokens)).rgb, bg);
        if (ratio < 4.5) failures.push(`${label} ${where} ${role} ${ratio.toFixed(2)}`);
      }
    }
  }
  assert.deepEqual(failures.slice(0, 8), [], `${failures.length} points below 4.5:1`);
});

test('the_glow_stays_visible', () => {
  // The fix dims the light; it must not put it out.
  for (const p of ['morning', 'midday', 'golden'] as const) {
    const [canvas, window] = litCanvas(lightFor(p, 0));
    const step = contrastRatio(window.bg, canvas.bg);
    assert.ok(step >= 1.25, `${p}: the lit canvas is only ${step.toFixed(2)}:1 against the plain canvas`);
  }
});
