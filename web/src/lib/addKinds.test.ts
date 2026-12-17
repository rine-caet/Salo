import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ADD_KIND_META, addKinds, shouldShowAddHint } from './addKinds.ts';

test('add_kinds', () => {
  assert.deepEqual(addKinds(false), ['food', 'quest', 'weight', 'workout']);
  assert.deepEqual(addKinds(true), ['food', 'weight', 'workout']);
});

test('add_kinds_labels', () => {
  assert.equal(ADD_KIND_META.workout.hint, 'Session, cardio or rest');
  assert.equal(ADD_KIND_META.quest.icon, 'plan');
  assert.deepEqual(ADD_KIND_META, {
    food: { label: 'Food', hint: 'Meal or snack', icon: 'diet' },
    quest: { label: 'Quest', hint: 'Habit, daily or to-do', icon: 'plan' },
    weight: { label: 'Weight', hint: "Today's weigh-in", icon: 'weight' },
    workout: { label: 'Workout', hint: 'Session, cardio or rest', icon: 'workout' },
  });
});

test('should_show_add_hint', () => {
  assert.equal(shouldShowAddHint(false, 0), true);
  assert.equal(shouldShowAddHint(true, 0), false);
  assert.equal(shouldShowAddHint(false, 3), false);
});
