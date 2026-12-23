import { test } from 'node:test';
import assert from 'node:assert/strict';
import { ADD_KIND_META, addKinds, foodLogDate, shouldShowAddHint } from './addKinds.ts';

test('add_kinds', () => {
  assert.deepEqual(addKinds(false), ['food', 'water', 'quest', 'weight', 'workout', 'journal']);
  // Nutrition-only hides Plan, so the + sheet is the way into the journal there.
  assert.deepEqual(addKinds(true), ['food', 'water', 'weight', 'workout', 'journal']);
});

test('add_kinds_labels', () => {
  assert.equal(ADD_KIND_META.workout.hint, 'Session, cardio or rest');
  assert.equal(ADD_KIND_META.quest.icon, 'plan');
  assert.deepEqual(ADD_KIND_META, {
    food: { label: 'Food', hint: 'Meal or snack', icon: 'diet' },
    water: { label: 'Water', hint: 'Glass, cup or bottle', icon: 'water' },
    quest: { label: 'Quest', hint: 'Habit, daily or to-do', icon: 'plan' },
    weight: { label: 'Weight', hint: "Today's weigh-in", icon: 'weight' },
    workout: { label: 'Workout', hint: 'Session, cardio or rest', icon: 'workout' },
    journal: { label: 'Journal', hint: 'Write about today', icon: 'journal' },
  });
});

test('should_show_add_hint', () => {
  assert.equal(shouldShowAddHint(false, 0), true);
  assert.equal(shouldShowAddHint(true, 0), false);
  assert.equal(shouldShowAddHint(false, 3), false);
});

// (+) > Food logs to the day the Food tab shows; everywhere else (no date on screen) to today.
test('food_logs_to_the_day_the_food_tab_shows', () => {
  const today = '2026-12-24';
  assert.equal(foodLogDate({ tab: 'diet', dietSub: 'food', activeDate: '2026-12-22', today }), '2026-12-22');
  assert.equal(foodLogDate({ tab: 'diet', dietSub: 'weight', activeDate: '2026-12-22', today }), today);
  assert.equal(foodLogDate({ tab: 'home', dietSub: 'food', activeDate: '2026-12-22', today }), today);
  assert.equal(foodLogDate({ tab: 'workout', dietSub: 'food', activeDate: '2026-12-22', today }), today);
  assert.equal(foodLogDate({ tab: 'diet', dietSub: 'food', activeDate: today, today }), today);
});
