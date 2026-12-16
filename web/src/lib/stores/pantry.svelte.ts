// The pantry store: the user's custom foods, recipes and saved foods, and their recent foods.
// Every write changes the local lists first, then queues its sync op with ids made here, so a
// food or recipe created offline can be logged at once; deletes wait out the Undo window.

import { api, ApiError } from '../api';
import { dietApi } from '../api/diet';
import { dropCachedFoods } from '../foodCache';
import { cacheFoods, getKvCache, getQueueCount, saveKvCache, searchCachedFoods } from '../offline';
import { loadServerCopy } from '../outbox';
import {
  buildRecipe,
  detachDeletedFood,
  foodFromBody,
  isStaleOwnFood,
  newClientId,
  normalizeFood,
  normalizeFoods,
  normalizePantryItems,
  normalizeRecipes,
  recipeIngredientsPer100,
  sortPantry,
} from '../pantry';
import { salo } from '../state.svelte';
import type { FoodDto, NutrientsPer100, RecipeDto } from '../types';
import type { CustomFoodBody, PantryItemDto, RecipeBody } from '../types/diet';
import { diet } from './diet.svelte';
import { undoQueue } from './undo';

const PANTRY_KEY = 'pantry_cache';
const RECIPES_KEY = 'recipes_cache';
const RECENT_KEY = 'recent_cache';
/** Where 0.1.x's recipes page kept its list. */
const LEGACY_RECIPES_KEY = 'salo_cached_recipes';
const NO_NUTRIENTS: NutrientsPer100 = {
  kcal: 0,
  protein_g: 0,
  carbs_g: 0,
  fat_g: 0,
  fiber_g: 0,
  sugar_g: 0,
  sodium_mg: 0,
};

/** The toast for a failed server-only read: the server's message, or that it needs a connection. */
export function readFailure(err: unknown, what: string): string {
  return err instanceof ApiError ? err.message : `${what} requires server connection`;
}

function bodyOf(food: FoodDto): CustomFoodBody {
  return {
    name: food.name,
    brand: food.brand,
    barcode: food.barcode,
    base_unit: food.base_unit,
    nutrients_per_100: food.nutrients_per_100,
    portions: food.portions,
  };
}

function legacyRecipes(): RecipeDto[] {
  try {
    const raw = typeof localStorage === 'undefined' ? null : localStorage.getItem(LEGACY_RECIPES_KEY);
    return raw ? normalizeRecipes(JSON.parse(raw)) : [];
  } catch {
    return [];
  }
}

/** `current` wins; cached entries it lacks are kept (a write that beat the cache read is newer). */
function mergeBy<T>(cached: T[], current: T[], key: (item: T) => string): T[] {
  const have = new Set(current.map(key));
  return [...current, ...cached.filter((item) => !have.has(key(item)))];
}

export class PantryStore {
  items = $state.raw<PantryItemDto[]>([]);
  recipes = $state.raw<RecipeDto[]>([]);
  recent = $state.raw<FoodDto[]>([]);

  /** Food ids whose delete is waiting out its Undo window: kept out of every list. */
  #hidden = new Set<string>();
  /** Food ids deleted this session: kept out of search answers that crossed the delete's sync. */
  #deleted = new Set<string>();
  #restored = false;
  /** Counts local writes, so a server answer that crossed one is dropped. */
  #edits = 0;
  #loading: Promise<void> | null = null;

  private get userId(): string | null {
    return salo.user?.id ?? null;
  }

  /** Cached lists first (once), then the server's, but only while no change waits to sync. */
  load(): Promise<void> {
    if (!this.#loading) {
      const loading: Promise<void> = this.#load().finally(() => {
        // A reset may have started another load since.
        if (this.#loading === loading) this.#loading = null;
      });
      this.#loading = loading;
    }
    return this.#loading;
  }

  async #load() {
    // Everything read after sign-out or an account switch belongs to the old account: dropped.
    const live = salo.captureSession();
    if (!this.#restored) {
      this.#restored = true;
      await this.#restore(live);
      if (!live()) return;
    }
    // A change made or queued while the requests were out is newer than their answer.
    await loadServerCopy({
      fetch: () => Promise.allSettled([dietApi.getPantry(), api.listRecipes(), api.recentFoods()]),
      live,
      edits: () => this.#edits,
      queued: () => getQueueCount(),
      apply: (answers) => {
        if (live()) this.#applyServerCopy(...answers);
      },
    });
  }

  #applyServerCopy(
    items: PromiseSettledResult<unknown>,
    recipes: PromiseSettledResult<unknown>,
    recent: PromiseSettledResult<unknown>,
  ) {
    const foods: FoodDto[] = [];
    if (items.status === 'fulfilled') {
      const listed = normalizePantryItems(items.value);
      this.#setItems(this.#visibleItems(listed));
      foods.push(...this.items.map((i) => i.food));
      this.#forgetStaleOwnFoods(new Set(listed.map((i) => i.food.id)));
    }
    if (recipes.status === 'fulfilled') {
      this.#setRecipes(this.#visibleRecipes(normalizeRecipes(recipes.value)));
      try {
        localStorage.removeItem(LEGACY_RECIPES_KEY);
      } catch {
        // no storage
      }
    }
    if (recent.status === 'fulfilled') {
      this.#setRecent(normalizeFoods(recent.value).filter((f) => !this.#hidden.has(f.id)));
      foods.push(...this.recent);
    }
    this.remember(foods);
  }

  async #restore(live: () => boolean) {
    try {
      const [items, recipes, recent] = await Promise.all([
        getKvCache<unknown>(PANTRY_KEY),
        getKvCache<unknown>(RECIPES_KEY),
        getKvCache<unknown>(RECENT_KEY),
      ]);
      if (!live()) return;
      if (items !== undefined) {
        const merged = mergeBy(normalizePantryItems(items), this.items, (i) => `${i.kind}:${i.food.id}`);
        this.#setItems(sortPantry(this.#visibleItems(merged)));
      }
      const cachedRecipes = recipes !== undefined ? normalizeRecipes(recipes) : legacyRecipes();
      this.#setRecipes(this.#visibleRecipes(mergeBy(cachedRecipes, this.recipes, (r) => r.id)));
      if (recent !== undefined) {
        const merged = mergeBy(normalizeFoods(recent), this.recent, (f) => f.id);
        this.#setRecent(merged.filter((f) => !this.#hidden.has(f.id)));
      }
    } catch {
      // no offline copy
    }
  }

  /**
   * The server lists every food of the user's own, so an own food it left out was deleted (here
   * or on another device): it leaves the offline search cache. Foods made since stay.
   */
  #forgetStaleOwnFoods(listed: Set<string>) {
    const userId = this.userId;
    void dropCachedFoods(
      [],
      (f) => isStaleOwnFood(f, userId, listed) && !this.items.some((i) => i.food.id === f.id),
    ).catch(() => {});
  }

  /** Leaves out foods being deleted or deleted this session. */
  #present(foods: FoodDto[]): FoodDto[] {
    return foods.filter((f) => !this.#hidden.has(f.id) && !this.#deleted.has(f.id));
  }

  #visibleItems(items: PantryItemDto[]): PantryItemDto[] {
    return items.filter((i) => !this.#hidden.has(i.food.id));
  }

  #visibleRecipes(recipes: RecipeDto[]): RecipeDto[] {
    return recipes.filter((r) => !this.#hidden.has(r.food_id));
  }

  #setItems(next: PantryItemDto[]) {
    this.items = next;
    this.#edits += 1;
    void saveKvCache(PANTRY_KEY, next).catch(() => {});
  }

  #setRecipes(next: RecipeDto[]) {
    this.recipes = next;
    this.#edits += 1;
    void saveKvCache(RECIPES_KEY, next).catch(() => {});
  }

  #setRecent(next: FoodDto[]) {
    this.recent = next;
    this.#edits += 1;
    void saveKvCache(RECENT_KEY, next).catch(() => {});
  }

  /**
   * Forgets the signed-in user's lists (sign-out or another account; see `onUserReset`). The
   * device copies go with the kv_cache wipe that follows; `#edits` moves on, so an answer still
   * on its way is dropped, and the next `load` restores afresh.
   */
  reset() {
    this.items = [];
    this.recipes = [];
    this.recent = [];
    this.#hidden.clear();
    this.#deleted.clear();
    this.#restored = false;
    this.#loading = null;
    this.#edits += 1;
  }

  /** Keeps foods findable offline: in the search cache and in the Diet tab's food index. */
  remember(foods: FoodDto[]) {
    if (foods.length === 0) return;
    void cacheFoods(foods).catch(() => {});
    diet.rememberFoods(foods);
  }

  /** A food known on this device: pantry, recent foods, then the Diet tab's index. */
  findFood(id: string | null): FoodDto | null {
    if (!id) return null;
    return (
      this.items.find((i) => i.food.id === id)?.food ??
      this.recent.find((f) => f.id === id) ??
      diet.findFood(id)
    );
  }

  /** Moves a just-logged food to the front of Recent. */
  noteLogged(food: FoodDto) {
    this.#setRecent([food, ...this.recent.filter((f) => f.id !== food.id)].slice(0, 20));
  }

  isSaved(foodId: string): boolean {
    return this.items.some((i) => i.kind === 'saved' && i.food.id === foodId);
  }

  save(food: FoodDto) {
    if (this.isSaved(food.id)) return;
    this.#setItems(sortPantry([...this.items, { kind: 'saved', food, recipe_id: null }]));
    this.remember([food]);
    void salo.commitMutation('save_pantry_item', { food_id: food.id });
  }

  unsave(foodId: string) {
    if (!this.isSaved(foodId)) return;
    this.#setItems(this.items.filter((i) => !(i.kind === 'saved' && i.food.id === foodId)));
    void salo.commitMutation('unsave_pantry_item', { food_id: foodId });
  }

  createFood(body: CustomFoodBody): FoodDto {
    const id = newClientId('cust_', crypto.randomUUID());
    const food = foodFromBody(id, body, this.userId);
    this.#setItems(sortPantry([...this.items, { kind: 'custom', food, recipe_id: null }]));
    this.remember([food]);
    void salo.commitMutation('create_custom_food', { id, ...bodyOf(food) });
    return food;
  }

  updateFood(id: string, body: CustomFoodBody) {
    const food = foodFromBody(id, body, this.userId);
    this.#replaceFood(food, 'custom');
    this.remember([food]);
    void salo.commitMutation('update_custom_food', { id, ...bodyOf(food) });
  }

  /** Saves the user's own copy of a shared food; the shared food is never changed. */
  editSharedFood(src: FoodDto, body: CustomFoodBody): FoodDto {
    const newId = newClientId('cust_', crypto.randomUUID());
    // Barcodes are unique, so the copy never takes the original's (`copy_food` drops it too).
    const barcode = body.barcode?.trim() === src.barcode ? null : body.barcode;
    const food = foodFromBody(newId, { ...body, barcode }, this.userId);
    this.#setItems(sortPantry([...this.items, { kind: 'custom', food, recipe_id: null }]));
    this.remember([food]);
    // Queued back to back, in this order, before anything can log the copy.
    void salo.commitMutation('copy_food', { id: src.id, new_id: newId });
    void salo.commitMutation('update_custom_food', { id: newId, ...bodyOf(food) });
    if (this.isSaved(src.id)) this.unsave(src.id);
    return food;
  }

  /** Hides the food now; the delete queues when the Undo window closes. Logged rows keep it. */
  deleteFood(food: FoodDto) {
    this.#deleteLater(food.id, food.name, () => {
      void salo.commitMutation('delete_custom_food', { id: food.id });
    });
  }

  createRecipe(body: RecipeBody): RecipeDto {
    // Both ids are made once and travel in the queued op, so a retry replays the same recipe.
    const ids = {
      id: newClientId('rec_', crypto.randomUUID()),
      food_id: newClientId('rfood_', crypto.randomUUID()),
    };
    const { recipe, food } = buildRecipe(ids, body, this.#ingredients(body, null), this.userId);
    this.#setRecipes([...this.recipes, recipe]);
    this.#setItems(sortPantry([...this.items, { kind: 'recipe', food, recipe_id: recipe.id }]));
    this.remember([food]);
    void salo.commitMutation('create_recipe', { id: ids.id, food_id: ids.food_id, ...body });
    return recipe;
  }

  updateRecipe(recipe: RecipeDto, body: RecipeBody) {
    const ids = { id: recipe.id, food_id: recipe.food_id };
    const { recipe: next, food } = buildRecipe(ids, body, this.#ingredients(body, recipe), this.userId);
    this.#setRecipes(
      this.recipes.some((r) => r.id === recipe.id)
        ? this.recipes.map((r) => (r.id === recipe.id ? next : r))
        : [...this.recipes, next],
    );
    this.#replaceFood(food, 'recipe', recipe.id);
    this.remember([food]);
    void salo.commitMutation('update_recipe', { id: recipe.id, ...body });
  }

  /** Hides the recipe and its food now; the delete queues when the Undo window closes. */
  deleteRecipe(recipe: RecipeDto) {
    this.#deleteLater(recipe.food_id, recipe.name, () => {
      void salo.commitMutation('delete_recipe', { id: recipe.id });
    });
  }

  /** Name and per 100 g of each body ingredient: its food's when known, else from `recipe`. */
  #ingredients(body: RecipeBody, recipe: RecipeDto | null): { name: string; per100: NutrientsPer100 }[] {
    const known = (id: string) => this.findFood(id)?.nutrients_per_100 ?? null;
    const stored = new Map<string, { name: string; per100: NutrientsPer100 }>();
    if (recipe) {
      const per100 = recipeIngredientsPer100(recipe, known);
      recipe.ingredients.forEach((ing, i) => {
        if (ing.ingredient_food_id) {
          stored.set(ing.ingredient_food_id, { name: ing.ingredient_name, per100: per100[i] });
        }
      });
    }
    return body.ingredients.map((ing) => {
      const food = this.findFood(ing.food_id);
      if (food) return { name: food.name, per100: food.nutrients_per_100 };
      return stored.get(ing.food_id) ?? { name: 'Unknown food', per100: NO_NUTRIENTS };
    });
  }

  /** Puts the new version of an owned food wherever it is listed (adding it to the pantry). */
  #replaceFood(food: FoodDto, kind: 'custom' | 'recipe', recipeId: string | null = null) {
    const listed = this.items.some((i) => i.food.id === food.id);
    this.#setItems(
      listed
        ? this.items.map((i) => (i.food.id === food.id ? { ...i, food } : i))
        : sortPantry([...this.items, { kind, food, recipe_id: recipeId }]),
    );
    if (this.recent.some((f) => f.id === food.id)) {
      this.#setRecent(this.recent.map((f) => (f.id === food.id ? food : f)));
    }
  }

  #deleteLater(foodId: string, name: string, commit: () => void) {
    const removed = {
      items: this.items.filter((i) => i.food.id === foodId),
      recipes: this.recipes.filter((r) => r.food_id === foodId),
      recentAt: this.recent.findIndex((f) => f.id === foodId),
      recent: this.recent.find((f) => f.id === foodId) ?? null,
    };
    this.#hidden.add(foodId);
    this.#setItems(this.items.filter((i) => i.food.id !== foodId));
    if (removed.recipes.length > 0) this.#setRecipes(this.recipes.filter((r) => r.food_id !== foodId));
    if (removed.recent) this.#setRecent(this.recent.filter((f) => f.id !== foodId));

    const undo = undoQueue.schedule(
      () => {
        this.#hidden.delete(foodId);
        this.#deleted.add(foodId);
        // As the server's SET NULL does: recipes keep the ingredient, without the deleted food.
        const detached = detachDeletedFood(this.recipes, foodId);
        if (detached !== this.recipes) this.#setRecipes(detached);
        void dropCachedFoods([foodId]).catch(() => {});
        commit();
      },
      () => {
        this.#hidden.delete(foodId);
        const back = removed.items.filter(
          (r) => !this.items.some((i) => i.kind === r.kind && i.food.id === foodId),
        );
        if (back.length > 0) this.#setItems(sortPantry([...this.items, ...back]));
        const backRecipes = removed.recipes.filter((r) => !this.recipes.some((x) => x.id === r.id));
        if (backRecipes.length > 0) this.#setRecipes([...this.recipes, ...backRecipes]);
        if (removed.recent && !this.recent.some((f) => f.id === foodId)) {
          const next = [...this.recent];
          next.splice(Math.min(removed.recentAt, next.length), 0, removed.recent);
          this.#setRecent(next);
        }
      },
    );
    salo.toast(`Deleted ${name}`, { undo });
  }

  // --- Server-only reads, normalised and cached for offline search ----------------------------

  /** Salo's own catalog (built-in dishes, cached products, own foods); offline, this device's cache. */
  async searchCatalog(q: string): Promise<FoodDto[]> {
    const live = salo.captureSession();
    try {
      const found = this.#present(normalizeFoods(await api.searchFoods(q, false)));
      if (live()) void cacheFoods(found).catch(() => {});
      return found;
    } catch {
      return this.#present(normalizeFoods(await searchCachedFoods(q).catch(() => [])));
    }
  }

  /** Open Food Facts and USDA through the server. Throws when that fails. */
  async searchOnline(q: string): Promise<FoodDto[]> {
    const live = salo.captureSession();
    const found = normalizeFoods(await api.searchOnlineFoods(q));
    if (live()) void cacheFoods(found).catch(() => {});
    return found;
  }

  /** The product for a barcode through the server. Throws when that fails. */
  async lookupBarcode(code: string): Promise<FoodDto> {
    const live = salo.captureSession();
    const food = normalizeFood(await api.lookupBarcode(code));
    if (!food) throw new Error('Unreadable product');
    if (live()) await cacheFoods([food]).catch(() => {});
    return food;
  }

  /** A food in this device's search cache, found by name and matched by id. */
  async cachedFood(id: string, name: string): Promise<FoodDto | null> {
    const found = this.#present(normalizeFoods(await searchCachedFoods(name).catch(() => [])));
    return found.find((f) => f.id === id) ?? null;
  }

  /** A food with exactly this barcode in this device's cache. */
  async cachedBarcode(code: string): Promise<FoodDto | null> {
    const found = this.#present(normalizeFoods(await searchCachedFoods(code).catch(() => [])));
    return found.find((f) => f.barcode === code) ?? null;
  }
}

export const pantry = new PantryStore();
salo.onUserReset(() => pantry.reset());
salo.onRefused(() => pantry.load());
