// Pure recurrence rules, schedule history, schedule text and the repeat editor. No DOM.
// Mirrors salo-core (`rpg.rs` is_due_on_date, `schedule.rs` history and date math) so the app's
// offline views agree with the server. Weekdays are 0 = Sunday .. 6 = Saturday, as on the server.

import type { RecurrenceRule } from './types.ts';
import type { Dated } from './types/quests.ts';

/** The server's archive rule: weekdays with no days is never due. Clients never send it. */
export const NEVER_DUE: RecurrenceRule = { type: 'weekdays', days: [] };

/** Weekday order for display and the weekly picker: Monday first. */
export const MON_FIRST: readonly number[] = [1, 2, 3, 4, 5, 6, 0];

const SHORT_DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const DAY_MS = 86_400_000;
const EVERY_N_MAX = 365;

/** Days in month `m` (1..=12) of year `y`. */
export function lastDayOfMonth(y: number, m: number): number {
  if (m === 2) return (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0 ? 29 : 28;
  return [4, 6, 9, 11].includes(m) ? 30 : 31;
}

/** `[y, m, d]` for an exact `YYYY-MM-DD` that is a real day in 1900..=2200 (salo-core `parse_ymd`). */
function parseYmd(iso: string): [number, number, number] | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(iso)) return null;
  const y = Number(iso.slice(0, 4));
  const m = Number(iso.slice(5, 7));
  const d = Number(iso.slice(8, 10));
  if (y < 1900 || y > 2200 || m < 1 || m > 12 || d < 1 || d > lastDayOfMonth(y, m)) return null;
  return [y, m, d];
}

/** Code-unit order, as SQLite's default collation sorts text (ISO dates sort by date). */
export function compareText(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

function utcDay(iso: string): number {
  const [y, m, d] = iso.split('-').map(Number);
  return Date.UTC(y, m - 1, d) / DAY_MS;
}

/** Adds `n` (possibly negative) days. UTC arithmetic, so no DST effects. */
export function addDays(iso: string, n: number): string {
  return new Date((utcDay(iso) + n) * DAY_MS).toISOString().slice(0, 10);
}

/** `b - a` in days, or `null` when either is not a valid date (salo-core `days_between`). */
export function daysBetween(a: string, b: string): number | null {
  if (!parseYmd(a) || !parseYmd(b)) return null;
  return utcDay(b) - utcDay(a);
}

/** 0 = Sunday .. 6 = Saturday. */
export function weekdayOf(iso: string): number {
  return new Date(utcDay(iso) * DAY_MS).getUTCDay();
}

/** Whether `rule` falls on `date`. Mirrors salo-core `is_due_on_date`. */
export function isDueOnDate(rule: RecurrenceRule, date: string): boolean {
  const ymd = parseYmd(date);
  if (!ymd) return false;
  const [y, m, d] = ymd;
  switch (rule.type) {
    case 'daily':
      return true;
    case 'weekdays':
      return rule.days.includes(weekdayOf(date));
    case 'weekly':
      return rule.weekday === weekdayOf(date);
    case 'monthly':
      return d === Math.min(rule.day_of_month, lastDayOfMonth(y, m));
    case 'interval_days': {
      const n = rule.every_n;
      const since = daysBetween(rule.anchor_date, date);
      return n > 0 && since !== null && since >= 0 && since % n === 0;
    }
    default:
      return false;
  }
}

/**
 * The rule with the latest `effective_from <= date`; none before the first row. A missing history
 * (a cached 0.1.x task that skipped normalisation) counts as no rule, never as an error.
 */
function inEffect(history: Dated<RecurrenceRule>[], date: string): RecurrenceRule | null {
  let found: Dated<RecurrenceRule> | null = null;
  for (const row of history ?? []) {
    if (row.effective_from <= date && (!found || row.effective_from >= found.effective_from)) {
      found = row;
    }
  }
  return found ? found.value : null;
}

/** Whether a daily is due on `date` under the rule in effect that day. No rule means not due. */
export function isDueWithHistory(history: Dated<RecurrenceRule>[], date: string): boolean {
  const rule = inEffect(history, date);
  return rule !== null && isDueOnDate(rule, date);
}

/**
 * Makes `rule` the schedule from `effectiveFrom` on, as the server's `record_recurrence` does:
 * rows dated later are dropped, then the row for that date is replaced or added. Oldest first.
 */
export function recordRule(
  history: Dated<RecurrenceRule>[],
  effectiveFrom: string,
  rule: RecurrenceRule,
): Dated<RecurrenceRule>[] {
  return [
    ...(history ?? []).filter((row) => row.effective_from < effectiveFrom),
    { effective_from: effectiveFrom, value: rule },
  ].sort((a, b) => compareText(a.effective_from, b.effective_from));
}

type Canonical =
  | { kind: 'none' }
  | { kind: 'every_day' }
  | { kind: 'every_n'; n: number; anchor: string }
  | { kind: 'days'; days: number[] }
  | { kind: 'monthly'; day: number };

/** One shape per schedule: every day, every N days from an anchor, a weekday set, or monthly. */
function canonical(rule: RecurrenceRule | null): Canonical {
  if (!rule) return { kind: 'none' };
  switch (rule.type) {
    case 'daily':
      return { kind: 'every_day' };
    case 'interval_days':
      return rule.every_n === 1
        ? { kind: 'every_day' }
        : { kind: 'every_n', n: rule.every_n, anchor: rule.anchor_date };
    case 'weekly':
    case 'weekdays': {
      const raw = rule.type === 'weekly' ? [rule.weekday] : rule.days;
      const days = [...new Set(raw)].filter((d) => d >= 0 && d <= 6).sort((a, b) => a - b);
      return days.length === 7 ? { kind: 'every_day' } : { kind: 'days', days };
    }
    case 'monthly':
      return { kind: 'monthly', day: rule.day_of_month };
    default:
      return { kind: 'none' };
  }
}

/** Whether two rules schedule the same days (`weekly{w}` = `weekdays[w]`, `daily` = every 1 day). */
export function sameSchedule(a: RecurrenceRule | null, b: RecurrenceRule | null): boolean {
  return JSON.stringify(canonical(a)) === JSON.stringify(canonical(b));
}

/** Short schedule text: `Every day`, `Every 2 days`, `Mon · Thu`, `Weekdays`, `Monthly · day 15`. */
export function scheduleSummary(rule: RecurrenceRule | null): string {
  if (!rule) return 'No repeat';
  const c = canonical(rule);
  switch (c.kind) {
    case 'every_day':
      return 'Every day';
    case 'every_n':
      return `Every ${c.n} days`;
    case 'monthly':
      return `Monthly · day ${c.day}`;
    case 'days': {
      const key = c.days.join(',');
      if (key === '') return 'Archived';
      if (key === '1,2,3,4,5') return 'Weekdays';
      if (key === '0,6') return 'Weekends';
      return MON_FIRST.filter((d) => c.days.includes(d))
        .map((d) => SHORT_DAYS[d])
        .join(' · ');
    }
    default:
      return 'No repeat';
  }
}

export type RepeatMode = 'every_n' | 'weekly' | 'monthly';

export interface RepeatEditor {
  mode: RepeatMode;
  everyN: number;
  anchor: string;
  days: number[];
  dayOfMonth: number;
}

/** The repeat editor's state for a rule (`null` for a new daily). Unused fields get defaults. */
export function editorFromRule(rule: RecurrenceRule | null, today: string): RepeatEditor {
  const ed: RepeatEditor = {
    mode: 'every_n',
    everyN: 1,
    anchor: today,
    days: [1, 2, 3, 4, 5],
    dayOfMonth: Number(today.slice(8, 10)),
  };
  if (!rule) return ed;
  switch (rule.type) {
    case 'daily':
      return ed;
    case 'interval_days':
      return { ...ed, everyN: rule.every_n, anchor: rule.anchor_date };
    case 'weekdays':
      return { ...ed, mode: 'weekly', days: [...rule.days] };
    case 'weekly':
      return { ...ed, mode: 'weekly', days: [rule.weekday] };
    case 'monthly':
      return { ...ed, mode: 'monthly', dayOfMonth: rule.day_of_month };
    default:
      return ed;
  }
}

/** A new interval restarts its count today. */
export function withEveryN(ed: RepeatEditor, n: number, today: string): RepeatEditor {
  return { ...ed, everyN: n, anchor: today };
}

/** The rule the editor describes, or `null` when the server would reject it (Save stays disabled). */
export function ruleFromEditor(ed: RepeatEditor): RecurrenceRule | null {
  switch (ed.mode) {
    case 'every_n': {
      const n = ed.everyN;
      if (!Number.isInteger(n) || n < 1 || n > EVERY_N_MAX) return null;
      // Every 1 day is written as `daily`, which 0.1.x apps can read.
      if (n === 1) return { type: 'daily' };
      if (!parseYmd(ed.anchor)) return null;
      return { type: 'interval_days', every_n: n, anchor_date: ed.anchor };
    }
    case 'weekly': {
      const days = [...new Set(ed.days)]
        .filter((d) => Number.isInteger(d) && d >= 0 && d <= 6)
        .sort((a, b) => a - b);
      return days.length > 0 ? { type: 'weekdays', days } : null;
    }
    case 'monthly': {
      const d = ed.dayOfMonth;
      return Number.isInteger(d) && d >= 1 && d <= 31 ? { type: 'monthly', day_of_month: d } : null;
    }
    default:
      return null;
  }
}
