import { test } from 'node:test';
import assert from 'node:assert/strict';
import {
  buildRecipe,
  customFoodIssue,
  defaultPortion,
  detachDeletedFood,
  filterPantry,
  foodFromBody,
  isOwnedFood,
  isStaleOwnFood,
  newClientId,
  normalizeFoods,
  normalizePantryItems,
  normalizeRecipes,
  portionKcal,
  recipeIngredientsPer100,
  recipeIssue,
  recipeNutrition,
  rowMeta,
} from './pantry.ts';
import type { FoodDto, NutrientsPer100, RecipeDto } from './types.ts';
import type { CustomFoodBody, PantryItemDto } from './types/diet.ts';

function per100(kcal: number, protein_g = 0, carbs_g = 0, fat_g = 0): NutrientsPer100 {
  return { kcal, protein_g, carbs_g, fat_g, fiber_g: 0, sugar_g: 0, sodium_mg: 0 };
}

function food(over: Partial<FoodDto> = {}): FoodDto {
  return {
    id: 'f1',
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

function item(f: Partial<FoodDto>, kind: PantryItemDto['kind'] = 'saved'): PantryItemDto {
  return { kind, food: food(f), recipe_id: kind === 'recipe' ? `rec_${f.id}` : null };
}

function body(over: Partial<CustomFoodBody> = {}): CustomFoodBody {
  return {
    name: 'Ube jam',
    brand: null,
    barcode: null,
    base_unit: 'gram',
    nutrients_per_100: per100(250, 2, 55, 3),
    portions: [],
    ...over,
  };
}

function near(actual: number, expected: number, eps = 0.01) {
  assert.ok(Math.abs(actual - expected) < eps, `${actual} is not ≈ ${expected}`);
}

test('filter_unicode_case', () => {
  const items = [
    item({ id: 'a', name: 'PIÑA Juice' }),
    item({ id: 'b', name: 'Chicken adobo', brand: "Lola's Adobo Co" }),
    item({ id: 'c', name: 'Rice' }),
  ];
  assert.deepEqual(
    filterPantry(items, 'piña').map((i) => i.food.id),
    ['a'],
  );
  assert.deepEqual(
    filterPantry(items, 'adobo').map((i) => i.food.id),
    ['b'],
  );
  // The brand alone matches too.
  assert.deepEqual(
    filterPantry([item({ id: 'd', name: 'Sauce', brand: "Lola's Adobo Co" })], 'adobo').map(
      (i) => i.food.id,
    ),
    ['d'],
  );
  assert.deepEqual(
    filterPantry(items, '').map((i) => i.food.id),
    ['a', 'b', 'c'],
  );
  assert.deepEqual(
    filterPantry(items, '   ').map((i) => i.food.id),
    ['a', 'b', 'c'],
  );
  // A decomposed ñ (n + combining tilde) still matches.
  assert.deepEqual(
    filterPantry(items, 'piña').map((i) => i.food.id),
    ['a'],
  );
});

test('default_portion_fallbacks', () => {
  assert.deepEqual(defaultPortion(food()), { label: '100 g', gram_weight: 100 });
  assert.deepEqual(defaultPortion(food({ base_unit: 'milliliter' })), {
    label: '100 ml',
    gram_weight: 100,
  });
  const withPortions = food({
    portions: [
      { label: '1 cup (158g)', gram_weight: 158 },
      { label: '1 bowl (300g)', gram_weight: 300 },
    ],
  });
  assert.deepEqual(defaultPortion(withPortions), { label: '1 cup (158g)', gram_weight: 158 });
  assert.equal(portionKcal(withPortions), 205); // 130 × 1.58 = 205.4
  assert.equal(portionKcal(food()), 130);
});

test('recipe_nutrition_matches_core', () => {
  const ings = [
    { per100: per100(130), grams: 200 },
    { per100: per100(50), grams: 100 },
  ];
  const raw = recipeNutrition(ings, 2, null);
  assert.equal(raw.cookedGrams, 300);
  near(raw.per100.kcal, 103.33);
  near(raw.perServing.kcal, 155);
  assert.equal(raw.servingGrams, 150);

  const cooked = recipeNutrition(ings, 2, 250);
  assert.equal(cooked.cookedGrams, 250);
  near(cooked.per100.kcal, 124);
  assert.equal(cooked.servingGrams, 125);
  near(cooked.perServing.kcal, 155);
});

test('client_id_format', () => {
  const id = newClientId('cust_', '123e4567-e89b-12d3-a456-426614174000');
  assert.equal(id, 'cust_123e4567e89b12d3a456426614174000');
  assert.match(id, /^cust_[A-Za-z0-9_-]{8,64}$/);
  assert.match(newClientId('rec_', '123e4567-e89b-12d3-a456-426614174000'), /^rec_[0-9a-f]{32}$/);
  assert.match(
    newClientId('rfood_', '123e4567-e89b-12d3-a456-426614174000'),
    /^rfood_[0-9a-f]{32}$/,
  );
});

test('recipe_issue_blocks_deleted_food', () => {
  const ok = [{ food_id: 'f1', grams: 200 }];
  assert.equal(recipeIssue('Adobo', 4, ok), null);
  assert.equal(
    recipeIssue('Adobo', 4, [...ok, { food_id: null, grams: 100 }]),
    'Remove ingredients whose food was deleted',
  );
  assert.equal(recipeIssue('', 4, ok), 'Name the recipe');
  assert.equal(recipeIssue('   ', 4, ok), 'Name the recipe');
  assert.equal(recipeIssue('Adobo', 0, ok), 'Servings must be above 0');
  assert.equal(recipeIssue('Adobo', Number.NaN, ok), 'Servings must be above 0');
  assert.equal(recipeIssue('Adobo', 4, []), 'Add at least one ingredient');
  assert.equal(
    recipeIssue('Adobo', 4, [{ food_id: 'f1', grams: 0 }]),
    'Each ingredient needs grams above 0',
  );
});

test('owned_food', () => {
  assert.equal(isOwnedFood(food({ source: 'custom', owner_user_id: 'u1' }), 'u1'), true);
  assert.equal(isOwnedFood(food({ source: 'recipe', owner_user_id: 'u1' }), 'u1'), true);
  assert.equal(isOwnedFood(food({ source: 'custom', owner_user_id: 'u1' }), 'u2'), false);
  assert.equal(isOwnedFood(food({ source: 'seed', owner_user_id: null }), 'u1'), false);
  assert.equal(isOwnedFood(food({ source: 'seed', owner_user_id: null }), null), false);
  assert.equal(isOwnedFood(food({ source: 'openfoodfacts', owner_user_id: 'u1' }), 'u1'), false);
});

test('custom_food_issue_messages', () => {
  assert.equal(customFoodIssue(body()), null);
  assert.equal(customFoodIssue(body({ name: '  ' })), 'Name the food');
  assert.equal(
    customFoodIssue(body({ nutrients_per_100: per100(-1) })),
    'Calories must be 0 or more',
  );
  assert.equal(
    customFoodIssue(body({ nutrients_per_100: per100(Number.NaN) })),
    'Calories must be 0 or more',
  );
  assert.equal(customFoodIssue(body({ nutrients_per_100: per100(0) })), null);
  assert.equal(
    customFoodIssue(body({ nutrients_per_100: { ...per100(10), sodium_mg: -5 } })),
    'Nutrients must be 0 or more',
  );
  assert.equal(
    customFoodIssue(body({ portions: [{ label: ' ', gram_weight: 30 }] })),
    'Each portion needs a name and grams above 0',
  );
  assert.equal(
    customFoodIssue(body({ portions: [{ label: '1 jar', gram_weight: 0 }] })),
    'Each portion needs a name and grams above 0',
  );
});

test('normalize_old_caches', () => {
  // Shapes a 0.1.x cache or a damaged entry could hold: nothing throws, nothing is undefined.
  assert.deepEqual(normalizeFoods(undefined), []);
  assert.deepEqual(normalizeFoods({ id: 'x' }), []);
  const foods = normalizeFoods([
    null,
    7,
    'rice',
    { name: 'No id' },
    { id: 'old', name: 'Old rice', nutrients_per_100: { kcal: '130' } },
    { id: 'bare' },
  ]);
  assert.deepEqual(
    foods.map((f) => f.id),
    ['old', 'bare'],
  );
  const old = foods[0];
  assert.equal(old.name, 'Old rice');
  assert.equal(old.base_unit, 'gram');
  assert.equal(old.brand, null);
  assert.deepEqual(old.portions, []);
  assert.deepEqual(old.nutrients_per_100, per100(0));
  assert.equal(foods[1].name, 'Unnamed food');
  assert.equal(rowMeta(foods[1]), 'Salo dish · 100 g');
  assert.equal(portionKcal(foods[1]), 0);

  const items = normalizePantryItems([
    { kind: 'custom', food: { id: 'c1', name: 'Jam', source: 'custom', owner_user_id: 'u1' } },
    { kind: 'recipe', food: { id: 'rf1', name: 'Adobo', source: 'recipe' }, recipe_id: 'rec_1' },
    { kind: 'weird', food: { id: 's1', name: 'Milk' } },
    { id: 'bare1', name: 'Bare food', source: 'custom' },
    { kind: 'saved', food: null },
    null,
  ]);
  assert.deepEqual(
    items.map((i) => [i.kind, i.food.id, i.recipe_id]),
    [
      ['custom', 'c1', null],
      ['recipe', 'rf1', 'rec_1'],
      ['saved', 's1', null],
      ['custom', 'bare1', null],
    ],
  );

  const recipes = normalizeRecipes([
    {
      id: 'r1',
      food_id: 'rf1',
      name: 'Adobo',
      servings_count: 4,
      ingredients: [{ ingredient_food_id: 'f1', gram_weight: 200 }, null],
    },
    { name: 'no ids' },
    'junk',
  ]);
  assert.equal(recipes.length, 1);
  const r = recipes[0];
  assert.equal(r.notes, null);
  assert.equal(r.total_cooked_weight_g, 200);
  assert.deepEqual(r.nutrients_per_100, per100(0));
  assert.deepEqual(r.nutrients_per_serving, per100(0));
  assert.equal(r.ingredients.length, 1);
  assert.equal(r.ingredients[0].ingredient_name, 'Unknown food');
  assert.equal(r.ingredients[0].portion_label, '200g');
  assert.deepEqual(normalizeRecipes(null), []);
});

test('row_meta_lines', () => {
  assert.equal(rowMeta(food({ brand: 'Dairy Co', portions: [{ label: '1 cup (240ml)', gram_weight: 240 }] })), 'Dairy Co · 1 cup (240ml)');
  assert.equal(rowMeta(food(), 'saved'), 'Saved · 100 g');
  assert.equal(rowMeta(food({ source: 'custom' }), 'custom'), 'Custom · 100 g');
  assert.equal(rowMeta(food({ source: 'openfoodfacts', base_unit: 'milliliter' })), 'Open Food Facts · 100 ml');
  assert.equal(rowMeta(food({ source: 'usda', brand: '  ' })), 'USDA · 100 g');
});

test('build_recipe_mirrors_server', () => {
  const ids = { id: 'rec_1', food_id: 'rfood_1' };
  const { recipe, food: dish } = buildRecipe(
    ids,
    {
      name: ' Chicken adobo ',
      servings_count: 2,
      total_cooked_weight_g: null,
      notes: null,
      ingredients: [
        { food_id: 'rice', amount: 200, portion_label: '200g', unit: { type: 'gram' } },
        { food_id: 'veg', amount: 100, portion_label: '100g', unit: { type: 'gram' } },
      ],
    },
    [
      { name: 'Rice', per100: per100(130) },
      { name: 'Vegetables', per100: per100(50) },
    ],
    'u1',
  );
  assert.equal(dish.id, 'rfood_1');
  assert.equal(dish.source, 'recipe');
  assert.equal(dish.brand, 'Home Recipe');
  assert.equal(dish.owner_user_id, 'u1');
  assert.equal(dish.name, 'Chicken adobo');
  assert.deepEqual(dish.portions, [{ label: '1 serving (150g)', gram_weight: 150 }]);
  near(dish.nutrients_per_100.kcal, 103.33);
  assert.equal(recipe.id, 'rec_1');
  assert.equal(recipe.food_id, 'rfood_1');
  assert.equal(recipe.total_cooked_weight_g, 300);
  near(recipe.nutrients_per_serving.kcal, 155);
  assert.deepEqual(
    recipe.ingredients.map((i) => [i.ingredient_food_id, i.ingredient_name, i.gram_weight]),
    [
      ['rice', 'Rice', 200],
      ['veg', 'Vegetables', 100],
    ],
  );

  const custom = foodFromBody(
    'cust_1',
    body({ name: ' Ube jam ', brand: ' ', barcode: ' 480 ', portions: [{ label: ' 1 tbsp ', gram_weight: 20 }] }),
    'u1',
  );
  assert.deepEqual(custom, {
    id: 'cust_1',
    source: 'custom',
    barcode: '480',
    name: 'Ube jam',
    brand: null,
    base_unit: 'gram',
    owner_user_id: 'u1',
    nutrients_per_100: per100(250, 2, 55, 3),
    portions: [{ label: '1 tbsp', gram_weight: 20 }],
  });
});

test('ingredient_per100_fills_unknown', () => {
  // Rice 200 g at 130 plus a mystery 100 g at 50, cooked to 300 g: 103.33 kcal per 100 g.
  const recipe: RecipeDto = {
    id: 'rec_1',
    food_id: 'rfood_1',
    name: 'Adobo rice',
    servings_count: 2,
    total_cooked_weight_g: 300,
    notes: null,
    nutrients_per_100: { ...per100(310 / 3, 10 / 3), fiber_g: 1 },
    nutrients_per_serving: per100(155),
    ingredients: [
      { id: 'i1', ingredient_food_id: 'rice', ingredient_name: 'Rice', amount: 200, portion_label: '200g', gram_weight: 200 },
      { id: 'i2', ingredient_food_id: null, ingredient_name: 'Gone', amount: 100, portion_label: '100g', gram_weight: 100 },
    ],
  };
  const known = (id: string) => (id === 'rice' ? per100(130, 5) : null);
  const [rice, gone] = recipeIngredientsPer100(recipe, known);
  assert.deepEqual(rice, per100(130, 5));
  near(gone.kcal, 50);
  near(gone.protein_g, 0); // 10 g total, all of it from the rice
  near(gone.fiber_g, 3); // 3 g total, none known
  // The recipe rebuilt from these is the stored recipe.
  near(recipeNutrition([{ per100: rice, grams: 200 }, { per100: gone, grams: 100 }], 2, 300).per100.kcal, 103.33);
  // Nothing known: every ingredient is the recipe's own per 100.
  const all = recipeIngredientsPer100(recipe, () => null);
  near(all[0].kcal, 103.33);
  near(all[1].kcal, 103.33);
});

test('normalize_drops_duplicates', () => {
  // Keyed lists must never see the same food twice (Svelte throws on duplicate keys).
  assert.deepEqual(
    normalizeFoods([{ id: 'a', name: 'One' }, { id: 'b' }, { id: 'a', name: 'Again' }]).map(
      (f) => [f.id, f.name],
    ),
    [
      ['a', 'One'],
      ['b', 'Unnamed food'],
    ],
  );
  assert.deepEqual(
    normalizePantryItems([
      { kind: 'custom', food: { id: 'c1', source: 'custom' } },
      { kind: 'saved', food: { id: 'c1', source: 'custom' } },
      { kind: 'custom', food: { id: 'c1', source: 'custom' } },
    ]).map((i) => [i.kind, i.food.id]),
    [
      ['custom', 'c1'],
      ['saved', 'c1'],
    ],
  );
  assert.deepEqual(
    normalizeRecipes([
      { id: 'r1', food_id: 'f1', name: 'A' },
      { id: 'r1', food_id: 'f1', name: 'B' },
    ]).map((r) => r.name),
    ['A'],
  );
});

function recipeWith(id: string, foodIds: (string | null)[]): RecipeDto {
  return {
    id,
    food_id: `rfood_${id}`,
    name: `Recipe ${id}`,
    servings_count: 2,
    total_cooked_weight_g: 100 * foodIds.length,
    notes: null,
    nutrients_per_100: per100(100),
    nutrients_per_serving: per100(50 * foodIds.length),
    ingredients: foodIds.map((fid, i) => ({
      id: `${id}_i${i}`,
      ingredient_food_id: fid,
      ingredient_name: `Ingredient ${i}`,
      amount: 100,
      portion_label: '100g',
      gram_weight: 100,
    })),
  };
}

test('detach_deleted_food', () => {
  const uses = recipeWith('a', ['cust_gone', 'rice', 'cust_gone']);
  const other = recipeWith('b', ['rice']);
  const out = detachDeletedFood([uses, other], 'cust_gone');

  assert.deepEqual(
    out[0].ingredients.map((i) => i.ingredient_food_id),
    [null, 'rice', null],
  );
  // Names, grams and the rest stay, as the server's SET NULL keeps them.
  assert.deepEqual(
    out[0].ingredients.map((i) => [i.ingredient_name, i.gram_weight]),
    uses.ingredients.map((i) => [i.ingredient_name, i.gram_weight]),
  );
  assert.equal(out[1], other);
  assert.equal(uses.ingredients[0].ingredient_food_id, 'cust_gone');
  // An edit of the recipe is now held back instead of sending the deleted id.
  const rows = out[0].ingredients.map((i) => ({ food_id: i.ingredient_food_id, grams: i.gram_weight }));
  assert.equal(recipeIssue('Recipe a', 2, rows), 'Remove ingredients whose food was deleted');
  // Nothing uses it: the same list comes back.
  const none = [other];
  assert.equal(detachDeletedFood(none, 'cust_gone'), none);
});

test('stale_own_food_only', () => {
  const listed = new Set(['cust_kept', 'rfood_kept']);
  const mine = (id: string, source: FoodDto['source']) => food({ id, source, owner_user_id: 'u1' });
  assert.equal(isStaleOwnFood(mine('cust_gone', 'custom'), 'u1', listed), true);
  assert.equal(isStaleOwnFood(mine('rfood_gone', 'recipe'), 'u1', listed), true);
  assert.equal(isStaleOwnFood(mine('cust_kept', 'custom'), 'u1', listed), false);
  assert.equal(isStaleOwnFood(mine('rfood_kept', 'recipe'), 'u1', listed), false);
  // Shared and other people's foods are never this list's to judge.
  assert.equal(isStaleOwnFood(food({ id: 'seed_rice' }), 'u1', listed), false);
  assert.equal(isStaleOwnFood(food({ id: 'off_1', source: 'openfoodfacts' }), 'u1', listed), false);
  assert.equal(isStaleOwnFood(mine('cust_theirs', 'custom'), 'u2', listed), false);
  assert.equal(isStaleOwnFood(mine('cust_gone', 'custom'), null, listed), false);
});
