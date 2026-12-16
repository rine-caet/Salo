import { test } from 'node:test';
import assert from 'node:assert/strict';
import { lightAt, lightFor, minuteOfDay, phaseAt, skyFor } from './light.ts';

function channels(css: string): number[] {
  const m = css.match(/^rgba?\(([^)]*)\)$/);
  assert.ok(m, `not an rgb colour: ${css}`);
  return m[1].split(',').map((s) => Number(s.trim()));
}

test('phase_boundaries', () => {
  assert.equal(phaseAt(299), 'night');
  assert.equal(phaseAt(300), 'dawn');
  assert.equal(phaseAt(539), 'dawn');
  assert.equal(phaseAt(540), 'day');
  assert.equal(phaseAt(1019), 'day');
  assert.equal(phaseAt(1020), 'dusk');
  assert.equal(phaseAt(1259), 'dusk');
  assert.equal(phaseAt(1260), 'night');
  assert.equal(phaseAt(0), 'night');
  assert.equal(phaseAt(1439), 'night');
});

test('keyframe_surfaces_exact', () => {
  assert.equal(lightAt(0)['--canvas'], 'rgb(22, 18, 16)');
  assert.equal(lightAt(7 * 60 + 30)['--canvas'], 'rgb(28, 25, 27)');
  assert.equal(lightAt(13 * 60)['--card'], 'rgb(44, 36, 30)');
  assert.equal(lightAt(19 * 60)['--raised'], 'rgb(53, 43, 35)');
});

test('no_visible_step', () => {
  for (let m = 0; m < 1439; m++) {
    const a = lightAt(m);
    const b = lightAt(m + 1);
    for (const k of ['--canvas', '--card', '--raised'] as const) {
      const ca = channels(a[k]);
      const cb = channels(b[k]);
      for (let i = 0; i < 3; i++) {
        assert.ok(Math.abs(ca[i] - cb[i]) <= 2, `${k} channel ${i} steps at minute ${m}`);
      }
    }
    for (const k of ['--sun', '--lamp'] as const) {
      const da = channels(a[k])[3];
      const db = channels(b[k])[3];
      assert.ok(Math.abs(da - db) <= 0.01, `${k} alpha steps at minute ${m}`);
    }
  }
});

test('wraps_at_midnight', () => {
  const a = lightAt(1439);
  const b = lightAt(0);
  for (const k of ['--canvas', '--card', '--raised'] as const) {
    const ca = channels(a[k]);
    const cb = channels(b[k]);
    for (let i = 0; i < 3; i++) assert.ok(Math.abs(ca[i] - cb[i]) <= 1, `${k} channel ${i}`);
  }
});

test('fixed_modes', () => {
  assert.deepEqual(lightFor('dusk', 0), lightFor('dusk', 720));
  assert.equal(lightFor('dusk', 0)['--canvas'], 'rgb(31, 25, 21)');
  for (const m of [0, 400, 800, 1200]) assert.deepEqual(lightFor('auto', m), lightAt(m));
  const sum = (css: string) => channels(css).slice(0, 3).reduce((s, v) => s + v, 0);
  assert.ok(sum(lightFor('sandstone', 0)['--canvas']) > 600);
  assert.ok(sum(lightFor('sandstone', 0)['--canvas']) > sum(lightAt(13 * 60)['--canvas']));
});

test('minute_of_day_local', () => {
  assert.equal(minuteOfDay(new Date(2026, 0, 1, 23, 59)), 1439);
  assert.equal(minuteOfDay(new Date(2026, 0, 1, 0, 0)), 0);
});

const SKY_COLOURS = ['--sky-top', '--sky-low', '--orb'] as const;
const SKY_POSITIONS = ['--ox', '--oy'] as const;
const pct = (v: string) => Number(v.replace('%', ''));

test('sky_keyframes_exact', () => {
  assert.equal(skyFor('auto', 13 * 60)['--sky-top'], 'rgb(143, 179, 196)');
  assert.equal(skyFor('auto', 0)['--sky-low'], 'rgb(38, 58, 74)');
  assert.equal(skyFor('dusk', 0)['--orb'], 'rgb(255, 196, 107)');
  assert.equal(skyFor('day', 0)['--ox'], '50%');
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
  assert.deepEqual(skyFor('sandstone', 0), skyFor('day', 0));
});

test('sky_shares_the_light_keyframes', () => {
  // The window and the room light must agree on the phase at every keyframe hour.
  for (const [minute, phase] of [[0, 'night'], [7 * 60 + 30, 'dawn'], [13 * 60, 'day'], [19 * 60, 'dusk']] as const) {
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
