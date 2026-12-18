// Home tab rules: the card layout, Up next, the week strip, the greeting and the recap card.
// Pure: imports carry no Svelte, so `node --test` runs this file directly.

import { addDaysIso, weekStartIso } from './hero.ts';

export type HomeCardId = 'water' | 'food' | 'quests' | 'weight' | 'boss' | 'journal' | 'training';

export interface HomeCardSetting {
  id: HomeCardId;
  shown: boolean;
}

/** Each card's name and `Icon` name, for Home and Edit Home. */
export const HOME_CARD_META: Record<
  HomeCardId,
  { label: string; icon: 'water' | 'diet' | 'plan' | 'weight' | 'hero' | 'journal' | 'workout' }
> = {
  water: { label: 'Water', icon: 'water' },
  food: { label: 'Food', icon: 'diet' },
  quests: { label: 'Quests', icon: 'plan' },
  weight: { label: 'Weight', icon: 'weight' },
  boss: { label: 'Weekly boss', icon: 'hero' },
  journal: { label: 'Journal', icon: 'journal' },
  training: { label: 'Training', icon: 'workout' },
};

export const DEFAULT_LAYOUT: readonly HomeCardSetting[] = [
  { id: 'water', shown: true },
  { id: 'food', shown: true },
  { id: 'quests', shown: true },
  { id: 'weight', shown: true },
  { id: 'boss', shown: true },
  { id: 'journal', shown: true },
  { id: 'training', shown: false },
];

const NUTRITION_ONLY_DROPS: readonly HomeCardId[] = ['quests', 'boss', 'training'];

/** The cards this account can show; nutrition-only has no quests, boss or training. */
export function availableCards(nutritionOnly: boolean): HomeCardId[] {
  return DEFAULT_LAYOUT.map((c) => c.id).filter((id) => !nutritionOnly || !NUTRITION_ONLY_DROPS.includes(id));
}

/**
 * The saved order first, without unknown, unavailable or repeated ids; then the available cards
 * it lacks, in the default order with their default shown flag.
 */
export function mergeLayout(
  saved: readonly { id: string; shown: boolean }[] | null,
  available: readonly HomeCardId[],
): HomeCardSetting[] {
  const out: HomeCardSetting[] = [];
  const seen = new Set<string>();
  for (const c of saved ?? []) {
    if (seen.has(c.id) || !available.includes(c.id as HomeCardId)) continue;
    seen.add(c.id);
    out.push({ id: c.id as HomeCardId, shown: c.shown });
  }
  for (const id of available) {
    if (seen.has(id)) continue;
    out.push({ id, shown: DEFAULT_LAYOUT.find((c) => c.id === id)?.shown ?? true });
  }
  return out;
}

/** Swaps the card with its neighbour; at an end the layout comes back unchanged. */
export function moveCard(
  layout: readonly HomeCardSetting[],
  id: HomeCardId,
  dir: -1 | 1,
): HomeCardSetting[] {
  const i = layout.findIndex((c) => c.id === id);
  const j = i + dir;
  const next = [...layout];
  if (i < 0 || j < 0 || j >= layout.length) return next;
  [next[i], next[j]] = [next[j], next[i]];
  return next;
}

/** 05:00–11:59 morning, 12:00–17:59 afternoon, otherwise evening (local minutes since midnight). */
export function greeting(minuteOfDay: number): string {
  if (minuteOfDay >= 300 && minuteOfDay < 720) return 'Good morning';
  if (minuteOfDay >= 720 && minuteOfDay < 1080) return 'Good afternoon';
  return 'Good evening';
}

/** Nothing used yet on this account: Home shows the day-one welcome. */
export function isDayOne(used: readonly string[]): boolean {
  return used.length === 0;
}

/** A card teaches until its area has been used. */
export function cardTeaches(id: HomeCardId, used: readonly string[]): boolean {
  return !used.includes(id);
}

/** Areas with data now that are not yet marked used. */
export function newlySeen(
  used: readonly string[],
  signals: Partial<Record<HomeCardId, boolean>>,
): HomeCardId[] {
  return (Object.keys(signals) as HomeCardId[]).filter((id) => signals[id] === true && !used.includes(id));
}

/** The seven dates, Monday first, of the week `offsetWeeks` away from today's. */
export function weekDays(today: string, offsetWeeks: number): string[] {
  const monday = addDaysIso(weekStartIso(today), offsetWeeks * 7);
  return Array.from({ length: 7 }, (_, i) => addDaysIso(monday, i));
}

/** The calendar months the days fall in, in order, without repeats. */
export function monthsFor(days: readonly string[]): { year: number; month: number }[] {
  const out: { year: number; month: number }[] = [];
  for (const d of days) {
    const year = Number(d.slice(0, 4));
    const month = Number(d.slice(5, 7));
    if (!out.some((m) => m.year === year && m.month === month)) out.push({ year, month });
  }
  return out;
}

export interface DayFigures {
  food_entries: number;
  water_ml: number;
  todo_completed_count: number;
  daily_completed_count: number;
}

/** The week strip's dots: food logged, water goal met, a quest done. */
export function dayDots(
  day: DayFigures | undefined,
  waterGoalMl: number,
): { food: boolean; water: boolean; quest: boolean } {
  if (!day) return { food: false, water: false, quest: false };
  return {
    food: day.food_entries > 0,
    water: day.water_ml >= waterGoalMl,
    quest: day.todo_completed_count > 0 || day.daily_completed_count > 0,
  };
}

/** The recap card: hidden before 18:00, then open until the hearth is claimed. */
export function recapState(minuteOfDay: number, claimed: boolean): 'hidden' | 'open' | 'done' {
  if (minuteOfDay < 1080) return 'hidden';
  return claimed ? 'done' : 'open';
}

export interface UpNextInput {
  dayOne: boolean;
  nutritionOnly: boolean;
  /** Today's plan, only while it is scheduled or in progress. */
  workout: { routineName: string; exerciseCount: number } | null;
  /** Unfinished dailies and to-dos due today, in Plan › Quests order. */
  questsDue: readonly { id: string; title: string }[];
  waterShown: boolean;
  waterMl: number;
  waterGoalMl: number;
}

export type UpNext =
  | { kind: 'start' }
  | { kind: 'workout'; routineName: string; exerciseCount: number }
  | { kind: 'quest'; id: string; title: string }
  | { kind: 'water'; waterMl: number; waterGoalMl: number }
  | { kind: 'done' };

/** Day one, then the workout, then the first quest, then water under its goal; otherwise done. */
export function upNext(i: UpNextInput): UpNext {
  if (i.dayOne) return { kind: 'start' };
  if (!i.nutritionOnly && i.workout) return { kind: 'workout', ...i.workout };
  if (!i.nutritionOnly && i.questsDue.length > 0) {
    const q = i.questsDue[0];
    return { kind: 'quest', id: q.id, title: q.title };
  }
  if (i.waterShown && i.waterMl < i.waterGoalMl) {
    return { kind: 'water', waterMl: i.waterMl, waterGoalMl: i.waterGoalMl };
  }
  return { kind: 'done' };
}

const DAY_NAMES = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];

/** What a screen reader says for a week-strip day: "Friday 18, today, food logged, water goal met". */
export function stripDayLabel(
  iso: string,
  dots: { food: boolean; water: boolean; quest: boolean },
  isToday: boolean,
): string {
  const [y, m, d] = iso.split('-').map(Number);
  const parts = [`${DAY_NAMES[new Date(Date.UTC(y, m - 1, d)).getUTCDay()]} ${d}`];
  if (isToday) parts.push('today');
  if (dots.food) parts.push('food logged');
  if (dots.water) parts.push('water goal met');
  if (dots.quest) parts.push('quest done');
  return parts.join(', ');
}

interface DueQuest {
  id: string;
  title: string;
  completed_on_date: boolean;
}

/** Today's dailies and to-dos (as `localDay` gives them): done of due, and the open ones in order. */
export function questsToday(day: { dailies: readonly DueQuest[]; todos: readonly DueQuest[] }): {
  done: number;
  due: number;
  open: { id: string; title: string }[];
} {
  const all = [...day.dailies, ...day.todos];
  return {
    done: all.filter((t) => t.completed_on_date).length,
    due: all.length,
    open: all.filter((t) => !t.completed_on_date).map((t) => ({ id: t.id, title: t.title })),
  };
}

/**
 * The whole saved layout after a change made to the cards this mode offers (`visible`): those
 * take their new order and switches, and the cards it does not offer (nutrition-only drops
 * three) keep their places for when the mode changes back.
 */
export function withVisibleOrder(
  full: readonly HomeCardSetting[],
  visible: readonly HomeCardSetting[],
): HomeCardSetting[] {
  const ids = new Set(visible.map((c) => c.id));
  let next = 0;
  return full.map((c) => (ids.has(c.id) ? { ...visible[next++] } : { ...c }));
}

/** A card's name: the boss card is "Your hero" until the hero has earned anything. */
export function cardLabel(id: HomeCardId, used: readonly string[]): string {
  return id === 'boss' && cardTeaches(id, used) ? 'Your hero' : HOME_CARD_META[id].label;
}
