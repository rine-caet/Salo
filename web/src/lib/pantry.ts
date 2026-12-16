// Pure pantry logic: search, default portions, recipe nutrition (as salo-core computes it),
// client ids, form checks, the optimistic rows the store adds, and the cache normalisers that
// keep 0.1.x or damaged caches from breaking the logger. No DOM. Grams come from `diet.ts`, the
// one scaling path; nothing here uses the `units.ts` pair.

import { gramsFor } from './diet.ts';
import type { FoodDto, FoodPortion, NutrientsPer100, RecipeDto, RecipeIngredientDto } from './types';
import type { CustomFoodBody, PantryItemDto, PantryKind, RecipeBody } from './types/diet';

const NUTRIENT_KEYS = [
  'kcal',
  'protein_g',
  'carbs_g',
  'fat_g',
  'fiber_g',
  'sugar_g',
  'sodium_mg',
] as const satisfies readonly (keyof NutrientsPer100)[];

function zeros(): NutrientsPer100 {
  return { kcal: 0, protein_g: 0, carbs_g: 0, fat_g: 0, fiber_g: 0, sugar_g: 0, sodium_mg: 0 };
}

function scaled(n: NutrientsPer100, factor: number): NutrientsPer100 {
  const out = zeros();
  for (const k of NUTRIENT_KEYS) out[k] = n[k] * factor;
  return out;
}

function fold(text: string): string {
  return text.normalize('NFC').toLocaleLowerCase();
}

/** Items whose name or brand contains the query, case-insensitively; order kept. */
export function filterPantry(items: PantryItemDto[], q: string): PantryItemDto[] {
  const needle = fold(q.trim());
  if (!needle) return items;
  return items.filter(
    (i) => fold(i.food.name).includes(needle) || fold(i.food.brand ?? '').includes(needle),
  );
}

/** The portion a row describes and the logger starts from: the food's first, else 100 g/ml. */
export function defaultPortion(food: FoodDto): FoodPortion {
  return (
    food.portions[0] ?? {
      label: food.base_unit === 'milliliter' ? '100 ml' : '100 g',
      gram_weight: 100,
    }
  );
}

/** Calories in the default portion, rounded. */
export function portionKcal(food: FoodDto): number {
  return Math.round((food.nutrients_per_100.kcal * defaultPortion(food).gram_weight) / 100);
}

const KIND_LABELS: Record<PantryKind, string> = {
  custom: 'Custom',
  saved: 'Saved',
  recipe: 'Recipe',
};

const SOURCE_LABELS: Record<string, string> = {
  seed: 'Salo dish',
  custom: 'Custom',
  recipe: 'Recipe',
  openfoodfacts: 'Open Food Facts',
  usda: 'USDA',
};

/** A row's muted line: brand, else what kind of food it is, then the default portion. */
export function rowMeta(food: FoodDto, kind?: PantryKind): string {
  const who =
    food.brand?.trim() ||
    (kind ? KIND_LABELS[kind] : (SOURCE_LABELS[food.source] ?? food.source));
  return `${who} · ${defaultPortion(food).label}`;
}

/**
 * Per 100 g, per serving and serving size of a recipe, as salo-core `calculate_recipe_per_100`
 * and the recipe routes compute them: the cooked weight defaults to the raw ingredient grams.
 */
export function recipeNutrition(
  ings: { per100: NutrientsPer100; grams: number }[],
  servings: number,
  cookedWeightG: number | null,
): { per100: NutrientsPer100; perServing: NutrientsPer100; servingGrams: number; cookedGrams: number } {
  const total = zeros();
  let raw = 0;
  for (const ing of ings) {
    const g = Number.isFinite(ing.grams) && ing.grams > 0 ? ing.grams : 0;
    raw += g;
    for (const k of NUTRIENT_KEYS) total[k] += (ing.per100[k] * g) / 100;
  }
  const cookedGrams = cookedWeightG !== null && cookedWeightG > 0 ? cookedWeightG : raw;
  const per100 = cookedGrams > 0 ? scaled(total, 100 / cookedGrams) : zeros();
  const servingGrams = servings > 0 ? cookedGrams / servings : cookedGrams;
  return { per100, perServing: scaled(per100, servingGrams / 100), servingGrams, cookedGrams };
}

/**
 * Per 100 g of each ingredient of a stored recipe: the food's own when it is known on this
 * device, else a share, by grams, of what the known ones leave of the recipe's total. So an
 * edit can be previewed (and saved optimistically) without every ingredient food at hand.
 */
export function recipeIngredientsPer100(
  recipe: RecipeDto,
  known: (foodId: string) => NutrientsPer100 | null,
): NutrientsPer100[] {
  const per = recipe.ingredients.map((ing) =>
    ing.ingredient_food_id ? known(ing.ingredient_food_id) : null,
  );
  const rest = scaled(recipe.nutrients_per_100, recipe.total_cooked_weight_g / 100);
  let unknownGrams = 0;
  recipe.ingredients.forEach((ing, i) => {
    const p = per[i];
    if (!p) {
      unknownGrams += ing.gram_weight;
      return;
    }
    for (const k of NUTRIENT_KEYS) rest[k] -= (p[k] * ing.gram_weight) / 100;
  });
  for (const k of NUTRIENT_KEYS) rest[k] = Math.max(0, rest[k]);
  const share = unknownGrams > 0 ? scaled(rest, 100 / unknownGrams) : zeros();
  return per.map((p) => p ?? { ...share });
}

/** A client-made id the server accepts: the prefix and the uuid without its dashes. */
export function newClientId(prefix: 'cust_' | 'rec_' | 'rfood_', uuid: string): string {
  return prefix + uuid.replace(/-/g, '');
}

function isNonNegative(v: number): boolean {
  return Number.isFinite(v) && v >= 0;
}

/** Why a custom food cannot be saved, or null. The server rejects the same cases. */
export function customFoodIssue(b: CustomFoodBody): string | null {
  if (!b.name.trim()) return 'Name the food';
  if (!isNonNegative(b.nutrients_per_100.kcal)) return 'Calories must be 0 or more';
  if (!NUTRIENT_KEYS.every((k) => isNonNegative(b.nutrients_per_100[k]))) {
    return 'Nutrients must be 0 or more';
  }
  if (b.portions.some((p) => !p.label.trim() || !(Number.isFinite(p.gram_weight) && p.gram_weight > 0))) {
    return 'Each portion needs a name and grams above 0';
  }
  return null;
}

/** Why a recipe cannot be saved, or null. */
export function recipeIssue(
  name: string,
  servings: number,
  ings: { food_id: string | null; grams: number }[],
): string | null {
  if (!name.trim()) return 'Name the recipe';
  if (!(Number.isFinite(servings) && servings > 0)) return 'Servings must be above 0';
  if (ings.length === 0) return 'Add at least one ingredient';
  if (ings.some((i) => i.food_id === null)) return 'Remove ingredients whose food was deleted';
  if (ings.some((i) => !(Number.isFinite(i.grams) && i.grams > 0))) {
    return 'Each ingredient needs grams above 0';
  }
  return null;
}

/** The user's own food or recipe, which they edit in place; anything else is edited as a copy. */
export function isOwnedFood(food: FoodDto, userId: string | null): boolean {
  return (
    userId !== null &&
    food.owner_user_id === userId &&
    (food.source === 'custom' || food.source === 'recipe')
  );
}

function clean(text: string | null): string | null {
  const t = text?.trim() ?? '';
  return t ? t : null;
}

/** The food a `create_custom_food` (or `update_custom_food`) leaves on the server. */
export function foodFromBody(id: string, body: CustomFoodBody, userId: string | null): FoodDto {
  return {
    id,
    source: 'custom',
    barcode: clean(body.barcode),
    name: body.name.trim(),
    brand: clean(body.brand),
    base_unit: body.base_unit,
    owner_user_id: userId,
    nutrients_per_100: { ...body.nutrients_per_100 },
    portions: body.portions.map((p) => ({ label: p.label.trim(), gram_weight: p.gram_weight })),
  };
}

/** The label the recipe routes give a recipe's one serving portion. */
export function recipePortionLabel(servingGrams: number): string {
  return `1 serving (${Math.round(servingGrams)}g)`;
}

/**
 * The recipe and its backing food that a `create_recipe` / `update_recipe` leaves on the server.
 * `ingredients` gives the name and per 100 g of each body ingredient, in order.
 */
export function buildRecipe(
  ids: { id: string; food_id: string },
  body: RecipeBody,
  ingredients: { name: string; per100: NutrientsPer100 }[],
  userId: string | null,
): { recipe: RecipeDto; food: FoodDto } {
  const grams = body.ingredients.map((i) => gramsFor(i.amount, i.unit));
  const n = recipeNutrition(
    ingredients.map((ing, i) => ({ per100: ing.per100, grams: grams[i] ?? 0 })),
    body.servings_count,
    body.total_cooked_weight_g,
  );
  const name = body.name.trim();
  const food: FoodDto = {
    id: ids.food_id,
    source: 'recipe',
    barcode: null,
    name,
    brand: 'Home Recipe',
    base_unit: 'gram',
    owner_user_id: userId,
    nutrients_per_100: n.per100,
    portions: [{ label: recipePortionLabel(n.servingGrams), gram_weight: n.servingGrams }],
  };
  const recipe: RecipeDto = {
    id: ids.id,
    food_id: ids.food_id,
    name,
    servings_count: body.servings_count,
    total_cooked_weight_g: n.cookedGrams,
    notes: body.notes,
    nutrients_per_100: n.per100,
    nutrients_per_serving: n.perServing,
    ingredients: body.ingredients.map((ing, i) => ({
      id: `${ids.id}_i${i}`,
      ingredient_food_id: ing.food_id,
      ingredient_name: ingredients[i]?.name ?? 'Unknown food',
      amount: ing.amount,
      portion_label: ing.portion_label.trim(),
      gram_weight: grams[i],
    })),
  };
  return { recipe, food };
}

/** Custom foods, then recipes, then saved foods, each by name (the server's order). */
export function sortPantry(items: PantryItemDto[]): PantryItemDto[] {
  const rank: Record<PantryKind, number> = { custom: 0, recipe: 1, saved: 2 };
  return items
    .map((item, i) => ({ item, i, name: fold(item.food.name) }))
    .sort(
      (a, b) =>
        rank[a.item.kind] - rank[b.item.kind] ||
        (a.name < b.name ? -1 : a.name > b.name ? 1 : a.i - b.i),
    )
    .map((x) => x.item);
}

// --- Cache normalisers -------------------------------------------------------------------

type Raw = Record<string, unknown>;

function isRecord(v: unknown): v is Raw {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function num(v: unknown, fallback = 0): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

function str(v: unknown): string | null {
  return typeof v === 'string' && v.trim() ? v : null;
}

function nutrients(v: unknown): NutrientsPer100 {
  const r = isRecord(v) ? v : {};
  const out = zeros();
  for (const k of NUTRIENT_KEYS) out[k] = Math.max(0, num(r[k]));
  return out;
}

/** A cached food in any older or damaged shape as a full `FoodDto`, or null without an id. */
export function normalizeFood(raw: unknown): FoodDto | null {
  if (!isRecord(raw)) return null;
  const id = str(raw.id);
  if (!id) return null;
  const portions = Array.isArray(raw.portions)
    ? raw.portions.flatMap((p): FoodPortion[] => {
        if (!isRecord(p)) return [];
        const label = str(p.label);
        const grams = num(p.gram_weight);
        return label && grams > 0 ? [{ label, gram_weight: grams }] : [];
      })
    : [];
  return {
    id,
    source: str(raw.source) ?? 'seed',
    barcode: str(raw.barcode),
    name: str(raw.name) ?? 'Unnamed food',
    brand: str(raw.brand),
    base_unit: raw.base_unit === 'milliliter' ? 'milliliter' : 'gram',
    owner_user_id: str(raw.owner_user_id),
    nutrients_per_100: nutrients(raw.nutrients_per_100),
    portions,
  };
}

/** The first of each key, in order. */
function uniqueBy<T>(list: T[], key: (item: T) => string): T[] {
  const seen = new Set<string>();
  return list.filter((item) => {
    const k = key(item);
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
}

/** Cached or fetched foods as full `FoodDto`s, each id once. */
export function normalizeFoods(raw: unknown): FoodDto[] {
  if (!Array.isArray(raw)) return [];
  return uniqueBy(
    raw.flatMap((f) => normalizeFood(f) ?? []),
    (f) => f.id,
  );
}

const KINDS: readonly PantryKind[] = ['custom', 'saved', 'recipe'];

/** Cached pantry items; a bare food (an older shape) becomes an item of its source's kind. */
export function normalizePantryItems(raw: unknown): PantryItemDto[] {
  if (!Array.isArray(raw)) return [];
  const items = raw.flatMap((r): PantryItemDto[] => {
    if (!isRecord(r)) return [];
    const wrapped = isRecord(r.food);
    const food = normalizeFood(wrapped ? r.food : 'food' in r ? null : r);
    if (!food) return [];
    const recipeId = wrapped ? str(r.recipe_id) : null;
    const kind: PantryKind =
      wrapped && KINDS.includes(r.kind as PantryKind)
        ? (r.kind as PantryKind)
        : recipeId || food.source === 'recipe'
          ? 'recipe'
          : food.source === 'custom'
            ? 'custom'
            : 'saved';
    return [{ kind, food, recipe_id: kind === 'recipe' ? recipeId : null }];
  });
  return uniqueBy(items, (i) => `${i.kind}:${i.food.id}`);
}

/** Cached recipes (including the 0.1.x `salo_cached_recipes` list) as full `RecipeDto`s. */
export function normalizeRecipes(raw: unknown): RecipeDto[] {
  if (!Array.isArray(raw)) return [];
  const recipes = raw.flatMap((r): RecipeDto[] => {
    if (!isRecord(r)) return [];
    const id = str(r.id);
    const foodId = str(r.food_id);
    if (!id || !foodId) return [];
    const ingredients = (Array.isArray(r.ingredients) ? r.ingredients : []).flatMap(
      (ing, i): RecipeIngredientDto[] => {
        if (!isRecord(ing)) return [];
        const grams = Math.max(0, num(ing.gram_weight, num(ing.amount)));
        return [
          {
            id: str(ing.id) ?? `${id}_i${i}`,
            ingredient_food_id: str(ing.ingredient_food_id),
            ingredient_name: str(ing.ingredient_name) ?? 'Unknown food',
            amount: num(ing.amount, grams),
            portion_label: str(ing.portion_label) ?? `${Math.round(grams * 10) / 10}g`,
            gram_weight: grams,
          },
        ];
      },
    );
    const raw_grams = ingredients.reduce((sum, ing) => sum + ing.gram_weight, 0);
    const cooked = num(r.total_cooked_weight_g);
    const servings = num(r.servings_count);
    return [
      {
        id,
        food_id: foodId,
        name: str(r.name) ?? 'Unnamed recipe',
        servings_count: servings > 0 ? servings : 1,
        total_cooked_weight_g: cooked > 0 ? cooked : raw_grams,
        notes: str(r.notes),
        nutrients_per_100: nutrients(r.nutrients_per_100),
        nutrients_per_serving: nutrients(r.nutrients_per_serving),
        ingredients,
      },
    ];
  });
  return uniqueBy(recipes, (r) => r.id);
}

/**
 * The server's ON DELETE SET NULL: ingredients made from the deleted food lose its id and keep
 * the rest. Untouched recipes, and the list itself when none changed, come back as they were.
 */
export function detachDeletedFood(recipes: RecipeDto[], foodId: string): RecipeDto[] {
  let changed = false;
  const next = recipes.map((r) => {
    if (!r.ingredients.some((i) => i.ingredient_food_id === foodId)) return r;
    changed = true;
    return {
      ...r,
      ingredients: r.ingredients.map((i) =>
        i.ingredient_food_id === foodId ? { ...i, ingredient_food_id: null } : i,
      ),
    };
  });
  return changed ? next : recipes;
}

/** A food of this user's own that the server's pantry list (which holds them all) left out. */
export function isStaleOwnFood(food: FoodDto, userId: string | null, listed: Set<string>): boolean {
  return isOwnedFood(food, userId) && !listed.has(food.id);
}
