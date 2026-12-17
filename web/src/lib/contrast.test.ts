import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  contrastRatio,
  cssDeclarations,
  over,
  parseColor,
  resolveColour,
  type Rgb,
} from './contrast.ts';
import { lightFor, type LightMode, type Theme } from './light.ts';

// The tokens as the app ships them: read from app.css, so a changed value is checked here.
const fsModule = 'node:fs';
const { readFileSync } = (await import(fsModule)) as {
  readFileSync(path: URL, encoding: 'utf8'): string;
};
const css = readFileSync(new URL('../app.css', import.meta.url), 'utf8');
const dark = cssDeclarations(css, ':root');
const sandstone = { ...dark, ...cssDeclarations(css, '[data-theme="sandstone"]') };
const mossy = { ...dark, ...cssDeclarations(css, '[data-theme="mossy"]') };

const WHITE: Rgb = [255, 255, 255];
const BLACK: Rgb = [0, 0, 0];

test('contrast_ratio_matches_wcag', () => {
  assert.equal(contrastRatio(BLACK, WHITE), 21);
  assert.equal(contrastRatio(WHITE, BLACK), 21);
  assert.equal(contrastRatio([119, 119, 119], [119, 119, 119]), 1);
  // #767676 is the lightest grey that passes 4.5:1 on white.
  assert.ok(contrastRatio([118, 118, 118], WHITE) >= 4.5);
  assert.ok(contrastRatio([119, 119, 119], WHITE) < 4.5);
});

test('parses_hex_and_rgb', () => {
  assert.deepEqual(parseColor('#a89988'), { rgb: [168, 153, 136], alpha: 1 });
  assert.deepEqual(parseColor('#FFF'), { rgb: [255, 255, 255], alpha: 1 });
  assert.deepEqual(parseColor('rgb(22, 18, 16)'), { rgb: [22, 18, 16], alpha: 1 });
  assert.deepEqual(parseColor('rgba(217, 150, 67, 0.380)'), { rgb: [217, 150, 67], alpha: 0.38 });
  assert.throws(() => parseColor('var(--muted)'));
});

test('composites_like_the_browser', () => {
  assert.deepEqual(over(BLACK, WHITE, 0.5), [127.5, 127.5, 127.5]);
  assert.deepEqual(over([10, 20, 30], WHITE, 0), [10, 20, 30]);
  assert.deepEqual(over([10, 20, 30], [40, 50, 60], 1), [40, 50, 60]);
});

test('reads_tokens_from_css', () => {
  const sample = `
    :root { --a: #111111; --b: var(--a); }
    /* note */
    :root,
    .shell { --c: var(--b); }
    [data-theme="x"] { --a: #222222; }
    @layer components {
      .switch::after { background: var(--c); }
    }`;
  const root = cssDeclarations(sample, ':root');
  assert.equal(root['--a'], '#111111');
  assert.equal(resolveColour(root['--c'], root), '#111111');
  const x = { ...root, ...cssDeclarations(sample, '[data-theme="x"]') };
  assert.equal(resolveColour('1px solid var(--c)', x), '#222222');
  assert.equal(cssDeclarations(sample, '.switch::after').background, 'var(--c)');
});

const colour = (value: string, tokens: Record<string, string>) =>
  parseColor(resolveColour(value, tokens));

/** The card, raised and canvas surfaces, and the inset well over the card and the raised surface. */
function surfaces(mode: string, tokens: Record<string, string>) {
  const [theme, light] = mode.split(' ') as [Theme, LightMode];
  const v = lightFor(light, 0, theme);
  const canvas = parseColor(v['--canvas']).rgb;
  const card = parseColor(v['--card']).rgb;
  const raised = parseColor(v['--raised']).rgb;
  const well = colour(tokens['--well'], tokens);
  return {
    canvas,
    card,
    raised,
    'well on card': over(card, well.rgb, well.alpha),
    'well on raised': over(raised, well.rgb, well.alpha),
  };
}

const THEME_TOKENS = { walnut: dark, mossy, sandstone } as const;
const MODES = (['walnut', 'mossy', 'sandstone'] as const).flatMap((theme) =>
  (['morning', 'midday', 'golden', 'night'] as const).map(
    (light) => [`${theme} ${light}`, THEME_TOKENS[theme]] as const,
  ),
);

test('text_tokens_reach_4_5_on_every_surface', () => {
  const failures: string[] = [];
  for (const [mode, tokens] of MODES) {
    for (const [where, bg] of Object.entries(surfaces(mode, tokens))) {
      // Body and muted text appear everywhere, inputs included; accent inks on the three surfaces.
      const roles = where.startsWith('well')
        ? ['--cream', '--muted']
        : ['--cream', '--muted', '--sage-ink', '--terra-ink', '--teal-ink', '--amber-ink'];
      for (const role of roles) {
        const ratio = contrastRatio(colour(tokens[role], tokens).rgb, bg);
        if (ratio < 4.5) failures.push(`${mode} ${role} on ${where}: ${ratio.toFixed(2)}`);
      }
    }
  }
  assert.deepEqual(failures, []);
});

// The Hero recap tiles (RecapSheet) colour the workout and the boss damage with the accent inks
// on a well inside the sheet's card.
test('accent_inks_reach_4_5_on_the_well_on_card', () => {
  const failures: string[] = [];
  for (const [mode, tokens] of MODES) {
    const bg = surfaces(mode, tokens)['well on card'];
    for (const role of ['--sage-ink', '--teal-ink', '--terra-ink']) {
      const ratio = contrastRatio(colour(tokens[role], tokens).rgb, bg);
      if (ratio < 4.5) failures.push(`${mode} ${role}: ${ratio.toFixed(2)}`);
    }
  }
  assert.deepEqual(failures, []);
});

test('light_text_on_buttons_reaches_4_5', () => {
  const failures: string[] = [];
  for (const [mode, tokens] of MODES) {
    // --accent (old views' buttons) is the sage ink; Sandstone puts --on-sage text on it.
    const pairs: [string, string][] = [
      ['--on-sage', '--sage-btn'],
      ['--on-sage', '--terra-btn'],
      ['--on-sage', '--teal-btn'],
    ];
    if (mode.startsWith('sandstone')) pairs.push(['--on-sage', '--sage-ink']);
    for (const [fg, bg] of pairs) {
      const ratio = contrastRatio(colour(tokens[fg], tokens).rgb, colour(tokens[bg], tokens).rgb);
      if (ratio < 4.5) failures.push(`${mode} ${fg} on ${bg}: ${ratio.toFixed(2)}`);
    }
  }
  assert.deepEqual(failures, []);
});

test('mossy_theme_is_green_and_complete', () => {
  for (const role of ['--cream', '--muted', '--sage-btn', '--sage-ink', '--amber-ink']) {
    assert.ok(cssDeclarations(css, '[data-theme="mossy"]')[role], `mossy sets ${role}`);
  }
  assert.ok(cssDeclarations(css, ':root')['color-scheme'] === 'dark');
  assert.ok(cssDeclarations(css, '[data-theme="sandstone"]')['color-scheme'] === 'light');
});

test('switch_reaches_3_to_1_on_and_off', () => {
  const track = cssDeclarations(css, '.salo-switch');
  const knob = cssDeclarations(css, '.salo-switch::after');
  const onTrack = { ...track, ...cssDeclarations(css, '.salo-switch.on') };
  const onKnob = { ...knob, ...cssDeclarations(css, '.salo-switch.on::after') };
  const failures: string[] = [];
  for (const [mode, tokens] of MODES) {
    const s = surfaces(mode, tokens);
    const c = (value: string) => colour(value, tokens).rgb;
    const checks: [string, Rgb, Rgb][] = [
      ['off knob on its track', c(knob.background), c(track.background)],
      ['off track edge on the canvas', c(track.border), s.canvas],
      ['off track edge on a card', c(track.border), s.card],
      ['on knob on its track', c(onKnob.background), c(onTrack.background)],
      ['on track on the canvas', c(onTrack.background), s.canvas],
    ];
    for (const [what, fg, bg] of checks) {
      const ratio = contrastRatio(fg, bg);
      if (ratio < 3) failures.push(`${mode} ${what}: ${ratio.toFixed(2)}`);
    }
  }
  assert.deepEqual(failures, []);
});
