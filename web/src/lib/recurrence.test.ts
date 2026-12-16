import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  addDays,
  daysBetween,
  editorFromRule,
  isDueOnDate,
  isDueWithHistory,
  NEVER_DUE,
  recordRule,
  ruleFromEditor,
  sameSchedule,
  scheduleSummary,
  weekdayOf,
  withEveryN,
  type RepeatEditor,
} from './recurrence.ts';
import type { RecurrenceRule } from './types.ts';
import type { Dated } from './types/quests.ts';

const daily: RecurrenceRule = { type: 'daily' };
const weekdays = (days: number[]): RecurrenceRule => ({ type: 'weekdays', days });
const interval = (every_n: number, anchor_date: string): RecurrenceRule => ({
  type: 'interval_days',
  every_n,
  anchor_date,
});

test('monthly_clamps_to_month_end', () => {
  const m31: RecurrenceRule = { type: 'monthly', day_of_month: 31 };
  assert.equal(isDueOnDate(m31, '2027-02-28'), true);
  assert.equal(isDueOnDate(m31, '2027-02-27'), false);
  assert.equal(isDueOnDate(m31, '2026-12-31'), true);
  assert.equal(isDueOnDate(m31, '2026-12-30'), false);
  assert.equal(isDueOnDate({ type: 'monthly', day_of_month: 29 }, '2028-02-29'), true);
});

test('interval_days_across_month_boundary', () => {
  const r = interval(2, '2026-12-30');
  assert.equal(isDueOnDate(r, '2026-12-30'), true);
  assert.equal(isDueOnDate(r, '2026-12-31'), false);
  assert.equal(isDueOnDate(r, '2027-01-01'), true);
  assert.equal(isDueOnDate(r, '2026-12-28'), false);
});

test('weekdays_and_weekly', () => {
  assert.equal(isDueOnDate(weekdays([1, 3, 5]), '2026-12-14'), true);
  assert.equal(isDueOnDate(weekdays([1, 3, 5]), '2026-12-15'), false);
  assert.equal(isDueOnDate({ type: 'weekly', weekday: 2 }, '2026-12-15'), true);
});

test('never_due', () => {
  for (let d = 14; d <= 20; d++) {
    assert.equal(isDueOnDate(NEVER_DUE, `2026-12-${d}`), false);
  }
});

test('history_keeps_past', () => {
  const h: Dated<RecurrenceRule>[] = [{ effective_from: '2026-12-01', value: daily }];
  const next = recordRule(h, '2026-12-10', weekdays([1]));
  assert.equal(isDueWithHistory(next, '2026-12-09'), true);
  assert.equal(isDueWithHistory(next, '2026-12-16'), false);
  assert.equal(isDueWithHistory(next, '2026-12-14'), true);
  assert.equal(isDueWithHistory(next, '2026-11-30'), false);
});

test('record_rule_drops_later_rows', () => {
  const h: Dated<RecurrenceRule>[] = [
    { effective_from: '2026-12-01', value: daily },
    { effective_from: '2026-12-20', value: weekdays([2]) },
  ];
  const next = recordRule(h, '2026-12-10', weekdays([4]));
  assert.deepEqual(
    next.map((r) => r.effective_from),
    ['2026-12-01', '2026-12-10'],
  );
});

test('same_schedule', () => {
  assert.equal(sameSchedule(daily, interval(1, '2026-01-01')), true);
  assert.equal(sameSchedule(daily, weekdays([0, 1, 2, 3, 4, 5, 6])), true);
  assert.equal(sameSchedule({ type: 'weekly', weekday: 2 }, weekdays([2])), true);
  assert.equal(sameSchedule(weekdays([1, 3]), weekdays([3, 1])), true);
  assert.equal(sameSchedule(null, null), true);

  assert.equal(
    sameSchedule({ type: 'monthly', day_of_month: 15 }, { type: 'monthly', day_of_month: 16 }),
    false,
  );
  assert.equal(sameSchedule(interval(2, '2026-12-01'), interval(2, '2026-12-02')), false);
  assert.equal(sameSchedule(null, daily), false);
});

test('schedule_summary', () => {
  assert.equal(scheduleSummary(weekdays([1, 2, 4, 5])), 'Mon · Tue · Thu · Fri');
  assert.equal(scheduleSummary(interval(2, '2026-12-01')), 'Every 2 days');
  assert.equal(scheduleSummary({ type: 'monthly', day_of_month: 15 }), 'Monthly · day 15');
  assert.equal(scheduleSummary(daily), 'Every day');
  assert.equal(scheduleSummary(weekdays([1, 2, 3, 4, 5])), 'Weekdays');
  assert.equal(scheduleSummary(weekdays([0, 6])), 'Weekends');
  assert.equal(scheduleSummary({ type: 'weekly', weekday: 0 }), 'Sun');
  assert.equal(scheduleSummary(NEVER_DUE), 'Archived');
  assert.equal(scheduleSummary(null), 'No repeat');
});

test('editor_round_trip', () => {
  assert.deepEqual(ruleFromEditor(editorFromRule(daily, '2026-12-16')), { type: 'daily' });
  assert.deepEqual(editorFromRule({ type: 'weekly', weekday: 3 }, '2026-12-16').days, [3]);
  const r3 = interval(3, '2026-12-01');
  assert.deepEqual(ruleFromEditor(editorFromRule(r3, '2026-12-16')), r3);
});

test('editor_rejects_bad_input', () => {
  const base = editorFromRule(null, '2026-12-16');
  assert.equal(ruleFromEditor({ ...base, mode: 'weekly', days: [] }), null);
  assert.equal(ruleFromEditor({ ...base, mode: 'every_n', everyN: 0 }), null);
  assert.equal(ruleFromEditor({ ...base, mode: 'every_n', everyN: 366 }), null);
  assert.equal(ruleFromEditor({ ...base, mode: 'every_n', everyN: 2.5 }), null);
  assert.equal(ruleFromEditor({ ...base, mode: 'monthly', dayOfMonth: 0 }), null);
  assert.equal(ruleFromEditor({ ...base, mode: 'monthly', dayOfMonth: 32 }), null);
});

test('with_every_n_resets_anchor', () => {
  const ed: RepeatEditor = {
    mode: 'every_n',
    everyN: 2,
    anchor: '2026-12-01',
    days: [1, 2, 3, 4, 5],
    dayOfMonth: 1,
  };
  const next = withEveryN(ed, 3, '2026-12-16');
  assert.equal(next.anchor, '2026-12-16');
  assert.equal(next.everyN, 3);
});

test('date_math', () => {
  assert.equal(addDays('2026-12-31', 1), '2027-01-01');
  assert.equal(addDays('2028-02-28', 1), '2028-02-29');
  assert.equal(weekdayOf('2026-12-14'), 1);
});

// Cases copied from salo-core's own tests (rpg.rs, schedule.rs), so both copies agree.
test('mirrors_salo_core_cases', () => {
  assert.equal(addDays('2026-02-28', 1), '2026-03-01');
  assert.equal(daysBetween('2026-12-30', '2027-01-01'), 2);
  assert.equal(daysBetween('nope', '2027-01-01'), null);

  const h: Dated<RecurrenceRule>[] = [
    { effective_from: '2026-12-01', value: daily },
    { effective_from: '2026-12-16', value: { type: 'weekly', weekday: 1 } },
  ];
  assert.equal(isDueWithHistory(h, '2026-11-30'), false);
  assert.equal(isDueWithHistory(h, '2026-12-15'), true);
  assert.equal(isDueWithHistory(h, '2026-12-17'), false);
  assert.equal(isDueWithHistory(h, '2026-12-21'), true);
  assert.equal(isDueWithHistory([], '2026-12-21'), false);

  // parse_ymd: only exact, real dates in 1900..=2200 are ever due.
  for (const bad of ['2026-1-5', ' 2026-12-16', '2026-02-30', '2027-02-29', '1899-12-31', '2201-01-01']) {
    assert.equal(isDueOnDate(daily, bad), false, bad);
  }
  assert.equal(isDueOnDate(daily, '2028-02-29'), true);
});

// Task 1: archiving a daily ticked on D writes the never-due row at D+1, otherwise at D.
// Restoring on D records the rule at D and drops any later row, as the server does.
test('restore_on_archive_day_matches_server', () => {
  const base: Dated<RecurrenceRule>[] = [{ effective_from: '2026-12-01', value: daily }];
  const tickedToday = recordRule(base, '2026-12-17', NEVER_DUE);
  assert.equal(isDueWithHistory(tickedToday, '2026-12-16'), true);
  assert.equal(isDueWithHistory(tickedToday, '2026-12-17'), false);
  const restored = recordRule(tickedToday, '2026-12-16', daily);
  assert.deepEqual(restored, [
    { effective_from: '2026-12-01', value: daily },
    { effective_from: '2026-12-16', value: daily },
  ]);
  assert.equal(isDueWithHistory(restored, '2026-12-17'), true);
});
