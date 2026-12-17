import { test } from 'node:test';
import assert from 'node:assert/strict';
import { lightAt, lightFor, minuteOfDay, phaseAt, skyFor, type LightVars, type Theme } from './light.ts';

import { THEME_LIST } from './themes.ts';

const THEMES: Theme[] = THEME_LIST.map((t) => t.id);

function channels(css: string): number[] {
  const m = css.match(/^rgba?\(([^)]*)\)$/);
  assert.ok(m, `not an rgb colour: ${css}`);
  return m[1].split(',').map((s) => Number(s.trim()));
}

test('phase_boundaries', () => {
  const at = (h: number, m = 0) => phaseAt(h * 60 + m);
  assert.equal(at(4, 59), 'night');
  assert.equal(at(5), 'dawn');
  assert.equal(at(6, 29), 'dawn');
  assert.equal(at(6, 30), 'morning');
  assert.equal(at(10, 59), 'morning');
  assert.equal(at(11), 'midday');
  assert.equal(at(14), 'afternoon');
  assert.equal(at(16), 'late');
  assert.equal(at(17, 30), 'golden');
  assert.equal(at(19), 'dusk');
  assert.equal(at(20, 59), 'dusk');
  assert.equal(at(21), 'night');
  assert.equal(at(0), 'night');
  assert.equal(at(23, 59), 'night');
});

test('shaft_peaks_at_midday', () => {
  const o = (h: number, m = 0) => Number(lightAt(h * 60 + m)['--shaft-o']);
  for (const [h, m] of [[8, 0], [16, 30], [18, 0], [2, 0]]) {
    assert.ok(o(12) > o(h, m), `noon ${o(12)} vs ${h}:${m} ${o(h, m)}`);
  }
  for (let m = 0; m < 1440; m++) assert.ok(Number(lightAt(m)['--shaft-o']) <= 0.6, `minute ${m}`);
});

test('skew_follows_the_sun', () => {
  const skew = (m: number) => Number(lightAt(m)['--skew'].replace('deg', ''));
  for (let m = 0; m < 1440; m++) assert.ok(Math.abs(skew(m)) <= 28, `minute ${m}`);
  for (const m of [5 * 60 + 45, 8 * 60]) assert.ok(skew(m) > 0, `morning ${m}`);
  assert.ok(Math.abs(skew(12 * 60 + 30)) < 1);
  for (const m of [15 * 60, 16 * 60 + 45, 18 * 60, 20 * 60]) assert.ok(skew(m) < 0, `afternoon ${m}`);
});

test('shaft_is_short_at_midday', () => {
  const h = (m: number) => parseFloat(lightAt(m)['--shaft-h']);
  assert.ok(h(12 * 60 + 30) < h(5 * 60 + 45));
  assert.ok(h(12 * 60 + 30) < h(18 * 60 + 15));
});

test('no_visible_step', () => {
  for (const theme of THEMES) {
    for (let m = 0; m < 1440; m++) {
      const a = lightAt(m, theme);
      const b = lightAt((m + 1) % 1440, theme);
      for (const k of ['--canvas', '--card', '--raised'] as const) {
        const ca = channels(a[k]);
        const cb = channels(b[k]);
        for (let i = 0; i < 3; i++) {
          assert.ok(Math.abs(ca[i] - cb[i]) <= 2, `${theme} ${k} channel ${i} steps at minute ${m}`);
        }
      }
      for (const k of ['--sun', '--lamp'] as const) {
        assert.ok(Math.abs(channels(a[k])[3] - channels(b[k])[3]) <= 0.01, `${theme} ${k} at ${m}`);
      }
      const sk = (v: LightVars) => Number(v['--skew'].replace('deg', ''));
      assert.ok(Math.abs(sk(a) - sk(b)) <= 1, `${theme} skew at ${m}`);
    }
  }
});

test('fixed_modes_and_themes', () => {
  assert.deepEqual(lightFor('golden', 0), lightFor('golden', 720));
  assert.deepEqual(lightFor('midday', 0), lightAt(12 * 60 + 30));
  for (const m of [0, 400, 800, 1200]) assert.deepEqual(lightFor('auto', m), lightAt(m));
  const sum = (css: string) => channels(css).slice(0, 3).reduce((s, v) => s + v, 0);
  assert.ok(sum(lightFor('auto', 0, 'sandstone')['--canvas']) > 600);
  const [r, g] = channels(lightAt(720, 'mossy')['--canvas']);
  assert.ok(g > r, 'mossy canvas is green');
  const [wr, wg] = channels(lightAt(720)['--canvas']);
  assert.ok(wr > wg, 'walnut canvas is brown');
});

test('minute_of_day_local', () => {
  assert.equal(minuteOfDay(new Date(2026, 0, 1, 23, 59)), 1439);
  assert.equal(minuteOfDay(new Date(2026, 0, 1, 0, 0)), 0);
});

const SKY_COLOURS = ['--sky-top', '--sky-low', '--orb'] as const;
const SKY_POSITIONS = ['--ox', '--oy'] as const;
const pct = (v: string) => Number(v.replace('%', ''));

test('sky_keyframes_exact', () => {
  assert.equal(skyFor('auto', 12 * 60 + 30)['--sky-top'], 'rgb(143, 179, 196)');
  assert.equal(skyFor('auto', 0)['--sky-low'], 'rgb(38, 58, 74)');
  assert.equal(skyFor('golden', 0)['--orb'], 'rgb(255, 196, 107)');
  assert.equal(skyFor('midday', 0)['--ox'], '50%');
  // The sun crosses the window east to west.
  const ox = (m: number) => pct(skyFor('auto', m)['--ox']);
  assert.ok(ox(6 * 60) < ox(9 * 60) && ox(9 * 60) < ox(12 * 60 + 30) && ox(12 * 60 + 30) < ox(18 * 60));
});

test('sky_no_visible_step', () => {
  for (let m = 0; m < 1439; m++) {
    const a = skyFor('auto', m);
    const b = skyFor('auto', m + 1);
    for (const k of SKY_COLOURS) {
      const ca = channels(a[k]);
      const cb = channels(b[k]);
      for (let i = 0; i < 3; i++) {
        assert.ok(Math.abs(ca[i] - cb[i]) <= 2, `${k} channel ${i} steps at minute ${m}`);
      }
    }
    for (const k of SKY_POSITIONS) {
      assert.ok(Math.abs(pct(a[k]) - pct(b[k])) <= 1, `${k} steps at minute ${m}`);
    }
  }
});

test('sky_wraps_at_midnight', () => {
  const a = skyFor('auto', 1439);
  const b = skyFor('auto', 0);
  for (const k of SKY_COLOURS) {
    const ca = channels(a[k]);
    const cb = channels(b[k]);
    for (let i = 0; i < 3; i++) assert.ok(Math.abs(ca[i] - cb[i]) <= 1, `${k} channel ${i}`);
  }
  for (const k of SKY_POSITIONS) assert.ok(Math.abs(pct(a[k]) - pct(b[k])) <= 1, k);
});

test('sky_fixed_modes', () => {
  assert.deepEqual(skyFor('night', 0), skyFor('night', 720));
});

test('sky_shares_the_light_keyframes', () => {
  // The window and the room light must agree on the phase at every keyframe hour.
  for (const [minute, phase] of [[0, 'night'], [8 * 60, 'morning'], [12 * 60 + 30, 'midday'], [18 * 60 + 15, 'golden']] as const) {
    assert.deepEqual(skyFor('auto', minute), skyFor(phase, 0), `${phase} at ${minute}`);
  }
});

test('light_never_throws', () => {
  for (const m of [-1, 1440, NaN]) {
    const vars = lightAt(m);
    assert.equal(typeof vars['--canvas'], 'string', `minute ${m}`);
    channels(vars['--canvas']);
  }
});

const fsModule = 'node:fs';
const { readFileSync } = (await import(fsModule)) as {
  readFileSync(path: URL, encoding: 'utf8'): string;
};

test('walnut_and_mossy_unchanged', () => {
  // Captured from 0.3.1 before the six new themes: the old themes render exactly as before.
  const snap = JSON.parse(readFileSync(new URL('./light-0.3.0.snapshot.json', import.meta.url), 'utf8'));
  for (const theme of ['walnut', 'mossy'] as const) {
    for (const m of [0, 420, 720, 1110]) assert.deepEqual(lightFor('auto', m, theme), snap[`${theme} ${m}`]);
  }
});

test('dark_themes_follow_walnuts_day', () => {
  // Rainy window's night canvas is its base (#34424c) moved by walnut's night-minus-midday offset.
  const walnutNight = channels(lightFor('night', 0)['--canvas']);
  const walnutNoon = channels(lightFor('midday', 0)['--canvas']);
  const base = [0x34, 0x42, 0x4c];
  const want = base.map((v, i) => Math.min(255, Math.max(0, v + walnutNight[i] - walnutNoon[i])));
  assert.deepEqual(channels(lightFor('night', 0, 'rainy')['--canvas']), want);
  assert.deepEqual(channels(lightFor('midday', 0, 'heather')['--canvas']), [0x44, 0x3e, 0x58]);
});

test('light_themes_keep_the_moving_light', () => {
  for (const theme of ['meadow', 'sandstone'] as const) {
    const am = lightAt(7 * 60, theme);
    const pm = lightAt(17 * 60, theme);
    assert.notEqual(am['--sx'], pm['--sx'], `${theme} sun moves`);
    assert.notEqual(am['--skew'], pm['--skew'], `${theme} shaft slants`);
    const alpha = (v: LightVars) => channels(v['--sun'])[3];
    assert.ok(alpha(lightFor('midday', 0, theme)) > alpha(lightFor('night', 0, theme)), `${theme} noon is brighter`);
    // Fixed surfaces and no lamp on a light theme.
    assert.equal(am['--canvas'], pm['--canvas']);
    assert.equal(channels(am['--lamp'])[3], 0);
  }
});
