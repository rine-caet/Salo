<script lang="ts">
  // Create or edit a recipe: name, servings, cooked weight, notes and ingredients in grams, with
  // a live per-serving preview. Mounted per opening, so it starts from the recipe it was given.
  import { onMount, untrack } from 'svelte';
  import {
    filterPantry,
    recipeIngredientsPer100,
    recipeIssue,
    recipeNutrition,
    rowMeta,
  } from '../../lib/pantry';
  import { pantry } from '../../lib/stores/pantry.svelte';
  import { salo } from '../../lib/state.svelte';
  import type { FoodDto, NutrientsPer100, RecipeDto } from '../../lib/types';
  import type { RecipeBody } from '../../lib/types/diet';
  import Icon from '../ui/Icon.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';

  let {
    recipe = null,
    onSaved,
    onDeleted,
  }: {
    /** null: a new recipe. */
    recipe?: RecipeDto | null;
    onSaved: (food: FoodDto) => void;
    onDeleted: () => void;
  } = $props();

  interface Row {
    key: number;
    food_id: string | null;
    name: string;
    grams: number | null;
    per100: NutrientsPer100;
  }

  const uid = $props.id();
  const round1 = (v: number) => Math.round(v * 10) / 10;
  const start = untrack(() => recipe);

  /** Ingredient foods not on this device are previewed from the recipe's own totals. */
  const per100Of = (r: RecipeDto) =>
    recipeIngredientsPer100(r, (id) => pantry.findFood(id)?.nutrients_per_100 ?? null);

  // A stored ingredient's row key is its index in the recipe.
  let nextKey = 0;
  const startRows: Row[] = start
    ? (() => {
        const per100 = per100Of(start);
        return start.ingredients.map((ing, i) => ({
          key: nextKey++,
          food_id: ing.ingredient_food_id,
          name: pantry.findFood(ing.ingredient_food_id)?.name ?? ing.ingredient_name,
          grams: round1(ing.gram_weight),
          per100: per100[i],
        }));
      })()
    : [];
  const startRaw = startRows.reduce((sum, r) => sum + (r.grams ?? 0), 0);

  let name = $state(start?.name ?? '');
  let servings = $state<number | null>(start ? start.servings_count : 4);
  /** Empty means "the ingredients' raw weight", which is also how the server stored it. */
  let cooked = $state<number | null>(
    start && Math.abs(start.total_cooked_weight_g - startRaw) > 0.5
      ? round1(start.total_cooked_weight_g)
      : null,
  );
  let notes = $state(start?.notes ?? '');
  let rows = $state<Row[]>(startRows);
  let editing = $state<number | null>(null);
  let submitting = $state(false);

  let ingQuery = $state('');
  let ingGrams = $state<number | null>(100);
  let catalog = $state.raw<FoodDto[]>([]);
  let searching = $state(false);

  const iq = $derived(ingQuery.trim());
  const candidates = $derived.by(() => {
    if (!iq) return [];
    const own = start?.food_id;
    const seen = new Set<string>();
    return [...filterPantry(pantry.items, iq).map((i) => i.food), ...catalog]
      .filter((f) => {
        if (f.id === own || seen.has(f.id)) return false;
        seen.add(f.id);
        return true;
      })
      .slice(0, 8);
  });

  const num = (v: number | null | undefined) => (v === null || v === undefined ? Number.NaN : v);
  const rawGrams = $derived(rows.reduce((sum, r) => sum + (num(r.grams) > 0 ? num(r.grams) : 0), 0));
  const preview = $derived(
    rows.length > 0
      ? recipeNutrition(
          rows.map((r) => ({ per100: r.per100, grams: num(r.grams) })),
          num(servings),
          num(cooked) > 0 ? num(cooked) : null,
        )
      : null,
  );

  // Ingredient foods that are only in this device's search cache replace the estimates.
  onMount(() => {
    if (!start) return;
    const recipeNow = start;
    void (async () => {
      const unknown = recipeNow.ingredients.filter(
        (ing) => ing.ingredient_food_id !== null && pantry.findFood(ing.ingredient_food_id) === null,
      );
      if (unknown.length === 0) return;
      const found = await Promise.all(
        unknown.map((ing) => pantry.cachedFood(ing.ingredient_food_id as string, ing.ingredient_name)),
      );
      const foods = found.filter((f): f is FoodDto => f !== null);
      if (foods.length === 0) return;
      pantry.remember(foods);
      const per100 = per100Of(recipeNow);
      for (const row of rows) {
        if (row.key < recipeNow.ingredients.length) row.per100 = per100[row.key];
      }
    })();
  });

  $effect(() => {
    const term = iq;
    if (!term) {
      catalog = [];
      searching = false;
      return;
    }
    searching = true;
    let live = true;
    const timer = setTimeout(async () => {
      const found = await pantry.searchCatalog(term);
      if (!live) return;
      catalog = found;
      searching = false;
    }, 220);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  });

  function add(food: FoodDto) {
    const grams = num(ingGrams);
    if (!(grams > 0)) {
      salo.toast('Enter grams above 0');
      return;
    }
    // The store finds the food again when it saves the recipe.
    pantry.remember([food]);
    rows.push({ key: nextKey++, food_id: food.id, name: food.name, grams, per100: food.nutrients_per_100 });
    ingQuery = '';
  }

  function removeRow(key: number) {
    rows = rows.filter((r) => r.key !== key);
    editing = null;
  }

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (submitting) return;
    const issue = recipeIssue(
      name,
      num(servings),
      rows.map((r) => ({ food_id: r.food_id, grams: num(r.grams) })),
    );
    if (issue) {
      salo.toast(issue);
      return;
    }
    if (cooked !== null && cooked !== undefined && !(num(cooked) > 0)) {
      salo.toast('Cooked weight must be above 0');
      return;
    }
    submitting = true;
    const body: RecipeBody = {
      name: name.trim(),
      servings_count: num(servings),
      total_cooked_weight_g: num(cooked) > 0 ? num(cooked) : null,
      notes: notes.trim() || null,
      ingredients: rows.map((r) => ({
        food_id: r.food_id as string,
        amount: num(r.grams),
        portion_label: `${num(r.grams)}g`,
        unit: { type: 'gram' },
      })),
    };
    let foodId: string;
    if (start) {
      pantry.updateRecipe(start, body);
      foodId = start.food_id;
    } else {
      foodId = pantry.createRecipe(body).food_id;
    }
    salo.toast(`Saved ${body.name}`);
    // The store has just listed the recipe's food; without it there is nothing to log.
    const food = pantry.findFood(foodId);
    if (food) onSaved(food);
    else onDeleted();
  }

  function remove() {
    if (!start) return;
    pantry.deleteRecipe(start);
    onDeleted();
  }
</script>

<form class="form" onsubmit={save} novalidate>
  <div class="field">
    <label class="salo-label" for="{uid}-name">Name</label>
    <input id="{uid}-name" class="salo-input" maxlength="120" bind:value={name} />
  </div>

  <div class="pair">
    <div class="field">
      <label class="salo-label" for="{uid}-servings">Servings</label>
      <input
        id="{uid}-servings"
        class="salo-input tabular number"
        type="number"
        inputmode="decimal"
        min="0"
        step="any"
        bind:value={servings}
      />
    </div>
    <div class="field">
      <label class="salo-label" for="{uid}-cooked">Cooked weight (g)</label>
      <input
        id="{uid}-cooked"
        class="salo-input tabular number"
        type="number"
        inputmode="decimal"
        min="0"
        step="any"
        placeholder={rawGrams > 0 ? `${Math.round(rawGrams)} g` : 'Optional'}
        bind:value={cooked}
      />
    </div>
  </div>

  <div class="field">
    <label class="salo-label" for="{uid}-notes">Notes (optional)</label>
    <textarea id="{uid}-notes" class="salo-input" rows="2" maxlength="2000" bind:value={notes}></textarea>
  </div>

  <section>
    <SectionHeading title="Ingredients" count={rows.length} />
    {#if rows.length > 0}
      <ul class="rows">
        {#each rows as r (r.key)}
          <li>
            <button
              type="button"
              class="row"
              aria-expanded={editing === r.key}
              onclick={() => (editing = editing === r.key ? null : r.key)}
            >
              <span class="text">
                <span class="name">{r.name}</span>
                {#if r.food_id === null}
                  <span class="gone">Food deleted — remove to save</span>
                {/if}
              </span>
              <span class="grams-col tabular">{Number.isFinite(num(r.grams)) ? round1(num(r.grams)) : '–'} g</span>
            </button>
            {#if editing === r.key}
              <div class="row-edit">
                <label class="salo-label" for="{uid}-g-{r.key}">Grams</label>
                <input
                  id="{uid}-g-{r.key}"
                  class="salo-input tabular number"
                  type="number"
                  inputmode="decimal"
                  min="0"
                  step="any"
                  bind:value={r.grams}
                />
                <button type="button" class="remove" onclick={() => removeRow(r.key)}>Remove</button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted">No ingredients yet.</p>
    {/if}
  </section>

  <div class="add">
    <div class="field grow">
      <label class="salo-label" for="{uid}-q">Add an ingredient</label>
      <div class="search">
        <span class="search-icon"><Icon name="search" size={18} /></span>
        <input
          id="{uid}-q"
          class="salo-input"
          type="search"
          autocomplete="off"
          placeholder="Search foods"
          bind:value={ingQuery}
        />
      </div>
    </div>
    <div class="field grams">
      <label class="salo-label" for="{uid}-ing-g">Grams</label>
      <input
        id="{uid}-ing-g"
        class="salo-input tabular number"
        type="number"
        inputmode="decimal"
        min="0"
        step="any"
        bind:value={ingGrams}
      />
    </div>
  </div>

  {#if iq}
    {#if candidates.length > 0}
      <ul class="rows">
        {#each candidates as f (f.id)}
          <li>
            <button type="button" class="row" onclick={() => add(f)}>
              <span class="text">
                <span class="name">{f.name}</span>
                <span class="meta">{rowMeta(f)}</span>
              </span>
              <span class="grams-col add-col tabular">
                <Icon name="plus" size={14} />{Number.isFinite(num(ingGrams)) ? num(ingGrams) : '–'} g
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {:else if searching}
      <p class="muted">Searching…</p>
    {:else}
      <p class="muted">No matches</p>
    {/if}
  {/if}

  {#if preview}
    <p class="preview tabular">
      <span class="per">Per serving · {Math.round(preview.servingGrams)} g</span>
      <strong>{Math.round(preview.perServing.kcal)} kcal</strong> · {Math.round(
        preview.perServing.protein_g,
      )}g P · {Math.round(preview.perServing.carbs_g)}g C · {Math.round(preview.perServing.fat_g)}g F
    </p>
  {/if}

  {#if start}
    <button type="button" class="delete" onclick={remove}>Delete</button>
  {/if}
  <button type="submit" class="salo-btn-primary save" disabled={submitting}>Save</button>
</form>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .pair {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .salo-input {
    min-height: 44px;
  }

  textarea.salo-input {
    resize: vertical;
  }

  .number {
    -moz-appearance: textfield;
    appearance: textfield;
  }

  .number::-webkit-inner-spin-button,
  .number::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows li + li {
    border-top: 1px solid var(--hair-strong);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 52px;
    padding: 8px 2px;
    border: none;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: opacity var(--ease-snappy);
  }

  .row:active {
    opacity: 0.72;
  }

  .row:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
    border-radius: var(--r-well);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14.5px;
    font-weight: 700;
    color: var(--cream);
  }

  .meta {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .gone {
    font-size: 12.5px;
    font-weight: 700;
    color: var(--terra-ink);
  }

  .grams-col {
    flex-shrink: 0;
    font-size: 14.5px;
    font-weight: 800;
    color: var(--cream);
  }

  .add-col {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    color: var(--sage-ink);
  }

  .row-edit {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 2px 10px;
  }

  .row-edit .salo-input {
    width: 96px;
  }

  .remove {
    min-height: 44px;
    margin-left: auto;
    padding: 0 4px;
    border: none;
    background: transparent;
    color: var(--terra-ink);
    font: inherit;
    font-size: 13.5px;
    font-weight: 800;
    text-decoration: underline;
    text-underline-offset: 4px;
    cursor: pointer;
  }

  .remove:focus-visible {
    outline: 2px solid var(--terra-ink);
    outline-offset: 2px;
    border-radius: 6px;
  }

  .add {
    display: flex;
    align-items: flex-end;
    gap: 8px;
  }

  .grow {
    flex: 1;
  }

  .grams {
    width: 92px;
    flex-shrink: 0;
  }

  .search {
    position: relative;
  }

  .search-icon {
    position: absolute;
    top: 50%;
    left: 12px;
    display: grid;
    color: var(--muted);
    transform: translateY(-50%);
    pointer-events: none;
  }

  .search .salo-input {
    padding-left: 38px;
  }

  .muted {
    margin: 0;
    font-size: 14px;
    color: var(--muted);
  }

  .preview {
    margin: 0;
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
    text-align: center;
  }

  .per {
    display: block;
    margin-bottom: 2px;
  }

  .preview strong {
    color: var(--cream);
  }

  /* Terracotta ghost pill: the form's only destructive action. */
  .delete {
    align-self: flex-start;
    min-height: 44px;
    padding: 0 18px;
    border: 1px solid color-mix(in srgb, var(--terra) 45%, transparent);
    border-radius: 999px;
    background: transparent;
    color: var(--terra-ink);
    font: inherit;
    font-size: 13.5px;
    font-weight: 800;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .delete:active {
    transform: scale(0.97);
  }

  .delete:focus-visible {
    outline: 2px solid var(--terra-ink);
    outline-offset: 2px;
  }

  .save {
    width: 100%;
    min-height: 44px;
  }
</style>
