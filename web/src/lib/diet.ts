// Pure Diet tab logic: fuel meter, macro tracks, day summary, units and servings, the entry
// patch and its local mirror of the server's rules. Type-only imports, no DOM.

import type {
  BaseUnit,
  DiaryDayResponse,
  DiaryEntryDto,
  DiarySummaryDto,
  FoodDto,
  MealSlot,
  MeasureUnit,
  NutrientsPer100,
} from './types';
import type {
  DietEntry,
  EntryForm,
  EntryPatch,
  Macros,
  PortionAnchor,
  PortionUnit,
  ServingOption,
} from './types/diet';

export const PORTION_UNITS: readonly PortionUnit[] = ['g', 'kg', 'ml', 'L', 'oz', 'serv'];

export const MEAL_LABELS: Record<MealSlot, string> = {
  breakfast: 'Breakfast',
  lunch: 'Lunch',
  dinner: 'Dinner',
  snack: 'Snack',
};

/** Amounts closer than this are the same amount (the server uses the same tolerance). */
const SAME_AMOUNT = 1e-9;

// --- Fuel card ---------------------------------------------------------------------------

/** The 10-segment meter: amber while filling, sage from 90% to 105% of the target, terra past it. */
/** What is left of the day's calories, or how far over: "860 left", "250 over". */
export function kcalLeftLabel(eaten: number, target: number): string {
  const fmt = (n: number) => Math.round(n).toLocaleString('en-US');
  return eaten > target ? `${fmt(eaten - target)} over` : `${fmt(target - eaten)} left`;
}

export function fuelMeter(
  eatenKcal: number,
  targetKcal: number,
): { filled: number; tone: 'amber' | 'sage' | 'terra' } {
  if (!(targetKcal > 0)) return { filled: 0, tone: 'amber' };
  const pct = Math.max(0, eatenKcal) / targetKcal;
  const filled = Math.min(10, Math.round(pct * 10));
  const tone = pct > 1.05 ? 'terra' : pct >= 0.9 ? 'sage' : 'amber';
  return { filled, tone };
}

/** A macro track: fill percent (capped at 100) and, past the target, the whole grams over. */
export function macroTrack(
  value: number,
  target: number,
): { pct: number; over: boolean; overBy: number } {
  if (!(target > 0)) return { pct: 0, over: false, overBy: 0 };
  const pct = Math.min(100, Math.max(0, Math.round((value / target) * 100)));
  const overBy = Math.max(0, Math.round(value - target));
  return { pct, over: overBy > 0, overBy };
}

/** The day's totals, as the store recalculates them: exercise counts when the budget includes it. */
export function recalcSummary(day: DiaryDayResponse, fallbackTargetKcal: number): DiarySummaryDto {
  let food_kcal = 0;
  let protein_g = 0;
  let carbs_g = 0;
  let fat_g = 0;
  let fiber_g = 0;
  let sugar_g = 0;
  let sodium_mg = 0;
  for (const e of day.entries) {
    food_kcal += e.kcal;
    protein_g += e.protein_g;
    carbs_g += e.carbs_g;
    fat_g += e.fat_g;
    fiber_g += e.fiber_g;
    sugar_g += e.sugar_g;
    sodium_mg += e.sodium_mg;
  }
  const exercise_kcal = day.exercises.reduce((sum, ex) => sum + ex.calories_burned, 0);
  const baseGoal = day.targets?.target_kcal ?? fallbackTargetKcal;
  const effective_goal_kcal = day.summary.include_exercise_in_budget
    ? baseGoal + exercise_kcal
    : baseGoal;
  return {
    ...day.summary,
    food_kcal,
    protein_g,
    carbs_g,
    fat_g,
    fiber_g,
    sugar_g,
    sodium_mg,
    exercise_kcal,
    effective_goal_kcal,
    remaining_kcal: effective_goal_kcal - food_kcal,
  };
}

/** Calories per meal. */
export function mealTotals(entries: DiaryEntryDto[]): Record<MealSlot, number> {
  const totals: Record<MealSlot, number> = { breakfast: 0, lunch: 0, dinner: 0, snack: 0 };
  for (const e of entries) {
    if (e.meal_slot in totals) totals[e.meal_slot] += e.kcal;
  }
  return totals;
}

/** The meal a new entry starts on, by local time of day (minutes after midnight). */
export function defaultMeal(minuteOfDay: number): MealSlot {
  if (minuteOfDay < 4 * 60) return 'snack';
  if (minuteOfDay < 11 * 60) return 'breakfast';
  if (minuteOfDay < 16 * 60) return 'lunch';
  if (minuteOfDay < 21 * 60) return 'dinner';
  return 'snack';
}

// --- Units and servings ------------------------------------------------------------------

const FIXED_MEASURES: Record<Exclude<PortionUnit, 'serv'>, MeasureUnit['type']> = {
  g: 'gram',
  kg: 'kilogram',
  ml: 'milliliter',
  L: 'liter',
  oz: 'ounce',
};

/** Labels the old picker stored for plain units; a row whose label is one of them is in that unit. */
const LABEL_UNITS: Record<string, PortionUnit> = {
  '1 g': 'g',
  '1 kg': 'kg',
  '1 ml': 'ml',
  '1 L': 'L',
  '1 oz': 'oz',
};

/** Used only if `serv` arrives without a serving, which the sheets never send. */
const FALLBACK_SERVING: ServingOption = {
  label: '100 g',
  unit: { type: 'portion', gram_weight: 100 },
  grams: 100,
};

/** The unit sent to the server for a portion unit (and, for `serv`, the chosen serving). */
export function measureFor(unit: PortionUnit, serving: ServingOption | null): MeasureUnit {
  if (unit === 'serv') return (serving ?? FALLBACK_SERVING).unit;
  return { type: FIXED_MEASURES[unit] } as MeasureUnit;
}

/** The `portion_label` stored with an entry: '1 g' … '1 oz', or the serving's own label. */
export function unitLabel(unit: PortionUnit, serving: ServingOption | null): string {
  if (unit === 'serv') return (serving ?? FALLBACK_SERVING).label;
  return `1 ${unit}`;
}

/** True when the unit measures volume for a food kept by mass, or the reverse (1 g = 1 ml). */
export function isApproximate(unit: PortionUnit, base: BaseUnit): boolean {
  if (base === 'gram') return unit === 'ml' || unit === 'L';
  return unit === 'g' || unit === 'kg' || unit === 'oz';
}

const HOUSEHOLD: { prefix: string; label: string; unit: MeasureUnit; liquidOnly: boolean }[] = [
  { prefix: '1 cup', label: '1 cup (240 ml)', unit: { type: 'cup' }, liquidOnly: false },
  { prefix: '1 tbsp', label: '1 tbsp (15 ml)', unit: { type: 'tablespoon' }, liquidOnly: false },
  { prefix: '1 tsp', label: '1 tsp (5 ml)', unit: { type: 'teaspoon' }, liquidOnly: false },
  { prefix: '1 fl oz', label: '1 fl oz (30 ml)', unit: { type: 'fluid_ounce' }, liquidOnly: true },
];

function startsWithMeasure(label: string, prefix: string): boolean {
  const l = label.trim().toLowerCase();
  return l.startsWith(prefix) && !/[a-z]/.test(l.charAt(prefix.length));
}

/** The serving pills for a food: its named portions, then household measures it does not name. */
export function servingOptions(food: FoodDto): ServingOption[] {
  const named: ServingOption[] = food.portions.map((p) => ({
    label: p.label,
    unit: { type: 'portion', gram_weight: p.gram_weight },
    grams: p.gram_weight,
  }));
  const household = HOUSEHOLD.filter(
    (h) =>
      (!h.liquidOnly || food.base_unit === 'milliliter') &&
      !food.portions.some((p) => startsWithMeasure(p.label, h.prefix)),
  ).map((h) => ({ label: h.label, unit: h.unit, grams: gramsFor(1, h.unit) }));
  return [...named, ...household];
}

/** The serving an entry was logged with, rebuilt from its own grams per amount. */
export function currentServing(entry: DietEntry): ServingOption {
  const grams = entry.amount > 0 ? entry.gram_weight / entry.amount : entry.gram_weight;
  return {
    label: entry.portion_label,
    unit: { type: 'portion', gram_weight: grams },
    grams,
  };
}

/** Canonical grams (or ml) for an amount, with the same factors as salo-core `to_canonical_amount`. */
export function gramsFor(amount: number, unit: MeasureUnit): number {
  switch (unit.type) {
    case 'gram':
    case 'milliliter':
      return amount;
    case 'kilogram':
    case 'liter':
      return amount * 1000;
    case 'ounce':
      return amount * 28.349523125;
    case 'pound':
      return amount * 453.59237;
    case 'cup':
      return amount * 240;
    case 'tablespoon':
      return amount * 15;
    case 'teaspoon':
      return amount * 5;
    case 'fluid_ounce':
      return amount * 29.5735295625;
    case 'portion':
      return amount * unit.gram_weight;
  }
}

/**
 * The same quantity in another unit, rounded to read well: 150 g becomes 0.15 kg or 0.95 of a
 * 158 g serving. Whole numbers from 100 up, two decimals from 1, two significant digits below;
 * a missing or zero amount is left as it is.
 */
export function convertAmount(amount: number, from: MeasureUnit, to: MeasureUnit): number {
  const per = gramsFor(1, to);
  if (!(Number.isFinite(amount) && amount > 0) || !(per > 0)) return amount;
  const v = gramsFor(amount, from) / per;
  if (v >= 100) return Math.round(v);
  return v >= 1 ? Math.round(v * 100) / 100 : Number(v.toPrecision(2));
}

/** The unit bar's anchor for an amount the user typed, or the one the picker opened with. */
export function portionAnchor(
  amount: number,
  unit: PortionUnit,
  serving: ServingOption | null,
): PortionAnchor {
  return { amount, unit, serving, grams: gramsFor(amount, measureFor(unit, serving)) };
}

function sameUnit(
  unit: PortionUnit,
  serving: ServingOption | null,
  otherUnit: PortionUnit,
  otherServing: ServingOption | null,
): boolean {
  if (unit !== otherUnit) return false;
  return unit !== 'serv' || (serving?.label ?? null) === (otherServing?.label ?? null);
}

/**
 * The amount the picker shows in a unit (and, for `serv`, a serving). Back on the anchor's own
 * unit and serving with its quantity unchanged, that is the anchor's amount exactly; otherwise
 * the anchor's quantity, converted. Always from the anchor, never from the last amount shown, so
 * switching away and back sends no amount and no unit, and hand-edited macros stay.
 */
export function amountForUnit(
  anchor: PortionAnchor,
  unit: PortionUnit,
  serving: ServingOption | null,
): number {
  if (!(Number.isFinite(anchor.grams) && anchor.grams > 0)) return anchor.amount;
  const own = gramsFor(anchor.amount, measureFor(anchor.unit, anchor.serving));
  if (
    sameUnit(unit, serving, anchor.unit, anchor.serving) &&
    Math.abs(anchor.grams - own) <= SAME_AMOUNT * Math.max(1, own)
  ) {
    return anchor.amount;
  }
  return convertAmount(anchor.grams, { type: 'gram' }, measureFor(unit, serving));
}

/** A serving pill keeps the count (1 bowl becomes 1 cup), so the anchor's quantity moves with it. */
export function anchorForServing(
  anchor: PortionAnchor,
  from: ServingOption | null,
  to: ServingOption,
): PortionAnchor {
  const per = gramsFor(1, measureFor('serv', from));
  if (!(Number.isFinite(anchor.grams) && anchor.grams > 0) || !(per > 0)) return anchor;
  return { ...anchor, grams: (anchor.grams / per) * gramsFor(1, to.unit) };
}

type Scaled = NutrientsPer100 & { grams: number };

/** Every nutrient and the grams for an amount of a food: the one scaler for previews and logs. */
export function scaleNutrients(
  per100: NutrientsPer100,
  amount: number,
  unit: MeasureUnit,
): Scaled {
  const grams = gramsFor(amount, unit);
  const s = grams / 100;
  return {
    grams,
    kcal: per100.kcal * s,
    protein_g: per100.protein_g * s,
    carbs_g: per100.carbs_g * s,
    fat_g: per100.fat_g * s,
    fiber_g: per100.fiber_g * s,
    sugar_g: per100.sugar_g * s,
    sodium_mg: per100.sodium_mg * s,
  };
}

/** Calories and macros for an amount of a food. */
export function scaleMacros(
  per100: NutrientsPer100,
  amount: number,
  unit: MeasureUnit,
): Macros & { grams: number } {
  const s = scaleNutrients(per100, amount, unit);
  return { kcal: s.kcal, protein_g: s.protein_g, carbs_g: s.carbs_g, fat_g: s.fat_g, grams: s.grams };
}

function isPortionUnit(value: unknown): value is PortionUnit {
  return typeof value === 'string' && (PORTION_UNITS as readonly string[]).includes(value);
}

/** The unit an entry is shown in; rows logged before 0.2.0 take it from their label. */
export function unitOf(entry: DietEntry): PortionUnit {
  if (isPortionUnit(entry.portion_unit)) return entry.portion_unit;
  return LABEL_UNITS[entry.portion_label.trim()] ?? 'serv';
}

function formatAmount(n: number): string {
  return String(Math.round(n * 100) / 100);
}

/** The muted line under a row's name: 'Lunch · 1 serv', 'Dinner · 150 g', 'Snack · quick add'. */
export function entryMeta(entry: DietEntry): string {
  const meal = MEAL_LABELS[entry.meal_slot] ?? entry.meal_slot;
  if (entry.food_source === 'quick_add') return `${meal} · quick add`;
  const unit = unitOf(entry);
  if (unit !== 'serv') return `${meal} · ${formatAmount(entry.amount)} ${unit}`;
  // A per-100 serving reads better as its total.
  const per100 = /^100 (g|ml)$/.exec(entry.portion_label.trim());
  if (per100) return `${meal} · ${formatAmount(entry.amount * 100)} ${per100[1]}`;
  return `${meal} · ${formatAmount(entry.amount)} serv`;
}

// --- The entry patch ---------------------------------------------------------------------

/** The sheet's starting state for a row: saving it untouched builds an empty patch. */
export function initialEntryForm(entry: DietEntry): EntryForm {
  const unit = unitOf(entry);
  return {
    meal_slot: entry.meal_slot,
    amount: entry.amount,
    unit,
    serving: unit === 'serv' ? currentServing(entry) : null,
    macros: null,
  };
}

function unitChanged(original: DietEntry, form: EntryForm): boolean {
  if (form.unit !== unitOf(original)) return true;
  return form.unit === 'serv' && form.serving !== null && form.serving.label !== original.portion_label;
}

/**
 * Only what the form changed. An unchanged amount or unit is left out: the server recomputes
 * from the food when it gets a unit, which would drop the entry's hand-edited macros.
 */
export function buildEntryPatch(original: DietEntry, form: EntryForm): EntryPatch {
  const patch: EntryPatch = {};
  if (form.meal_slot !== original.meal_slot) patch.meal_slot = form.meal_slot;
  if (original.food_source !== 'quick_add') {
    if (Math.abs(form.amount - original.amount) > SAME_AMOUNT) patch.amount = form.amount;
    if (original.food_id !== null && unitChanged(original, form)) {
      patch.unit = measureFor(form.unit, form.serving);
      patch.portion_unit = form.unit;
      patch.portion_label = unitLabel(form.unit, form.serving);
    }
  }
  if (form.macros) {
    patch.kcal = form.macros.kcal;
    patch.protein_g = form.macros.protein_g;
    patch.carbs_g = form.macros.carbs_g;
    patch.fat_g = form.macros.fat_g;
  }
  return patch;
}

function portionUnitFor(unit: MeasureUnit): PortionUnit {
  switch (unit.type) {
    case 'gram':
      return 'g';
    case 'kilogram':
      return 'kg';
    case 'ounce':
      return 'oz';
    case 'milliliter':
      return 'ml';
    case 'liter':
      return 'L';
    default:
      return 'serv';
  }
}

/**
 * The patched row, as `patch_diary_entry_internal` computes it: a new unit, or a new amount on a
 * hand-edited row, goes back to the food; a plain new amount scales the row; macros override.
 * `food` is the entry's food when known; without it the row scales as the server's fallback does.
 */
export function applyEntryPatch(entry: DietEntry, patch: EntryPatch, food: FoodDto | null): DietEntry {
  const next: DietEntry = { ...entry };
  const newAmount =
    patch.amount !== undefined && Math.abs(patch.amount - entry.amount) > SAME_AMOUNT
      ? patch.amount
      : undefined;

  if (patch.meal_slot !== undefined) next.meal_slot = patch.meal_slot;

  const fromFood =
    food !== null &&
    entry.food_id !== null &&
    (patch.unit !== undefined || (newAmount !== undefined && entry.macros_overridden === true));

  if (fromFood) {
    const amount = newAmount ?? entry.amount;
    const unit: MeasureUnit = patch.unit ?? {
      type: 'portion',
      gram_weight: entry.gram_weight / entry.amount,
    };
    const s = scaleNutrients(food.nutrients_per_100, amount, unit);
    next.amount = amount;
    next.gram_weight = s.grams;
    next.kcal = s.kcal;
    next.protein_g = s.protein_g;
    next.carbs_g = s.carbs_g;
    next.fat_g = s.fat_g;
    next.fiber_g = s.fiber_g;
    next.sugar_g = s.sugar_g;
    next.sodium_mg = s.sodium_mg;
    next.macros_overridden = false;
    if (patch.unit !== undefined) next.portion_unit = patch.portion_unit ?? portionUnitFor(patch.unit);
  } else if (newAmount !== undefined) {
    const ratio = newAmount / entry.amount;
    next.amount = newAmount;
    next.gram_weight *= ratio;
    next.kcal *= ratio;
    next.protein_g *= ratio;
    next.carbs_g *= ratio;
    next.fat_g *= ratio;
    next.fiber_g *= ratio;
    next.sugar_g *= ratio;
    next.sodium_mg *= ratio;
  }

  if (patch.portion_label !== undefined) next.portion_label = patch.portion_label.trim();
  if (patch.unit === undefined && patch.portion_unit !== undefined) {
    next.portion_unit = patch.portion_unit;
  }
  if (
    patch.kcal !== undefined ||
    patch.protein_g !== undefined ||
    patch.carbs_g !== undefined ||
    patch.fat_g !== undefined
  ) {
    next.kcal = patch.kcal ?? next.kcal;
    next.protein_g = patch.protein_g ?? next.protein_g;
    next.carbs_g = patch.carbs_g ?? next.carbs_g;
    next.fat_g = patch.fat_g ?? next.fat_g;
    next.macros_overridden = true;
  }
  return next;
}

/** Oldest first, by when each row was logged; rows without a time keep their order at the end. */
export function sortChronological(entries: DietEntry[]): DietEntry[] {
  const keyed = entries.map((e, i) => {
    const t = e.created_at ? Date.parse(e.created_at) : Number.NaN;
    return { e, i, t: Number.isFinite(t) ? t : Number.POSITIVE_INFINITY };
  });
  keyed.sort((a, b) => (a.t === b.t ? a.i - b.i : a.t - b.t));
  return keyed.map((k) => k.e);
}

/**
 * What to do with a diary day the server sent: drop it when the user has moved to another day
 * meanwhile, keep the local copy while changes are still queued (they are newer), else apply.
 */
export function diaryReplyAction(s: {
  requested: string;
  active: string;
  queued: number;
}): 'apply' | 'drop' | 'keep-local' {
  if (s.requested !== s.active) return 'drop';
  return s.queued > 0 ? 'keep-local' : 'apply';
}
