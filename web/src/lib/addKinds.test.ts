import { test } from 'node:test';
import assert from 'node:assert/strict';
import { addKinds } from './addKinds.ts';

test('add_kinds', () => {
  assert.deepEqual(addKinds(false), ['food', 'quest', 'weight', 'workout']);
  assert.deepEqual(addKinds(true), ['food', 'weight', 'workout']);
});
