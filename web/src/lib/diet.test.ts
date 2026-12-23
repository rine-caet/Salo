import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  diaryReplyAction,
  amountForUnit,
  anchorForServing,
  applyEntryPatch,
  buildEntryPatch,
  convertAmount,
  currentServing,
  defaultMeal,
  entryMeta,
  fuelMeter,
  kcalLeftLabel,
  initialEntryForm,
  isApproximate,
  macroTrack,
  mealTotals,
  measureFor,
  portionAnchor,
  recalcSummary,
  scaleMacros,
  scaleNutrients,
  servingOptions,
  sortChronological,
  unitLabel,
  unitOf,
} from './diet.ts';
import type { DiaryDayResponse, FoodDto, NutrientsPer100 } from './types.ts';
import type { DietEntry, EntryForm, ServingOption } from './types/diet.ts';

function per100(kcal: number, protein_g = 0, carbs_g = 0, fat_g = 0): NutrientsPer100 {
  return { kcal, protein_g, carbs_g, fat_g, fiber_g: 0, sugar_g: 0, sodium_mg: 0 };
}

function food(over: Partial<FoodDto> = {}): FoodDto {
  return {
    id: 'rice',
    source: 'seed',
    barcode: null,
    name: 'Rice',
    brand: null,
    base_unit: 'gram',
    owner_user_id: null,
    nutrients_per_100: per100(130, 2.7, 28, 0.3),
    portions: [],
    ...over,
  };
}

/** Rice, 1 cup: amount 1, 158 g, 205.4 kcal (130 kcal per 100 g). */
function entry(over: Partial<DietEntry> = {}): DietEntry {
  return {
    id: 'e1',
    client_uuid: 'c1',
    logged_date: '2026-12-17',
    meal_slot: 'lunch',
    food_id: 'rice',
    food_name: 'Rice',
    food_source: 'seed',
    portion_label: '1 cup (158g)',
    amount: 1,
    gram_weight: 158,
    kcal: 205.4,
    protein_g: 4.266,
    carbs_g: 44.24,
    fat_g: 0.474,
    fiber_g: 0.6,
    sugar_g: 0.1,
    sodium_mg: 1.6,
    portion_unit: 'serv',
    macros_overridden: false,
    created_at: '2026-12-17T08:00:00Z',
    ...over,
  };
}

function quickAdd(over: Partial<DietEntry> = {}): DietEntry {
  return entry({
    food_id: null,
    food_name: 'Quick Add',
    food_source: 'quick_add',
    portion_label: 'Quick Add',
    amount: 1,
    gram_weight: 0,
    portion_unit: null,
    ...over,
  });
}

function near(actual: number, expected: number, msg?: string) {
  assert.ok(Math.abs(actual - expected) < 1e-9, `${msg ?? 'value'}: ${actual} is not ${expected}`);
}

const BOWL: ServingOption = { label: '1 bowl (350g)', unit: { type: 'portion', gram_weight: 350 }, grams: 350 };
const CUP_240: ServingOption = { label: '1 cup (240g)', unit: { type: 'portion', gram_weight: 240 }, grams: 240 };

test('fuel_meter_bands', () => {
  assert.deepEqual(fuelMeter(0, 2000), { filled: 0, tone: 'amber' });
  assert.deepEqual(fuelMeter(1000, 2000), { filled: 5, tone: 'amber' });
  assert.deepEqual(fuelMeter(1800, 2000), { filled: 9, tone: 'sage' });
  assert.deepEqual(fuelMeter(2100, 2000), { filled: 10, tone: 'sage' });
  assert.deepEqual(fuelMeter(2101, 2000), { filled: 10, tone: 'terra' });
  assert.deepEqual(fuelMeter(500, 0), { filled: 0, tone: 'amber' });
});

test('macro_track_over', () => {
  assert.deepEqual(macroTrack(82, 140), { pct: 59, over: false, overBy: 0 });
  assert.deepEqual(macroTrack(150, 140), { pct: 100, over: true, overBy: 10 });
  assert.deepEqual(macroTrack(5, 0), { pct: 0, over: false, overBy: 0 });
});

test('summary_counts_exercise_when_on', () => {
  const day: DiaryDayResponse = {
    date: '2026-12-17',
    targets: {
      target_kcal: 2000,
      target_protein: 140,
      target_carbs: 200,
      target_fat: 60,
      target_fiber: 30,
      target_sugar: 50,
      target_sodium_mg: 2300,
    },
    entries: [entry({ id: 'a', kcal: 300 }), entry({ id: 'b', kcal: 200 })],
    exercises: [
      {
        id: 'x',
        client_uuid: null,
        logged_date: '2026-12-17',
        activity_name: 'Walk',
        met_value: null,
        duration_min: 30,
        calories_burned: 150,
      },
    ],
    summary: {
      food_kcal: 0,
      protein_g: 0,
      carbs_g: 0,
      fat_g: 0,
      fiber_g: 0,
      sugar_g: 0,
      sodium_mg: 0,
      exercise_kcal: 0,
      include_exercise_in_budget: true,
      effective_goal_kcal: 0,
      remaining_kcal: 0,
    },
  };
  const on = recalcSummary(day, 0);
  assert.equal(on.food_kcal, 500);
  assert.equal(on.exercise_kcal, 150);
  assert.equal(on.effective_goal_kcal, 2150);
  assert.equal(on.remaining_kcal, 1650);
  assert.equal(on.include_exercise_in_budget, true);

  const off = recalcSummary({ ...day, summary: { ...day.summary, include_exercise_in_budget: false } }, 0);
  assert.equal(off.effective_goal_kcal, 2000);
  assert.equal(off.remaining_kcal, 1500);

  // No targets on the day: the fallback target stands in.
  const fallback = recalcSummary({ ...day, targets: null }, 1800);
  assert.equal(fallback.effective_goal_kcal, 1950);
});

test('meal_totals', () => {
  const totals = mealTotals([
    entry({ id: 'a', meal_slot: 'lunch', kcal: 300 }),
    entry({ id: 'b', meal_slot: 'lunch', kcal: 120 }),
    entry({ id: 'c', meal_slot: 'snack', kcal: 90 }),
  ]);
  assert.deepEqual(totals, { breakfast: 0, lunch: 420, dinner: 0, snack: 90 });
});

test('default_meal_boundaries', () => {
  assert.equal(defaultMeal(0), 'snack');
  assert.equal(defaultMeal(239), 'snack');
  assert.equal(defaultMeal(240), 'breakfast');
  assert.equal(defaultMeal(659), 'breakfast');
  assert.equal(defaultMeal(660), 'lunch');
  assert.equal(defaultMeal(959), 'lunch');
  assert.equal(defaultMeal(960), 'dinner');
  assert.equal(defaultMeal(1259), 'dinner');
  assert.equal(defaultMeal(1260), 'snack');
  assert.equal(defaultMeal(1439), 'snack');
});

test('serving_options_order_and_dedupe', () => {
  const sinigang = food({
    portions: [
      { label: '1 bowl (350g)', gram_weight: 350 },
      { label: '1 cup (240g)', gram_weight: 240 },
    ],
  });
  const opts = servingOptions(sinigang);
  assert.deepEqual(
    opts.map((o) => o.label),
    ['1 bowl (350g)', '1 cup (240g)', '1 tbsp (15 ml)', '1 tsp (5 ml)'],
  );
  assert.deepEqual(opts[0], BOWL);
  assert.deepEqual(opts[2].unit, { type: 'tablespoon' });
  assert.equal(opts[2].grams, 15);

  const milk = food({ base_unit: 'milliliter', portions: [] });
  assert.deepEqual(
    servingOptions(milk).map((o) => o.label),
    ['1 cup (240 ml)', '1 tbsp (15 ml)', '1 tsp (5 ml)', '1 fl oz (30 ml)'],
  );
});

test('approximate_mass_volume', () => {
  assert.equal(isApproximate('ml', 'gram'), true);
  assert.equal(isApproximate('L', 'gram'), true);
  assert.equal(isApproximate('g', 'gram'), false);
  assert.equal(isApproximate('oz', 'milliliter'), true);
  assert.equal(isApproximate('ml', 'milliliter'), false);
  assert.equal(isApproximate('serv', 'gram'), false);
});

test('measure_and_label_per_unit', () => {
  assert.deepEqual(measureFor('g', null), { type: 'gram' });
  assert.deepEqual(measureFor('L', null), { type: 'liter' });
  assert.deepEqual(measureFor('oz', BOWL), { type: 'ounce' });
  assert.deepEqual(measureFor('serv', BOWL), { type: 'portion', gram_weight: 350 });
  assert.equal(unitLabel('g', null), '1 g');
  assert.equal(unitLabel('L', null), '1 L');
  assert.equal(unitLabel('serv', BOWL), '1 bowl (350g)');

  const m = scaleMacros(per100(130, 2.7, 28, 0.3), 2, { type: 'ounce' });
  near(m.grams, 56.69904625, 'grams');
  near(m.kcal, 1.3 * 56.69904625, 'kcal');
});

test('entry_meta_lines', () => {
  assert.equal(
    entryMeta(entry({ portion_unit: 'serv', portion_label: '1 bowl (350g)', amount: 1 })),
    'Lunch · 1 serv',
  );
  assert.equal(
    entryMeta(entry({ meal_slot: 'dinner', portion_unit: 'g', portion_label: '1 g', amount: 150 })),
    'Dinner · 150 g',
  );
  assert.equal(entryMeta(quickAdd({ meal_slot: 'snack' })), 'Snack · quick add');
  assert.equal(
    entryMeta(entry({ portion_unit: null, portion_label: '100 g', amount: 1.5 })),
    'Lunch · 150 g',
  );
  // Legacy rows: the unit comes from the label.
  assert.equal(entryMeta(entry({ portion_unit: null, portion_label: '100 ml', amount: 2 })), 'Lunch · 200 ml');
  assert.equal(entryMeta(entry({ portion_unit: undefined, portion_label: '1 oz', amount: 3 })), 'Lunch · 3 oz');
  assert.equal(unitOf(entry({ portion_unit: null, portion_label: '1 cup (240g)' })), 'serv');
});

test('build_patch_omits_unchanged_fields', () => {
  // Every kind of row, opened and saved untouched, sends nothing; changing only the meal sends
  // only the meal. A resent `unit` would make the server recompute and drop hand-edited macros.
  const rows: DietEntry[] = [
    entry({ portion_unit: 'g', portion_label: '1 g', amount: 150, gram_weight: 150 }),
    entry({ portion_unit: 'kg', portion_label: '1 kg', amount: 0.2, gram_weight: 200 }),
    entry({ portion_unit: 'oz', portion_label: '1 oz', amount: 3, gram_weight: 85.05 }),
    entry({ portion_unit: 'serv', portion_label: '1 bowl (350g)', amount: 1, gram_weight: 350 }),
    entry({ portion_unit: 'serv', portion_label: '1 tbsp (15 ml)', amount: 2, gram_weight: 30 }),
    entry({ portion_unit: null, portion_label: '100 g', amount: 1.5, gram_weight: 150 }),
    entry({ portion_unit: null, portion_label: '1 g', amount: 80, gram_weight: 80 }),
    entry({ portion_unit: 'serv', portion_label: '1 cup (158g)', macros_overridden: true, kcal: 300 }),
    quickAdd(),
  ];
  for (const row of rows) {
    const form = initialEntryForm(row);
    assert.deepEqual(buildEntryPatch(row, form), {}, `unchanged ${row.portion_label}`);
    assert.deepEqual(
      buildEntryPatch(row, { ...form, meal_slot: 'dinner' }),
      { meal_slot: 'dinner' },
      `meal only ${row.portion_label}`,
    );
  }

  const grams = entry({ portion_unit: 'g', portion_label: '1 g', amount: 150, gram_weight: 150 });
  // Away to serv and back to g: the unit is unchanged, even though a serving got picked.
  assert.deepEqual(buildEntryPatch(grams, { ...initialEntryForm(grams), serving: BOWL }), {});

  // The same serving picked again from the food's options (a new object, same label).
  const bowl = entry({ portion_unit: 'serv', portion_label: '1 bowl (350g)', gram_weight: 350 });
  assert.deepEqual(buildEntryPatch(bowl, { ...initialEntryForm(bowl), serving: { ...BOWL } }), {});

  // Amount only.
  const one = entry({ amount: 1 });
  assert.deepEqual(buildEntryPatch(one, { ...initialEntryForm(one), amount: 1.5 }), { amount: 1.5 });

  // g → serv with a named serving: the unit, its portion unit and label, nothing else.
  assert.deepEqual(
    buildEntryPatch(grams, { ...initialEntryForm(grams), unit: 'serv', serving: BOWL }),
    {
      unit: { type: 'portion', gram_weight: 350 },
      portion_unit: 'serv',
      portion_label: '1 bowl (350g)',
    },
  );

  // Another serving within serv.
  assert.deepEqual(buildEntryPatch(bowl, { ...initialEntryForm(bowl), serving: CUP_240 }), {
    unit: { type: 'portion', gram_weight: 240 },
    portion_unit: 'serv',
    portion_label: '1 cup (240g)',
  });

  // Touched macros: all four keys.
  assert.deepEqual(
    buildEntryPatch(one, {
      ...initialEntryForm(one),
      macros: { kcal: 250, protein_g: 5, carbs_g: 50, fat_g: 1 },
    }),
    { kcal: 250, protein_g: 5, carbs_g: 50, fat_g: 1 },
  );
});

test('initial_form_matches_row', () => {
  const bowl = entry({ portion_unit: 'serv', portion_label: '1 bowl (350g)', amount: 2, gram_weight: 700 });
  const form: EntryForm = initialEntryForm(bowl);
  assert.equal(form.unit, 'serv');
  assert.deepEqual(form.serving, currentServing(bowl));
  assert.deepEqual(currentServing(bowl), BOWL);
  assert.equal(form.macros, null);
  assert.equal(initialEntryForm(entry({ portion_unit: 'g', portion_label: '1 g' })).serving, null);
});

test('apply_patch_mirrors_server', () => {
  const rice = food();
  const base = entry();

  const doubled = applyEntryPatch(base, { amount: 2 }, rice);
  near(doubled.kcal, 410.8, 'proportional kcal');
  near(doubled.gram_weight, 316, 'proportional grams');
  assert.equal(doubled.amount, 2);

  const overridden = applyEntryPatch(base, { kcal: 300 }, rice);
  assert.equal(overridden.kcal, 300);
  assert.equal(overridden.macros_overridden, true);

  const back = applyEntryPatch(overridden, { amount: 2 }, rice);
  near(back.kcal, 410.8, 'recomputed kcal');
  near(back.gram_weight, 316, 'recomputed grams');
  assert.equal(back.macros_overridden, false);

  const moved = applyEntryPatch(overridden, { meal_slot: 'dinner' }, rice);
  assert.equal(moved.meal_slot, 'dinner');
  assert.equal(moved.kcal, 300);
  assert.equal(moved.macros_overridden, true);

  // An amount equal to the stored one is no change, so the override stays.
  const resent = applyEntryPatch(overridden, { amount: 1 }, rice);
  assert.equal(resent.kcal, 300);
  assert.equal(resent.macros_overridden, true);

  const regrammed = applyEntryPatch(
    base,
    { unit: { type: 'gram' }, amount: 200, portion_unit: 'g', portion_label: '1 g' },
    rice,
  );
  near(regrammed.kcal, 260, 'gram kcal');
  near(regrammed.gram_weight, 200, 'gram weight');
  assert.equal(regrammed.portion_unit, 'g');
  assert.equal(regrammed.portion_label, '1 g');

  // The input row is never mutated.
  assert.equal(base.kcal, 205.4);
});

test('sort_chronological_stable_missing_last', () => {
  const sorted = sortChronological([
    entry({ id: 'late', created_at: '2026-12-17T12:00:00.000000000+00:00' }),
    entry({ id: 'none', created_at: undefined }),
    entry({ id: 'early', created_at: '2026-12-17T07:30:00Z' }),
    entry({ id: 'tie-a', created_at: '2026-12-17T09:00:00Z' }),
    entry({ id: 'tie-b', created_at: '2026-12-17T09:00:00.000Z' }),
  ]);
  assert.deepEqual(
    sorted.map((e) => e.id),
    ['early', 'tie-a', 'tie-b', 'late', 'none'],
  );
});

test('convert_amount_keeps_quantity', () => {
  // Switching the unit bar keeps the same quantity of food, not the same number.
  assert.equal(convertAmount(150, { type: 'gram' }, { type: 'kilogram' }), 0.15);
  assert.equal(convertAmount(0.15, { type: 'kilogram' }, { type: 'gram' }), 150);
  assert.equal(convertAmount(150, { type: 'gram' }, { type: 'portion', gram_weight: 158 }), 0.95);
  assert.equal(convertAmount(1, { type: 'portion', gram_weight: 350 }, { type: 'gram' }), 350);
  assert.equal(convertAmount(2, { type: 'ounce' }, { type: 'gram' }), 56.7);
  assert.equal(convertAmount(1, { type: 'gram' }, { type: 'kilogram' }), 0.001);
  assert.equal(convertAmount(150, { type: 'gram' }, { type: 'milliliter' }), 150);
  // Whole numbers from 100 up: 0.95 of a 158 g cup reads as 150 g, not 150.1 g.
  const cup = { type: 'portion', gram_weight: 158 } as const;
  assert.equal(convertAmount(convertAmount(150, { type: 'gram' }, cup), cup, { type: 'gram' }), 150);
  // Nothing sensible to convert: the amount stays as typed.
  assert.ok(Number.isNaN(convertAmount(Number.NaN, { type: 'gram' }, { type: 'kilogram' })));
  assert.equal(convertAmount(0, { type: 'gram' }, { type: 'kilogram' }), 0);
});

test('scale_nutrients_all_fields', () => {
  // The one scaler: the picker's preview, the patch preview and a new log all use it.
  const s = scaleNutrients(
    { kcal: 130, protein_g: 2.7, carbs_g: 28, fat_g: 0.3, fiber_g: 0.4, sugar_g: 0.1, sodium_mg: 1 },
    1,
    { type: 'portion', gram_weight: 158 },
  );
  near(s.grams, 158, 'grams');
  near(s.kcal, 205.4, 'kcal');
  near(s.protein_g, 4.266, 'protein');
  near(s.carbs_g, 44.24, 'carbs');
  near(s.fat_g, 0.474, 'fat');
  near(s.fiber_g, 0.632, 'fiber');
  near(s.sugar_g, 0.158, 'sugar');
  near(s.sodium_mg, 1.58, 'sodium');
});

test('unit_switch_and_back_restores_amount', () => {
  // The unit bar converts from the amount typed (or opened with), never from the last value it
  // showed, so switching away and back lands on the same amount.
  const rice = food({ portions: [{ label: '1 cup (158g)', gram_weight: 158 }] });
  const cup = servingOptions(rice)[0];

  const g80 = portionAnchor(80, 'g', null);
  assert.equal(amountForUnit(g80, 'serv', cup), 0.51);
  assert.equal(amountForUnit(g80, 'g', cup), 80);
  assert.equal(amountForUnit(g80, 'oz', cup), 2.82);
  assert.equal(amountForUnit(g80, 'g', null), 80);

  const g150 = portionAnchor(150, 'g', null);
  assert.equal(amountForUnit(g150, 'serv', BOWL), 0.43);
  assert.equal(amountForUnit(g150, 'g', BOWL), 150);
  assert.equal(amountForUnit(portionAnchor(50, 'g', null), 'g', BOWL), 50);

  // A serv row comes back to its own serving and count, also as a new object of the same label.
  const bowl1 = portionAnchor(1, 'serv', BOWL);
  assert.equal(amountForUnit(bowl1, 'g', BOWL), 350);
  assert.equal(amountForUnit(bowl1, 'kg', BOWL), 0.35);
  assert.equal(amountForUnit(bowl1, 'serv', BOWL), 1);
  assert.equal(amountForUnit(bowl1, 'serv', { ...BOWL }), 1);
  // Another serving reached through the unit bar is converted, not restored.
  assert.equal(amountForUnit(bowl1, 'serv', CUP_240), 1.46);

  // A serving pill keeps the count, so the quantity moves with it.
  const cup1 = anchorForServing(bowl1, BOWL, CUP_240);
  assert.equal(amountForUnit(cup1, 'g', CUP_240), 240);
  const bowlAgain = anchorForServing(cup1, CUP_240, BOWL);
  assert.equal(amountForUnit(bowlAgain, 'g', BOWL), 350);
  assert.equal(amountForUnit(bowlAgain, 'serv', BOWL), 1);

  // 80 g → serv (cup) → bowl pill → cup pill → g: still 80.
  const viaBowl = anchorForServing(g80, cup, BOWL);
  assert.equal(amountForUnit(viaBowl, 'g', BOWL), 177);
  assert.equal(amountForUnit(anchorForServing(viaBowl, BOWL, cup), 'g', cup), 80);

  // Nothing to convert: a cleared or zero amount stays as it is.
  assert.equal(amountForUnit(portionAnchor(null as unknown as number, 'g', null), 'kg', null), null);
  assert.equal(amountForUnit(portionAnchor(0, 'g', null), 'kg', null), 0);
});

test('hand_edited_row_survives_unit_round_trip', () => {
  // Switching the unit away and back, then saving, sends nothing: no amount and no unit, so the
  // server keeps the hand-typed macros.
  const rice = food({ portions: [{ label: '1 cup (158g)', gram_weight: 158 }] });
  const cup = servingOptions(rice)[0];

  const grams = entry({
    portion_unit: 'g',
    portion_label: '1 g',
    amount: 80,
    gram_weight: 80,
    kcal: 300,
    macros_overridden: true,
  });
  const form = initialEntryForm(grams);
  const anchor = portionAnchor(form.amount, form.unit, form.serving);
  const away: EntryForm = { ...form, unit: 'serv', serving: cup, amount: amountForUnit(anchor, 'serv', cup) };
  assert.equal(away.amount, 0.51);
  const back: EntryForm = { ...away, unit: 'g', amount: amountForUnit(anchor, 'g', away.serving) };
  const patch = buildEntryPatch(grams, back);
  assert.deepEqual(patch, {});
  const saved = applyEntryPatch(grams, patch, rice);
  assert.equal(saved.kcal, 300);
  assert.equal(saved.macros_overridden, true);

  const bowl = entry({
    portion_unit: 'serv',
    portion_label: '1 bowl (350g)',
    gram_weight: 350,
    kcal: 300,
    macros_overridden: true,
  });
  const bowlForm = initialEntryForm(bowl);
  const bowlAnchor = portionAnchor(bowlForm.amount, bowlForm.unit, bowlForm.serving);
  const inGrams: EntryForm = {
    ...bowlForm,
    unit: 'g',
    amount: amountForUnit(bowlAnchor, 'g', bowlForm.serving),
  };
  assert.equal(inGrams.amount, 350);
  const inServ: EntryForm = {
    ...inGrams,
    unit: 'serv',
    amount: amountForUnit(bowlAnchor, 'serv', inGrams.serving),
  };
  assert.deepEqual(buildEntryPatch(bowl, inServ), {});
});

test('kcal left label', () => {
  assert.equal(kcalLeftLabel(1240, 2100), '860 left');
  assert.equal(kcalLeftLabel(2350, 2100), '250 over');
  assert.equal(kcalLeftLabel(2100, 2100), '0 left');
  assert.equal(kcalLeftLabel(0, 12345.4), '12,345 left');
});

// A slow reply for a day the user has left must not replace the day on screen.
test('diary_reply_for_another_day_is_dropped', () => {
  assert.equal(diaryReplyAction({ requested: '2026-12-22', active: '2026-12-22', queued: 0 }), 'apply');
  assert.equal(diaryReplyAction({ requested: '2026-12-22', active: '2026-12-23', queued: 0 }), 'drop');
  assert.equal(diaryReplyAction({ requested: '2026-12-22', active: '2026-12-23', queued: 2 }), 'drop');
  // Changes still queued are newer than the reply: the local copy stays.
  assert.equal(diaryReplyAction({ requested: '2026-12-22', active: '2026-12-22', queued: 1 }), 'keep-local');
});
