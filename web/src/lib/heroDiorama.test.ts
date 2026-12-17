import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  DIORAMA_H,
  DIORAMA_W,
  ORB_RADIUS,
  TAPESTRY_FRAME,
  dioramaBackground,
  drawDiorama,
  orbCentre,
  type DioramaCtx,
} from './heroDiorama.ts';
import { skyFor } from './light.ts';

type Rect = [string, number, number, number, number];

class Recorder implements DioramaCtx {
  fillStyle: string | object = '';
  imageSmoothingEnabled = true;
  rects: Rect[] = [];
  cleared: number[][] = [];
  fillRect(x: number, y: number, w: number, h: number): void {
    this.rects.push([String(this.fillStyle), x, y, w, h]);
  }
  clearRect(x: number, y: number, w: number, h: number): void {
    this.cleared.push([x, y, w, h]);
  }
}

const empty = (n: number) => Array.from({ length: n }, () => Array<string | null>(n).fill(null));
const full = (n: number, colour: string) => Array.from({ length: n }, () => Array<string | null>(n).fill(colour));

function draw(scene: Partial<Parameters<typeof drawDiorama>[1]> = {}): Recorder {
  const ctx = new Recorder();
  drawDiorama(ctx, { hero: empty(16), pet: null, tapestry: empty(12), bob: 0, ...scene });
  return ctx;
}

test('tapestry_cells_at_layout', () => {
  const tapestry = empty(12);
  tapestry[0][0] = '#aabbcc';
  tapestry[11][11] = '#112233';
  const { rects } = draw({ tapestry });
  assert.ok(rects.some((r) => r.join() === ['#aabbcc', 18, 18, 4, 4].join()));
  assert.ok(rects.some((r) => r.join() === ['#112233', 62, 62, 4, 4].join()));
});

test('hero_bobs', () => {
  const hero = empty(16);
  hero[0][0] = '#010203';
  assert.deepEqual(draw({ hero, bob: -2 }).rects.at(-1), ['#010203', 102, 36, 6, 6]);
  assert.deepEqual(draw({ hero, bob: 0 }).rects.at(-1), ['#010203', 102, 38, 6, 6]);
});

test('pet_on_sill', () => {
  const pet = empty(7);
  pet[6][0] = '#0a0b0c';
  const rect = draw({ pet, bob: 0 }).rects.at(-1)!;
  assert.deepEqual(rect, ['#0a0b0c', 214, 129, 5, 5]);
  assert.equal(rect[2] + rect[4], 134, 'bottom edge is the sill');
});

test('pet_counter_bobs', () => {
  const pet = empty(7);
  pet[0][0] = '#0a0b0c';
  assert.deepEqual(draw({ pet, bob: -2 }).rects.at(-1), ['#0a0b0c', 214, 101, 5, 5]);
});

test('null_cells_skipped', () => {
  const { rects } = draw();
  assert.equal(rects.length, 14); // sill 2 + lights 11 + frame 1
  assert.deepEqual(rects[0], ['#3b2b20', 0, 134, 300, 24]);
  assert.deepEqual(rects[1], ['#523c2e', 0, 134, 300, 4]);
  assert.deepEqual(rects[13], ['#2a201a', 15, 15, 54, 54]);
});

test('fairy_lights_alternate', () => {
  const lights = draw().rects.slice(2, 13);
  assert.deepEqual(lights[0], ['#d99643', 12, 6, 3, 3]);
  assert.deepEqual(lights[1], ['#f8e3a3', 38, 9, 3, 3]);
  assert.deepEqual(lights[10], ['#d99643', 272, 6, 3, 3]);
});

test('scene_fits_canvas', () => {
  for (const bob of [0, -2, 2]) {
    const { rects } = draw({ hero: full(16, '#111111'), pet: full(7, '#222222'), tapestry: full(12, '#333333'), bob });
    for (const [, x, y, w, h] of rects) {
      assert.ok(x >= 0 && y >= 0 && x + w <= DIORAMA_W && y + h <= DIORAMA_H, `rect ${x},${y},${w},${h} at bob ${bob}`);
    }
  }
});

test('oversized_grids_are_cropped_to_their_slot', () => {
  const { rects } = draw({ hero: full(24, '#111111'), tapestry: full(20, '#333333') });
  for (const [, x, y, w, h] of rects) assert.ok(x + w <= DIORAMA_W && y + h <= DIORAMA_H);
});

test('ragged_grids_do_not_throw', () => {
  const hero: (string | null)[][] = [['#010203'], [], [null, '#040506']];
  const rects = draw({ hero, tapestry: [] }).rects;
  assert.ok(rects.some((r) => r.join() === ['#010203', 102, 38, 6, 6].join()));
  assert.ok(rects.some((r) => r.join() === ['#040506', 108, 50, 6, 6].join()));
});

test('clears_and_turns_smoothing_off', () => {
  const ctx = draw();
  assert.deepEqual(ctx.cleared, [[0, 0, DIORAMA_W, DIORAMA_H]]);
  assert.equal(ctx.imageSmoothingEnabled, false);
  assert.equal(DIORAMA_W, 300);
  assert.equal(DIORAMA_H, 158);
});

test('background_layers', () => {
  const css = dioramaBackground(skyFor('midday', 0));
  assert.ok(css.includes('circle at 50% 14.4%'), css);
  assert.ok(css.includes('rgb(143, 179, 196) 0%'), css);
  assert.ok(css.includes('#6d462b 100%'), css);
  assert.ok(css.indexOf('radial-gradient') < css.indexOf('linear-gradient'), 'orb sits over the sky');
});

test('background_orb_anchored_to_the_scene_box', () => {
  // The window is wider than the 300px scene on desktop and the canvas is centred, so the orb
  // layer is sized and centred like the canvas: --ox/--oy then mean the same scene point everywhere.
  const css = dioramaBackground(skyFor('midday', 0));
  assert.ok(css.includes('transparent 7px) center / min(100%, 300px) 100% no-repeat'), css);
  assert.ok(css.indexOf('no-repeat') < css.indexOf('linear-gradient'), 'only the orb layer is sized');
});

test('orb_geometry_matches_the_gradient', () => {
  const c = orbCentre(skyFor('midday', 0));
  assert.equal(c.x, 150); // 50% of 300
  assert.ok(Math.abs(c.y - 0.144 * DIORAMA_H) < 1e-9); // 14.4% of 158
  assert.equal(ORB_RADIUS, 7);
});

test('orb_never_hidden_behind_the_tapestry', () => {
  // Every keyframe hour and every 15 minutes of the day (the keyframes are 4:30, 6:30, 8:30,
  // 10:30, 16:00, 18:00, 20:00, 22:00 and midnight).
  const minutes = new Set([270, 390, 510, 630, 960, 1080, 1200, 1320, 0]);
  for (let m = 0; m < 1440; m += 15) minutes.add(m);
  const f = TAPESTRY_FRAME;
  for (const m of [...minutes].sort((a, b) => a - b)) {
    const { x, y } = orbCentre(skyFor('auto', m));
    const inside =
      x - ORB_RADIUS >= f.x && x + ORB_RADIUS <= f.x + f.w && y - ORB_RADIUS >= f.y && y + ORB_RADIUS <= f.y + f.h;
    assert.ok(!inside, `the orb is wholly behind the tapestry frame at minute ${m} (centre ${x.toFixed(1)}, ${y.toFixed(1)})`);
  }
});
