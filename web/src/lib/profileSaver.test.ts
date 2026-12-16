import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createProfileSaver, customMacrosOf } from './profileSaver.ts';
import type { ProfileDto, ProfileResponse } from './types';

const START: ProfileDto = {
  sex: 'male',
  age_years: 34,
  height_cm: 178,
  current_weight_kg: 82,
  activity_level: 'moderately_active',
  goal_type: 'lose',
  weekly_rate_kg: 0.5,
  macro_preset: 'custom',
  custom_macros: { protein_g: 140, carbs_g: 210, fat_g: 65, kcal: null },
  include_exercise_in_budget: false,
  unit_system: 'metric',
};

const settle = () => new Promise((r) => setTimeout(r, 0));

/** A server that holds each PUT until `answer()`; the store's profile follows its answers. */
function slowServer(failFirst = false) {
  let profile: ProfileDto = structuredClone(START);
  const sent: ProfileDto[] = [];
  const waiting: (() => void)[] = [];
  const save = createProfileSaver({
    current: () => profile,
    put: (next) => {
      sent.push(structuredClone(next));
      const fail = failFirst && sent.length === 1;
      return new Promise<ProfileResponse>((resolve, reject) =>
        waiting.push(() => (fail ? reject(new Error('offline')) : resolve({ profile: next, targets: null }))),
      );
    },
    accept: (res) => {
      if (res.profile) profile = res.profile;
    },
  });
  return {
    save,
    sent,
    profile: () => profile,
    /** Answers every PUT in turn, including ones queued behind it. */
    async answerAll() {
      await settle();
      while (waiting.length > 0) {
        waiting.shift()!();
        await settle();
      }
    },
  };
}

test('quick_macro_edits_keep_both', async () => {
  const s = slowServer();
  // Settings › Targets: Protein, then Carbs, both before the first save is answered.
  const protein = s.save((p) => ({ custom_macros: { ...customMacrosOf(p, null), protein_g: 150 } }));
  const carbs = s.save((p) => ({ custom_macros: { ...customMacrosOf(p, null), carbs_g: 220 } }));
  await s.answerAll();
  await Promise.all([protein, carbs]);
  assert.equal(s.sent.length, 2);
  assert.equal(s.sent[1].custom_macros?.protein_g, 150);
  assert.deepEqual(s.profile().custom_macros, { protein_g: 150, carbs_g: 220, fat_g: 65, kcal: null });
});

test('double_toggle_returns_to_start', async () => {
  const s = slowServer();
  const toggle = (p: ProfileDto) => ({ include_exercise_in_budget: !p.include_exercise_in_budget });
  const first = s.save(toggle);
  const second = s.save(toggle);
  await s.answerAll();
  await Promise.all([first, second]);
  assert.deepEqual(
    s.sent.map((p) => p.include_exercise_in_budget),
    [true, false],
  );
  assert.equal(s.profile().include_exercise_in_budget, false);
});

test('plain_patches_still_merge', async () => {
  const s = slowServer();
  const a = s.save({ age_years: 35 });
  const b = s.save({ height_cm: 180 });
  await s.answerAll();
  await Promise.all([a, b]);
  assert.equal(s.profile().age_years, 35);
  assert.equal(s.profile().height_cm, 180);
});

test('failed_save_does_not_block_the_next', async () => {
  const s = slowServer(true);
  const failed = s.save({ age_years: 99 });
  const next = s.save((p) => ({ height_cm: p.height_cm + 2 }));
  const failure = assert.rejects(failed);
  await s.answerAll();
  await failure;
  await next;
  assert.equal(s.profile().age_years, 34);
  assert.equal(s.profile().height_cm, 180);
});

test('custom_macros_seed_from_targets', () => {
  const targets = {
    bmr_kcal: 1700, tdee_kcal: 2300, daily_adjustment_kcal: -300, target_kcal: 2000,
    safety_floor_applied: false, safety_warning: null, protein_g: 120, carbs_g: 200, fat_g: 60,
    fiber_g: 30, sugar_g: 50, sodium_mg: 2300,
  };
  assert.deepEqual(customMacrosOf({ ...START, custom_macros: null }, targets), {
    protein_g: 120, carbs_g: 200, fat_g: 60, kcal: null,
  });
  assert.deepEqual(customMacrosOf(START, targets), START.custom_macros);
});
