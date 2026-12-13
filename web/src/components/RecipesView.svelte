<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import { salo } from '../lib/state.svelte';
  import type { FoodDto, MealSlot, RecipeDto } from '../lib/types';
  import ModalSheet from './ModalSheet.svelte';

  let recipes = $state<RecipeDto[]>([]);
  let builderOpen = $state(false);
  let logModalRecipe = $state<RecipeDto | null>(null);
  let logMeal = $state<MealSlot>('lunch');
  let logServings = $state(1);

  // Recipe builder draft state
  let name = $state('');
  let servingsCount = $state(4);
  let cookedWeightG = $state<number | ''>('');
  let notes = $state('');
  let ingQuery = $state('');
  let ingCandidates = $state<FoodDto[]>([]);
  let ingGrams = $state(250);
  let draftIngredients = $state<Array<{ food: FoodDto; grams: number }>>([]);

  onMount(() => void loadRecipes());

  $effect(() => {
    if (salo.refreshVersion > 0) {
      void loadRecipes();
    }
  });

  async function loadRecipes() {
    try {
      recipes = await api.listRecipes();
      localStorage.setItem('salo_cached_recipes', JSON.stringify(recipes));
    } catch {
      const raw = localStorage.getItem('salo_cached_recipes');
      if (raw) recipes = JSON.parse(raw) as RecipeDto[];
    }
  }

  async function openBuilder() {
    builderOpen = true;
    try {
      ingCandidates = await api.searchFoods(ingQuery, false);
    } catch {
      ingCandidates = [];
    }
  }

  async function searchIngs() {
    try {
      ingCandidates = await api.searchFoods(ingQuery, true);
    } catch {
      // ignore offline
    }
  }

  function addIngredient(food: FoodDto) {
    draftIngredients.push({ food, grams: Math.max(1, ingGrams) });
  }

  const draftTotals = $derived.by(() => {
    let kcal = 0;
    let protein = 0;
    let carbs = 0;
    let fat = 0;
    let rawWeight = 0;
    for (const item of draftIngredients) {
      const s = item.grams / 100;
      rawWeight += item.grams;
      kcal += item.food.nutrients_per_100.kcal * s;
      protein += item.food.nutrients_per_100.protein_g * s;
      carbs += item.food.nutrients_per_100.carbs_g * s;
      fat += item.food.nutrients_per_100.fat_g * s;
    }
    const serv = Math.max(0.5, servingsCount);
    return {
      rawWeight,
      perServingKcal: Math.round(kcal / serv),
      perServingP: (protein / serv).toFixed(1),
      perServingC: (carbs / serv).toFixed(1),
      perServingF: (fat / serv).toFixed(1),
    };
  });

  async function saveRecipe() {
    if (!name.trim() || draftIngredients.length === 0) {
      salo.toast('Enter a recipe name and at least 1 ingredient');
      return;
    }
    try {
      await api.createRecipe({
        name: name.trim(),
        servings_count: Math.max(0.5, servingsCount),
        total_cooked_weight_g:
          cookedWeightG === '' ? null : Math.max(1, Number(cookedWeightG)),
        notes: notes.trim() || null,
        ingredients: draftIngredients.map((item) => ({
          food_id: item.food.id,
          amount: item.grams,
          portion_label: `${item.grams}g`,
          unit: { type: 'gram' },
        })),
      });
      name = '';
      notes = '';
      cookedWeightG = '';
      draftIngredients = [];
      builderOpen = false;
      await loadRecipes();
      await salo.warmFoodCache();
      salo.toast('Recipe saved — now searchable in Diary');
    } catch (err) {
      salo.toast(err instanceof Error ? err.message : 'Failed to save recipe');
    }
  }

  async function logRecipeServing() {
    if (!logModalRecipe) return;
    const servingG = logModalRecipe.total_cooked_weight_g / logModalRecipe.servings_count;
    try {
      await api.createDiaryEntry({
        client_uuid: crypto.randomUUID(),
        logged_date: salo.activeDate,
        meal_slot: logMeal,
        food_id: logModalRecipe.food_id,
        portion_label: `1 serving (${Math.round(servingG)}g)`,
        amount: Math.max(0.1, logServings),
        unit: { type: 'portion', gram_weight: servingG },
      });
      await salo.loadDiary(salo.activeDate);
      salo.toast(`Logged ${logModalRecipe.name}`);
    } catch (err) {
      salo.toast(err instanceof Error ? err.message : 'Failed to log recipe');
    }
    logModalRecipe = null;
  }

  async function deleteRecipe(id: string) {
    try {
      await api.deleteRecipe(id);
      await loadRecipes();
      salo.toast('Recipe deleted');
    } catch {
      salo.toast('Deleting requires server connection');
    }
  }
</script>

<div class="salo-card">
  <div class="mb-3 flex items-center justify-between">
    <h2 class="text-base font-bold">My Home-Cooked Recipes</h2>
    <button type="button" class="salo-btn-secondary py-1.5 text-xs" onclick={openBuilder}>
      + New Recipe
    </button>
  </div>

  {#if recipes.length === 0}
    <div class="py-4 text-center text-xs text-[var(--text-dim)]">
      No saved recipes yet. Build your own Sinigang, Adobo, or Gyudon pot to log by serving or grams.
    </div>
  {:else}
    <div class="space-y-2.5">
      {#each recipes as r (r.id)}
        <div class="flex items-center justify-between gap-3 rounded-xl border border-[var(--border)] bg-[var(--bg-card-2)] p-3">
          <div class="min-w-0 flex-1">
            <div class="truncate text-sm font-bold">{r.name}</div>
            <div class="text-xs text-[var(--text-muted)]">
              {r.servings_count} servings · {Math.round(r.nutrients_per_serving.kcal)} kcal/serv
            </div>
          </div>
          <div class="flex shrink-0 gap-1.5">
            <button
              type="button"
              class="salo-btn-secondary py-1.5 text-xs"
              onclick={() => {
                logModalRecipe = r;
                logServings = 1;
              }}
            >
              + Log
            </button>
            <button
              type="button"
              class="salo-btn-secondary px-2.5 py-1.5 text-xs text-[var(--rose)]"
              onclick={() => deleteRecipe(r.id)}
              title="Delete recipe"
            >
              &times;
            </button>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</div>

<ModalSheet open={builderOpen} title="Create Home-Cooked Recipe" onClose={() => (builderOpen = false)}>
  <div class="space-y-3">
    <input class="salo-input" bind:value={name} placeholder="Dish name (e.g. Pork Sinigang, Gyudon)" />
    <div class="grid grid-cols-2 gap-2">
      <div>
        <label class="mb-1 block text-[11px] text-[var(--text-dim)]" for="rb-serv">Servings</label>
        <input id="rb-serv" type="number" min="0.5" step="0.5" class="salo-input" bind:value={servingsCount} />
      </div>
      <div>
        <label class="mb-1 block text-[11px] text-[var(--text-dim)]" for="rb-wt">
          Cooked Pot Weight (g)
        </label>
        <input
          id="rb-wt"
          type="number"
          min="1"
          class="salo-input"
          bind:value={cookedWeightG}
          placeholder={`Auto (${Math.round(draftTotals.rawWeight)}g)`}
        />
      </div>
    </div>

    <div class="border-t border-[var(--border)] pt-2">
      <div class="mb-1.5 text-xs font-semibold text-[var(--text-muted)]">Add Raw Ingredients</div>
      <div class="flex gap-2">
        <input
          class="salo-input min-w-0 flex-1"
          bind:value={ingQuery}
          oninput={searchIngs}
          placeholder="Search ingredient..."
        />
        <input
          type="number"
          min="1"
          class="salo-input w-20 shrink-0"
          bind:value={ingGrams}
          placeholder="g"
        />
      </div>
      <div class="mt-2 max-h-32 space-y-1 overflow-y-auto">
        {#each ingCandidates.slice(0, 8) as cand (cand.id)}
          <button
            type="button"
            onclick={() => addIngredient(cand)}
            class="flex w-full items-center justify-between rounded-lg border border-[var(--border)] bg-[var(--bg-card)] px-2.5 py-1.5 text-left text-xs"
          >
            <span class="truncate pr-2 font-medium">{cand.name}</span>
            <span class="shrink-0 font-bold text-[var(--accent)]">+ {ingGrams}g</span>
          </button>
        {/each}
      </div>
    </div>

    {#if draftIngredients.length > 0}
      <div class="space-y-1">
        {#each draftIngredients as item, idx}
          <div class="flex items-center justify-between text-xs">
            <span>{item.food.name} ({item.grams}g)</span>
            <button
              type="button"
              class="text-[var(--rose)]"
              onclick={() => (draftIngredients = draftIngredients.filter((_, i) => i !== idx))}
            >
              Remove
            </button>
          </div>
        {/each}
      </div>
      <div class="rounded-xl bg-[var(--bg-card-2)] p-2.5 text-xs text-[var(--text-muted)]">
        <strong>Per Serving:</strong> {draftTotals.perServingKcal} kcal · P {draftTotals.perServingP}g · C {draftTotals.perServingC}g · F {draftTotals.perServingF}g
      </div>
    {/if}

    <button type="button" class="salo-btn-primary w-full" onclick={saveRecipe}>Save Recipe</button>
  </div>
</ModalSheet>

<ModalSheet
  open={logModalRecipe !== null}
  title={logModalRecipe?.name ?? 'Log Recipe'}
  onClose={() => (logModalRecipe = null)}
>
  {#if logModalRecipe}
    <div class="space-y-3">
      <select class="salo-select" bind:value={logMeal}>
        <option value="breakfast">Breakfast</option>
        <option value="lunch">Lunch</option>
        <option value="dinner">Dinner</option>
        <option value="snack">Snacks</option>
      </select>
      <div>
        <label class="mb-1 block text-xs text-[var(--text-dim)]" for="rl-serv">Servings</label>
        <input id="rl-serv" type="number" step="0.25" min="0.25" class="salo-input" bind:value={logServings} />
      </div>
      <button type="button" class="salo-btn-primary w-full" onclick={logRecipeServing}>Add to Diary</button>
    </div>
  {/if}
</ModalSheet>
