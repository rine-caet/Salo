import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  changeOverDays,
  applyNudge,
  chartModel,
  dayLabel,
  displayToKg,
  inRange,
  kgToDisplay,
  latestPerDate,
  logDateFor,
  milestoneReached,
  movingAverage7,
  normalizeMilestones,
  normalizeWeightLogs,
  noteOnDate,
  nudgesFor,
  toGoal,
  upsertLocalWeigh,
  weightBounds,
  weightInBounds,
  weightStats,
} from './weight.ts';
import type { WeightLogDto } from './types.ts';
import type { MilestoneDto, WeightPoint } from './types/weight.ts';

function log(id: string, date: string, kg: number): WeightLogDto {
  return { id, client_uuid: null, logged_date: date, weight_kg: kg, moving_avg_7d: kg, note: null };
}

function pts(...pairs: [string, number][]): WeightPoint[] {
  return latestPerDate(pairs.map(([d, kg], i) => log(`p${i}`, d, kg)));
}

function milestone(start_kg: number, target_kg: number, reached_on: string | null = null): MilestoneDto {
  return {
    id: 'm1',
    label: 'First flag',
    target_kg,
    start_kg,
    target_date: null,
    reached_on,
    created_at: '2026-12-01T00:00:00Z',
    updated_at: '2026-12-01T00:00:00Z',
  };
}

test('latest_per_date_keeps_last_and_lists_older', () => {
  const points = latestPerDate([
    log('a', '2026-12-11', 75.0),
    log('b', '2026-12-11', 78.0),
    log('c', '2026-12-11', 75.0),
    log('d', '2026-12-12', 74.6),
  ]);
  assert.equal(points.length, 2);
  assert.equal(points[0].date, '2026-12-11');
  assert.equal(points[0].kg, 75.0);
  assert.equal(points[0].entry.id, 'c');
  assert.deepEqual(
    points[0].older.map((e) => e.id),
    ['a', 'b'],
  );
  assert.equal(points[1].kg, 74.6);
  assert.deepEqual(points[1].older, []);
});

test('latest_per_date_sorts_by_date', () => {
  const points = latestPerDate([log('x', '2026-12-12', 74), log('y', '2026-12-01', 80)]);
  assert.deepEqual(
    points.map((p) => p.date),
    ['2026-12-01', '2026-12-12'],
  );
  assert.deepEqual(latestPerDate([]), []);
});

test('moving_average_calendar_window', () => {
  assert.deepEqual(movingAverage7(pts(['2026-12-01', 80], ['2026-12-05', 78], ['2026-12-09', 76])), [80, 79, 77]);
  assert.deepEqual(movingAverage7([]), []);
  // The window spans a month end: 11-28..12-04 holds both points.
  assert.deepEqual(movingAverage7(pts(['2026-11-28', 80], ['2026-12-04', 78])), [80, 79]);
});

test('range_filter', () => {
  const all = pts(['2026-11-01', 82], ['2026-12-09', 79], ['2026-12-10', 78.5], ['2026-12-16', 78]);
  assert.deepEqual(
    inRange(all, '7D', '2026-12-16').map((p) => p.date),
    ['2026-12-10', '2026-12-16'],
  );
  assert.equal(inRange(all, '30D', '2026-12-16').length, 3);
  assert.equal(inRange(all, 'All', '2026-12-16').length, 4);
});

test('weight_stats_with_few_points', () => {
  assert.deepEqual(weightStats([], '2026-12-17'), { currentKg: null, avg7Kg: null });
  assert.deepEqual(weightStats(pts(['2026-12-11', 75]), '2026-12-17'), { currentKg: 75, avg7Kg: 75 });
  // The latest weigh-in is older than the 7-day window: no average.
  assert.deepEqual(weightStats(pts(['2026-12-01', 80]), '2026-12-17'), { currentKg: 80, avg7Kg: null });
  assert.deepEqual(weightStats(pts(['2026-12-10', 80], ['2026-12-11', 78], ['2026-12-17', 76]), '2026-12-17'), {
    currentKg: 76,
    avg7Kg: 77,
  });
});

test('to_goal_by_goal_type', () => {
  assert.deepEqual(toGoal(76.2, 75, 'lose'), { kg: 1.2, reached: false });
  assert.deepEqual(toGoal(74.8, 75, 'lose'), { kg: 0.2, reached: true });
  assert.deepEqual(toGoal(75.3, 75, 'maintain'), { kg: 0.3, reached: true });
  assert.deepEqual(toGoal(75.6, 75, 'maintain'), { kg: 0.6, reached: false });
  assert.deepEqual(toGoal(70, 72, 'gain'), { kg: 2, reached: false });
  assert.deepEqual(toGoal(72, 72, 'gain'), { kg: 0, reached: true });
});

test('imperial_round_trip', () => {
  assert.equal(kgToDisplay(displayToKg(165.3, true), true), 165.3);
  assert.equal(kgToDisplay(76.6, false), 76.6);
  assert.equal(displayToKg(76.6, false), 76.6);
  for (let lb = 120; lb <= 260; lb += 0.1) {
    const shown = Math.round(lb * 10) / 10;
    assert.equal(kgToDisplay(displayToKg(shown, true), true), shown);
  }
});

test('weight_bounds_stay_inside_25_350_kg', () => {
  assert.deepEqual(weightBounds(false), { min: 25, max: 350 });
  const lb = weightBounds(true);
  assert.deepEqual(lb, { min: 55.2, max: 771.6 });
  assert.ok(weightInBounds(displayToKg(lb.min, true)));
  assert.ok(weightInBounds(displayToKg(lb.max, true)));
  assert.equal(weightInBounds(24.99), false);
  assert.equal(weightInBounds(350.01), false);
  assert.equal(weightInBounds(Number.NaN), false);
});

test('nudge_adds_exactly', () => {
  assert.equal(applyNudge(76.6, 0.1), 76.7);
  assert.equal(applyNudge(165.3, -0.2), 165.1);
  assert.deepEqual(nudgesFor(false), [-0.5, -0.1, 0.1, 0.5]);
  assert.deepEqual(nudgesFor(true), [-1, -0.2, 0.2, 1]);
});

test('upsert_same_date_updates_latest', () => {
  const logs = [log('a', '2026-12-11', 75), log('b', '2026-12-11', 78)];
  const same = upsertLocalWeigh(logs, '2026-12-11', 74, 'u');
  assert.equal(same.length, 2);
  assert.equal(same[1].id, 'b');
  assert.equal(same[1].weight_kg, 74);
  assert.equal(same[0].weight_kg, 75);
  assert.equal(logs[1].weight_kg, 78, 'the input is not mutated');

  const added = upsertLocalWeigh(logs, '2026-12-12', 73.5, 'u');
  assert.equal(added.length, 3);
  const last = added[2];
  assert.equal(last.id, 'u');
  assert.equal(last.client_uuid, 'u');
  assert.equal(last.logged_date, '2026-12-12');
  assert.equal(last.weight_kg, 73.5);
});

test('log_date_is_read_at_submit', () => {
  // Mounted on the 16th, submitted after midnight: the weigh-in goes on the submit day.
  const mountedOn = '2026-12-16';
  const submittedOn = '2026-12-17';
  assert.notEqual(logDateFor(undefined, submittedOn), mountedOn);
  assert.equal(logDateFor(undefined, submittedOn), submittedOn);
  // A caller's fixed date (the (+) sheet's) always wins.
  assert.equal(logDateFor('2026-12-10', submittedOn), '2026-12-10');
});

test('relog_keeps_the_note', () => {
  const noted = { ...log('b', '2026-12-11', 78), note: 'After coffee' };
  const logs = [log('a', '2026-12-11', 75), noted];
  assert.equal(noteOnDate(logs, '2026-12-11'), 'After coffee');
  assert.equal(noteOnDate(logs, '2026-12-12'), null);
  const same = upsertLocalWeigh(logs, '2026-12-11', 74, 'u');
  assert.equal(same[1].weight_kg, 74);
  assert.equal(same[1].note, 'After coffee');
  assert.equal(upsertLocalWeigh(logs, '2026-12-12', 74, 'u')[2].note, null);
});

test('milestone_direction', () => {
  assert.equal(milestoneReached(milestone(80, 75), 74.9), true);
  assert.equal(milestoneReached(milestone(80, 75), 75.1), false);
  assert.equal(milestoneReached(milestone(70, 72), 72.0), true);
  assert.equal(milestoneReached(milestone(70, 72), 71.9), false);
  assert.equal(milestoneReached(milestone(80, 75), null), false);
  assert.equal(milestoneReached(milestone(80, 75, '2026-12-10'), 79), true, 'reached_on stays reached');
});

test('chart_model_geometry', () => {
  const w = 320;
  const h = 150;
  const pad = 16;

  const one = pts(['2026-12-11', 75]);
  const single = chartModel(one, movingAverage7(one), null, [], w, h, pad);
  assert.equal(single.dots.length, 1);
  assert.equal(single.dots[0].x, w / 2);
  assert.ok(single.dots[0].y > 0 && single.dots[0].y < h);
  assert.equal(single.goalY, null);

  const two = pts(['2026-12-01', 80], ['2026-12-11', 78]);
  const model = chartModel(two, movingAverage7(two), 70, [{ kg: 76, reached: false, label: 'Halfway' }], w, h, pad);
  assert.equal(model.dots[0].x, pad);
  assert.equal(model.dots[1].x, w - pad);
  assert.ok(model.dots[0].y < model.dots[1].y, 'heavier sits higher');
  assert.ok(model.goalY !== null);
  for (const d of model.dots) assert.ok(model.goalY! > d.y);
  assert.ok(model.goalY! <= h - pad && model.goalY! > 0);
  assert.equal(model.flags.length, 1);
  assert.ok(model.flags[0].y > model.dots[0].y && model.flags[0].y < model.goalY!);
  assert.match(model.path, /^M[\d.]+ [\d.]+ L[\d.]+ [\d.]+$/);
  assert.match(model.avgPath, /^M/);

  // x follows the calendar, not the index.
  const three = pts(['2026-12-01', 80], ['2026-12-02', 79], ['2026-12-11', 78]);
  const spaced = chartModel(three, movingAverage7(three), null, [], w, h, pad);
  assert.ok(spaced.dots[1].x - spaced.dots[0].x < spaced.dots[2].x - spaced.dots[1].x);

  const empty = chartModel([], [], null, [], w, h, pad);
  assert.deepEqual(empty.dots, []);
  assert.equal(empty.path, '');
  assert.equal(empty.avgPath, '');
});

test('day_label', () => {
  assert.equal(dayLabel('2026-12-15', '2026-12-17'), 'Tue 15 Dec');
  assert.equal(dayLabel('2025-12-15', '2026-12-17'), 'Mon 15 Dec 2025');
  assert.equal(dayLabel('2026-12-17', '2026-12-17', true), 'Today');
  assert.equal(dayLabel('2026-12-16', '2026-12-17', true), 'Yesterday');
  assert.equal(dayLabel('2026-12-16', '2026-12-17'), 'Wed 16 Dec');
});

test('normalize_old_caches', () => {
  const logs = normalizeWeightLogs([
    { id: 'a', logged_date: '2026-12-11', weight_kg: 75 },
    { id: 'b', client_uuid: 'cb', logged_date: '2026-12-12', weight_kg: '74.6', moving_avg_7d: 74.8, note: 'after run' },
    { client_uuid: 'only-cuid', logged_date: '2026-12-13', weight_kg: 74 },
    { id: 'bad-date', logged_date: '12/11/2026', weight_kg: 75 },
    { id: 'bad-kg', logged_date: '2026-12-11', weight_kg: 'heavy' },
    { logged_date: '2026-12-11', weight_kg: 75 },
    null,
    'junk',
    42,
  ]);
  assert.deepEqual(logs, [
    { id: 'a', client_uuid: null, logged_date: '2026-12-11', weight_kg: 75, moving_avg_7d: 75, note: null },
    { id: 'b', client_uuid: 'cb', logged_date: '2026-12-12', weight_kg: 74.6, moving_avg_7d: 74.8, note: 'after run' },
    { id: 'only-cuid', client_uuid: 'only-cuid', logged_date: '2026-12-13', weight_kg: 74, moving_avg_7d: 74, note: null },
  ]);
  assert.deepEqual(normalizeWeightLogs(undefined), []);
  assert.deepEqual(normalizeWeightLogs({ logs: [] }), []);

  const ms = normalizeMilestones([
    { id: 'm1', label: 'Under 80', target_kg: 80, start_kg: 82 },
    { id: 'm2', target_kg: 'x', start_kg: 82 },
    null,
  ]);
  assert.equal(ms.length, 1);
  assert.equal(ms[0].label, 'Under 80');
  assert.equal(ms[0].target_date, null);
  assert.equal(ms[0].reached_on, null);
  assert.equal(typeof ms[0].created_at, 'string');
});

import { stepWeight } from './weight.ts';
test('stepWeight steps 0.1, or 0.5 when held, floored at 0', () => {
  assert.equal(stepWeight(76.0, false, 1), 76.1);
  assert.equal(stepWeight(76.0, true, -1), 75.5);
  assert.equal(stepWeight(0.05, false, -1), 0);
});

test('change over days compares with the last weigh-in a week back', () => {
  const pts = [
    { date: '2026-12-01', kg: 80 },
    { date: '2026-12-10', kg: 79.4 },
    { date: '2026-12-15', kg: 79 },
    { date: '2026-12-18', kg: 78.6 },
  ];
  // 7 days before the 18th is the 11th: the last weigh-in on or before it is the 10th.
  assert.equal(changeOverDays(pts, '2026-12-18', 7), -0.8);
  assert.equal(changeOverDays(pts.slice(2), '2026-12-18', 7), null, 'nothing a week back');
  assert.equal(changeOverDays([], '2026-12-18', 7), null);
});
