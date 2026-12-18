import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  availableCards,
  cardTeaches,
  dayDots,
  DEFAULT_LAYOUT,
  greeting,
  isDayOne,
  mergeLayout,
  monthsFor,
  moveCard,
  newlySeen,
  withVisibleOrder,
  HOME_CARD_META,
  cardLabel,
  questsToday,
  stripDayLabel,
  recapState,
  upNext,
  weekDays,
  type UpNextInput,
} from './home.ts';

test('default layout hides training', () => {
  assert.deepEqual(
    DEFAULT_LAYOUT.map((c) => c.id),
    ['water', 'food', 'quests', 'weight', 'boss', 'journal', 'training'],
  );
  assert.equal(DEFAULT_LAYOUT.find((c) => c.id === 'training')!.shown, false);
  assert.ok(DEFAULT_LAYOUT.filter((c) => c.id !== 'training').every((c) => c.shown));
});

test('mergeLayout drops unknown and duplicate ids', () => {
  const merged = mergeLayout(
    [
      { id: 'journal', shown: false },
      { id: 'zzz', shown: true },
      { id: 'journal', shown: true },
    ],
    availableCards(false),
  );
  assert.deepEqual(merged[0], { id: 'journal', shown: false });
  assert.equal(merged.length, 7);
  assert.ok(!merged.some((c) => (c.id as string) === 'zzz'));
  assert.deepEqual(
    merged.map((c) => c.id),
    ['journal', 'water', 'food', 'quests', 'weight', 'boss', 'training'],
  );
  assert.equal(merged.find((c) => c.id === 'training')!.shown, false);
  // No saved layout is the default.
  assert.deepEqual(mergeLayout(null, availableCards(false)), DEFAULT_LAYOUT);
});

const base: UpNextInput = {
  dayOne: false,
  nutritionOnly: false,
  workout: null,
  questsDue: [],
  waterShown: true,
  waterMl: 0,
  waterGoalMl: 2000,
};

test('nutrition-only drops quests, boss and training', () => {
  assert.deepEqual(availableCards(true), ['water', 'food', 'weight', 'journal']);
  const merged = mergeLayout([{ id: 'quests', shown: true }, { id: 'food', shown: true }], availableCards(true));
  assert.deepEqual(merged.map((c) => c.id), ['food', 'water', 'weight', 'journal']);
  assert.equal(
    upNext({
      ...base,
      nutritionOnly: true,
      workout: { routineName: 'Push', exerciseCount: 5 },
      questsDue: [{ id: 'q1', title: 'Stretch' }],
    }).kind,
    'water',
  );
});

test('moveCard at the ends is a no-op', () => {
  assert.deepEqual(moveCard(DEFAULT_LAYOUT, 'water', -1), DEFAULT_LAYOUT);
  assert.deepEqual(moveCard(DEFAULT_LAYOUT, 'training', 1), DEFAULT_LAYOUT);
  assert.deepEqual(
    moveCard(DEFAULT_LAYOUT, 'food', -1).map((c) => c.id).slice(0, 2),
    ['food', 'water'],
  );
  assert.deepEqual(DEFAULT_LAYOUT[0].id, 'water', 'the input is not changed');
});

test('greeting boundaries', () => {
  assert.equal(greeting(299), 'Good evening');
  assert.equal(greeting(300), 'Good morning');
  assert.equal(greeting(719), 'Good morning');
  assert.equal(greeting(720), 'Good afternoon');
  assert.equal(greeting(1079), 'Good afternoon');
  assert.equal(greeting(1080), 'Good evening');
});

test('up next order', () => {
  const all: UpNextInput = {
    ...base,
    dayOne: true,
    workout: { routineName: 'Push', exerciseCount: 5 },
    questsDue: [{ id: 'q1', title: 'Stretch' }, { id: 'q2', title: 'Read' }],
  };
  assert.deepEqual(upNext(all), { kind: 'start' });
  assert.deepEqual(upNext({ ...all, dayOne: false }), {
    kind: 'workout',
    routineName: 'Push',
    exerciseCount: 5,
  });
  assert.deepEqual(upNext({ ...all, dayOne: false, workout: null }), {
    kind: 'quest',
    id: 'q1',
    title: 'Stretch',
  });
  assert.deepEqual(upNext({ ...base, waterMl: 500 }), {
    kind: 'water',
    waterMl: 500,
    waterGoalMl: 2000,
  });
  assert.deepEqual(upNext({ ...base, waterShown: false }), { kind: 'done' });
  assert.deepEqual(upNext({ ...base, waterMl: 2000 }), { kind: 'done' });
});

test('week days run Monday to Sunday', () => {
  assert.deepEqual(weekDays('2026-12-18', 0), [
    '2026-12-14',
    '2026-12-15',
    '2026-12-16',
    '2026-12-17',
    '2026-12-18',
    '2026-12-19',
    '2026-12-20',
  ]);
  assert.equal(weekDays('2026-12-18', -1)[0], '2026-12-07');
  assert.equal(weekDays('2026-12-20', 0)[0], '2026-12-14', 'Sunday ends the week');
});

test('months for a week across two months', () => {
  assert.deepEqual(monthsFor(weekDays('2026-12-30', 0)), [
    { year: 2026, month: 12 },
    { year: 2027, month: 1 },
  ]);
  assert.equal(monthsFor(weekDays('2026-12-18', 0)).length, 1);
});

test('day dots', () => {
  const day = { food_entries: 0, water_ml: 1999, todo_completed_count: 0, daily_completed_count: 0 };
  assert.deepEqual(dayDots(day, 2000), { food: false, water: false, quest: false });
  assert.deepEqual(dayDots({ ...day, water_ml: 2000 }, 2000).water, true);
  assert.deepEqual(dayDots({ ...day, food_entries: 1 }, 2000).food, true);
  assert.equal(dayDots({ ...day, todo_completed_count: 1 }, 2000).quest, true);
  assert.equal(dayDots({ ...day, daily_completed_count: 2 }, 2000).quest, true);
  assert.deepEqual(dayDots(undefined, 2000), { food: false, water: false, quest: false });
});

test('recap state', () => {
  assert.equal(recapState(1079, false), 'hidden');
  assert.equal(recapState(1080, false), 'open');
  assert.equal(recapState(1200, true), 'done');
  assert.equal(recapState(600, true), 'hidden');
});

test('newly seen', () => {
  assert.deepEqual(newlySeen(['food'], { food: true, water: true, quests: false }), ['water']);
  assert.deepEqual(newlySeen(['food'], {}), []);
  assert.equal(isDayOne([]), true);
  assert.equal(isDayOne(['food']), false);
  assert.equal(cardTeaches('water', ['food']), true);
  assert.equal(cardTeaches('food', ['food']), false);
});

test('strip day label names the day and its dots', () => {
  assert.equal(
    stripDayLabel('2026-12-18', { food: true, water: true, quest: false }, false),
    'Friday 18, food logged, water goal met',
  );
  assert.equal(
    stripDayLabel('2026-12-14', { food: false, water: false, quest: true }, true),
    'Monday 14, today, quest done',
  );
  assert.equal(stripDayLabel('2026-12-20', { food: false, water: false, quest: false }, false), 'Sunday 20');
});

test('quests today counts dailies and to-dos and lists the open ones in order', () => {
  const q = (id: string, title: string, done: boolean) => ({ id, title, completed_on_date: done });
  const r = questsToday({
    dailies: [q('d1', 'Stretch', true), q('d2', 'Walk', false)],
    todos: [q('t1', 'Call mum', false)],
  });
  assert.equal(r.done, 1);
  assert.equal(r.due, 3);
  assert.deepEqual(r.open, [
    { id: 'd2', title: 'Walk' },
    { id: 't1', title: 'Call mum' },
  ]);
});

test('with visible order keeps the cards this mode does not offer in their places', () => {
  const full = [
    { id: 'water', shown: true },
    { id: 'quests', shown: true },
    { id: 'food', shown: true },
    { id: 'boss', shown: false },
    { id: 'weight', shown: true },
  ] as const;
  const visible = [
    { id: 'food', shown: false },
    { id: 'water', shown: true },
    { id: 'weight', shown: true },
  ] as const;
  assert.deepEqual(withVisibleOrder(full, visible), [
    { id: 'food', shown: false },
    { id: 'quests', shown: true },
    { id: 'water', shown: true },
    { id: 'boss', shown: false },
    { id: 'weight', shown: true },
  ]);
});

test('every home card has a name and an icon', () => {
  assert.equal(HOME_CARD_META.boss.label, 'Weekly boss');
  assert.equal(HOME_CARD_META.water.icon, 'water');
  assert.equal(Object.keys(HOME_CARD_META).length, 7);
});

test('card label calls the boss card "Your hero" while it teaches', () => {
  assert.equal(cardLabel('boss', []), 'Your hero');
  assert.equal(cardLabel('boss', ['boss']), 'Weekly boss');
  assert.equal(cardLabel('water', []), 'Water');
});
