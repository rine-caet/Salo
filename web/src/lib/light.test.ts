import { test } from 'node:test';
import assert from 'node:assert/strict';
import { lightAt, lightFor, minuteOfDay, phaseAt } from './light.ts';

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

test('light_never_throws', () => {
  for (const m of [-1, 1440, NaN]) {
    const vars = lightAt(m);
    assert.equal(typeof vars['--canvas'], 'string', `minute ${m}`);
    channels(vars['--canvas']);
  }
});
