import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  cloneGrid,
  cloneGrid16,
  createEmptyGrid,
  createEmptyGrid16,
  type PixelGrid16,
} from './pixelHero.ts';

test('generic_grids', () => {
  const empty = createEmptyGrid(12);
  assert.equal(empty.length, 12);
  for (const row of empty) {
    assert.equal(row.length, 12);
    assert.ok(row.every((cell) => cell === null));
  }

  // A ragged grid: the copy is 12x12 and pads what is missing with null.
  const source: PixelGrid16 = [['#aabbcc', null], ['#112233']];
  const copy = cloneGrid(source, 12);
  assert.equal(copy.length, 12);
  for (const row of copy) assert.equal(row.length, 12);
  assert.equal(copy[0][0], '#aabbcc');
  assert.equal(copy[1][0], '#112233');
  assert.equal(copy[1][1], null);
  assert.equal(copy[11][11], null);

  // A deep copy: changing the copy leaves the source alone.
  copy[0][0] = '#000000';
  copy[1].fill('#ffffff');
  assert.equal(source[0][0], '#aabbcc');
  assert.deepEqual(source[1], ['#112233']);

  // The 16x16 helpers are the generic ones at 16.
  assert.deepEqual(createEmptyGrid16(), createEmptyGrid(16));
  assert.deepEqual(cloneGrid16(source), cloneGrid(source, 16));
});

test('clone_grid_normalises_old_shapes', () => {
  // A cached 0.1.x or damaged grid must draw: never throw, never leave undefined cells.
  const odd = [null, 'abc', [1, '#ffffff', undefined, {}]] as unknown as PixelGrid16;
  assert.deepEqual(cloneGrid(odd, 4), [
    [null, null, null, null],
    [null, null, null, null],
    [null, '#ffffff', null, null],
    [null, null, null, null],
  ]);
  assert.deepEqual(cloneGrid(null as unknown as PixelGrid16, 2), [
    [null, null],
    [null, null],
  ]);
});
