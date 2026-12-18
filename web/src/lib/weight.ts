// Pure Weight tab logic: one point per date, the 7-day average, ranges, stats, units and
// nudges, local logging, milestones and the chart's geometry. No DOM.

import type { GoalType, WeightLogDto } from './types';
import type { MilestoneDto, WeightPoint, WeightRange } from './types/weight';
import { kgToLb, lbToKg } from './units.ts';

export const WEIGHT_MIN_KG = 25;
export const WEIGHT_MAX_KG = 350;
export const MILESTONE_LABEL_MAX = 40;

export const WEIGHT_RANGES: readonly WeightRange[] = ['7D', '30D', '90D', 'All'];
const RANGE_DAYS: Record<Exclude<WeightRange, 'All'>, number> = { '7D': 7, '30D': 30, '90D': 90 };

const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/;
const DAY_MS = 86_400_000;
const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

function round1(v: number): number {
  return Math.round(v * 10) / 10;
}

function round2(v: number): number {
  return Math.round(v * 100) / 100;
}

/** Whole days since the epoch for an ISO date, in UTC so no time zone shifts it. */
function dayNumber(iso: string): number {
  const [y, m, d] = iso.split('-').map(Number);
  return Math.round(Date.UTC(y, m - 1, d) / DAY_MS);
}

function isoFromDayNumber(n: number): string {
  return new Date(n * DAY_MS).toISOString().slice(0, 10);
}

function mean(values: number[]): number {
  return values.reduce((s, v) => s + v, 0) / values.length;
}

/** One point per date, oldest first. The last log of a date wins; the others are `older`. */
export function latestPerDate(logs: WeightLogDto[]): WeightPoint[] {
  const byDate = new Map<string, WeightLogDto[]>();
  for (const l of logs) {
    const list = byDate.get(l.logged_date);
    if (list) list.push(l);
    else byDate.set(l.logged_date, [l]);
  }
  return [...byDate.entries()]
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
    .map(([date, list]) => {
      const entry = list[list.length - 1];
      return { date, kg: entry.weight_kg, entry, older: list.slice(0, -1) };
    });
}

/** For each point, the mean of the points dated d-6..d (a calendar window, not the last 7). */
export function movingAverage7(points: WeightPoint[]): number[] {
  const days = points.map((p) => dayNumber(p.date));
  return points.map((_, i) => {
    const inWindow: number[] = [];
    for (let j = i; j >= 0 && days[i] - days[j] <= 6; j -= 1) inWindow.push(points[j].kg);
    return round2(mean(inWindow));
  });
}

/** The points dated today-(N-1) or later; `All` keeps every point. */
export function inRange(points: WeightPoint[], range: WeightRange, today: string): WeightPoint[] {
  if (range === 'All') return points;
  const from = isoFromDayNumber(dayNumber(today) - (RANGE_DAYS[range] - 1));
  return points.filter((p) => p.date >= from);
}

/** The latest weight, and the mean of the points dated in the 7 days up to today. */
export function weightStats(
  points: WeightPoint[],
  today: string,
): { currentKg: number | null; avg7Kg: number | null } {
  if (points.length === 0) return { currentKg: null, avg7Kg: null };
  const week = inRange(points, '7D', today).filter((p) => p.date <= today);
  return {
    currentKg: points[points.length - 1].kg,
    avg7Kg: week.length > 0 ? round2(mean(week.map((p) => p.kg))) : null,
  };
}

/**
 * The latest weight on or before `today`, less the last one on or before `days` earlier
 * (0.1 kg); null without a weigh-in that far back.
 */
export function changeOverDays(
  points: readonly { date: string; kg: number }[],
  today: string,
  days: number,
): number | null {
  const upTo = points.filter((p) => p.date <= today);
  if (upTo.length === 0) return null;
  const cutoff = isoFromDayNumber(dayNumber(today) - days);
  const before = upTo.filter((p) => p.date <= cutoff);
  if (before.length === 0) return null;
  return round1(upTo[upTo.length - 1].kg - before[before.length - 1].kg);
}

/** How far the goal is (0.1 kg), and whether it counts as reached for the user's goal type. */
export function toGoal(currentKg: number, goalKg: number, goalType: GoalType): { kg: number; reached: boolean } {
  const kg = round1(Math.abs(currentKg - goalKg));
  const reached =
    goalType === 'lose' ? currentKg <= goalKg : goalType === 'gain' ? currentKg >= goalKg : kg <= 0.5;
  return { kg, reached };
}

/** A weight in the user's unit, to 0.1. */
export function kgToDisplay(kg: number, imperial: boolean): number {
  return round1(imperial ? kgToLb(kg) : kg);
}

/** A weight typed in the user's unit, in kg to 0.01 (enough for lb to come back unchanged). */
export function displayToKg(v: number, imperial: boolean): number {
  return round2(imperial ? lbToKg(v) : v);
}

/** A weight input's bounds in the user's unit, inside 25–350 kg after conversion. */
export function weightBounds(imperial: boolean): { min: number; max: number } {
  return imperial
    ? { min: Math.ceil(kgToLb(WEIGHT_MIN_KG) * 10) / 10, max: Math.floor(kgToLb(WEIGHT_MAX_KG) * 10) / 10 }
    : { min: WEIGHT_MIN_KG, max: WEIGHT_MAX_KG };
}

/** True for a weight in kg the server accepts. */
export function weightInBounds(kg: number): boolean {
  return Number.isFinite(kg) && kg >= WEIGHT_MIN_KG && kg <= WEIGHT_MAX_KG;
}

/** The quick log's nudge steps, in the user's unit. */
export function nudgesFor(imperial: boolean): number[] {
  return imperial ? [-1, -0.2, 0.2, 1] : [-0.5, -0.1, 0.1, 0.5];
}

export function applyNudge(value: number, step: number): number {
  return round1(value + step);
}

/** The date a weigh-in is logged on: the caller's fixed date, else today as read at submit
 *  (never a date captured when the screen opened, which goes stale past midnight). */
export function logDateFor(date: string | undefined, today: string): string {
  return date ?? today;
}

/** The note on a date's latest weigh-in, which a re-log on that date carries over. */
export function noteOnDate(logs: WeightLogDto[], date: string): string | null {
  let note: string | null = null;
  for (const l of logs) if (l.logged_date === date) note = l.note;
  return note;
}

/** The server's one-weigh-in-per-date rule, locally: the date's latest log takes the new weight
 *  and keeps its note (the queued op carries it too); a new date appends a log under the client id. */
export function upsertLocalWeigh(
  logs: WeightLogDto[],
  date: string,
  kg: number,
  clientUuid: string,
): WeightLogDto[] {
  let latest = -1;
  logs.forEach((l, i) => {
    if (l.logged_date === date) latest = i;
  });
  if (latest >= 0) {
    return logs.map((l, i) => (i === latest ? { ...l, weight_kg: kg, moving_avg_7d: kg } : l));
  }
  return [
    ...logs,
    { id: clientUuid, client_uuid: clientUuid, logged_date: date, weight_kg: kg, moving_avg_7d: kg, note: null },
  ];
}

/** Reached on the server, or the latest weight has crossed the target coming from `start_kg`. */
export function milestoneReached(m: MilestoneDto, latestKg: number | null): boolean {
  if (m.reached_on !== null) return true;
  if (latestKg === null) return false;
  if (m.target_kg < m.start_kg) return latestKg <= m.target_kg;
  if (m.target_kg > m.start_kg) return latestKg >= m.target_kg;
  return true;
}

/** "Tue 15 Dec" (with the year when it is not this year); `relative` says Today and Yesterday. */
export function dayLabel(iso: string, today: string, relative = false): string {
  if (relative) {
    if (iso === today) return 'Today';
    if (dayNumber(iso) === dayNumber(today) - 1) return 'Yesterday';
  }
  const dt = new Date(dayNumber(iso) * DAY_MS);
  const label = `${WEEKDAYS[dt.getUTCDay()]} ${dt.getUTCDate()} ${MONTHS[dt.getUTCMonth()]}`;
  return iso.slice(0, 4) === today.slice(0, 4) ? label : `${label} ${dt.getUTCFullYear()}`;
}

export interface ChartModel {
  dots: { x: number; y: number; point: WeightPoint }[];
  path: string;
  avgPath: string;
  goalY: number | null;
  flags: { y: number; reached: boolean; label: string }[];
  /** The weights at the plot's bottom and top edge (inside the padding). */
  loKg: number;
  hiKg: number;
  /** Where the latest 7-day average sits; null without one. */
  avgY: number | null;
}

/** SVG geometry in a w×h box: x by date between the side pads (one point sits in the middle),
 *  y over the points, the goal and the flags with 0.5 kg to spare. */
export function chartModel(
  points: WeightPoint[],
  avg: number[],
  goalKg: number | null,
  flags: { kg: number; reached: boolean; label: string }[],
  w: number,
  h: number,
  pad: number,
): ChartModel {
  const values = [...points.map((p) => p.kg), ...avg, ...flags.map((f) => f.kg)];
  if (goalKg !== null) values.push(goalKg);
  if (values.length === 0) return { dots: [], path: '', avgPath: '', goalY: null, flags: [], loKg: 0, hiKg: 0, avgY: null };

  const lo = Math.min(...values) - 0.5;
  const hi = Math.max(...values) + 0.5;
  const y = (kg: number) => pad + ((hi - kg) / (hi - lo)) * (h - pad * 2);

  const first = points.length > 0 ? dayNumber(points[0].date) : 0;
  const span = points.length > 1 ? dayNumber(points[points.length - 1].date) - first : 0;
  const x = (p: WeightPoint) => (span === 0 ? w / 2 : pad + ((dayNumber(p.date) - first) / span) * (w - pad * 2));

  const dots = points.map((point) => ({ x: x(point), y: y(point.kg), point }));
  const line = (ys: number[]) =>
    dots.map((d, i) => `${i === 0 ? 'M' : 'L'}${d.x.toFixed(1)} ${ys[i].toFixed(1)}`).join(' ');

  return {
    dots,
    path: line(dots.map((d) => d.y)),
    avgPath: avg.length === dots.length ? line(avg.map(y)) : '',
    goalY: goalKg === null ? null : y(goalKg),
    flags: flags.map((f) => ({ y: y(f.kg), reached: f.reached, label: f.label })),
    loKg: lo + (pad / (h - pad * 2)) * (hi - lo),
    hiKg: hi - (pad / (h - pad * 2)) * (hi - lo),
    avgY: avg.length > 0 ? y(avg[avg.length - 1]) : null,
  };
}

// --- Cached data from any earlier version ---------------------------------------------------

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function str(v: unknown): string | null {
  return typeof v === 'string' && v.trim() !== '' ? v : null;
}

function num(v: unknown): number | null {
  const n = typeof v === 'string' && v.trim() !== '' ? Number(v) : v;
  return typeof n === 'number' && Number.isFinite(n) ? n : null;
}

function isoDate(v: unknown): string | null {
  const s = str(v);
  return s !== null && ISO_DATE.test(s) ? s : null;
}

/** Cached weigh-ins in any older shape; rows without an id, a date or a weight are dropped. */
export function normalizeWeightLogs(raw: unknown): WeightLogDto[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((r): WeightLogDto[] => {
    if (!isRecord(r)) return [];
    const client_uuid = str(r.client_uuid);
    const id = str(r.id) ?? client_uuid;
    const logged_date = isoDate(r.logged_date);
    const weight_kg = num(r.weight_kg);
    if (id === null || logged_date === null || weight_kg === null) return [];
    return [
      {
        id,
        client_uuid,
        logged_date,
        weight_kg,
        moving_avg_7d: num(r.moving_avg_7d) ?? weight_kg,
        note: str(r.note),
      },
    ];
  });
}

/** Cached milestones in any older shape; rows without an id or weights are dropped. */
export function normalizeMilestones(raw: unknown): MilestoneDto[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((r): MilestoneDto[] => {
    if (!isRecord(r)) return [];
    const id = str(r.id);
    const target_kg = num(r.target_kg);
    const start_kg = num(r.start_kg);
    if (id === null || target_kg === null || start_kg === null) return [];
    const created_at = str(r.created_at) ?? new Date(0).toISOString();
    return [
      {
        id,
        label: str(r.label) ?? 'Milestone',
        target_kg,
        start_kg,
        target_date: isoDate(r.target_date),
        reached_on: isoDate(r.reached_on),
        created_at,
        updated_at: str(r.updated_at) ?? created_at,
      },
    ];
  });
}

/** One tap of the weigh-in stepper: 0.1, or 0.5 when held; rounded to 0.1 and never below 0. */
export function stepWeight(kg: number, held: boolean, dir: 1 | -1): number {
  return Math.max(0, round1(kg + dir * (held ? 0.5 : 0.1)));
}
