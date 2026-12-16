import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatWeight, kgToLb, LB_PER_KG, lbToKg } from './units.ts';

test('one_pound_factor', () => {
  assert.equal(LB_PER_KG, 2.20462);
  assert.equal(kgToLb(1), 2.20462);
  assert.equal(kgToLb(0), 0);
  assert.equal(lbToKg(2.20462), 1);
  assert.ok(Math.abs(lbToKg(kgToLb(82.5)) - 82.5) < 1e-9);
});

test('format_weight_uses_the_factor', () => {
  assert.equal(formatWeight(80, true), '176.4 lb');
  assert.equal(formatWeight(80, false), '80.0 kg');
});
