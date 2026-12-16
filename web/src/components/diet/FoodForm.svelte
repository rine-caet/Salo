<script lang="ts">
  // Create a food, edit one of the user's own, or edit a shared one (which saves a copy).
  // Mounted per opening, so it starts from the food it was given.
  import { onMount, untrack } from 'svelte';
  import { api } from '../../lib/api';
  import { parseNutritionText } from '../../lib/nutritionParser';
  import { customFoodIssue, isOwnedFood } from '../../lib/pantry';
  import { pantry, readFailure } from '../../lib/stores/pantry.svelte';
  import { salo } from '../../lib/state.svelte';
  import type { BaseUnit, FoodDto, NutrientsPer100 } from '../../lib/types';
  import type { CustomFoodBody } from '../../lib/types/diet';
  import Icon from '../ui/Icon.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import Segmented from '../ui/Segmented.svelte';

  let {
    food = null,
    barcode = null,
    focusUrl = false,
    onSaved,
    onDeleted,
  }: {
    /** null: a new food. */
    food?: FoodDto | null;
    /** A new food's barcode (from a scan nothing was found for). */
    barcode?: string | null;
    focusUrl?: boolean;
    onSaved: (food: FoodDto) => void;
    onDeleted: () => void;
  } = $props();

  type Key = keyof NutrientsPer100;
  const uid = $props.id();
  const MAX_PORTIONS = 4;
  const BASE_UNITS = [
    { value: 'gram', label: 'g' },
    { value: 'milliliter', label: 'ml' },
  ];
  const FIELDS: { key: Key; label: string }[] = [
    { key: 'kcal', label: 'Calories (kcal)' },
    { key: 'protein_g', label: 'Protein (g)' },
    { key: 'carbs_g', label: 'Carbs (g)' },
    { key: 'fat_g', label: 'Fat (g)' },
    { key: 'fiber_g', label: 'Fiber (g)' },
    { key: 'sugar_g', label: 'Sugar (g)' },
    { key: 'sodium_mg', label: 'Sodium (mg)' },
  ];

  const start = untrack(() => food);
  const owned = start !== null && isOwnedFood(start, salo.user?.id ?? null);
  /** A copy never takes the shared food's barcode, so the field shows only for one's own. */
  const startCode = untrack(() => (start ? (owned ? start.barcode : null) : barcode)) ?? '';

  const round2 = (v: number) => Math.round(v * 100) / 100;

  let name = $state(start?.name ?? '');
  let brand = $state(start?.brand ?? '');
  let baseUnit = $state<BaseUnit>(start?.base_unit ?? 'gram');
  let code = $state(startCode);
  let n = $state<Record<Key, number | null>>({
    kcal: start ? round2(start.nutrients_per_100.kcal) : null,
    protein_g: start ? round2(start.nutrients_per_100.protein_g) : null,
    carbs_g: start ? round2(start.nutrients_per_100.carbs_g) : null,
    fat_g: start ? round2(start.nutrients_per_100.fat_g) : null,
    fiber_g: start ? round2(start.nutrients_per_100.fiber_g) : null,
    sugar_g: start ? round2(start.nutrients_per_100.sugar_g) : null,
    sodium_mg: start ? round2(start.nutrients_per_100.sodium_mg) : null,
  });
  let nextKey = 0;
  let portions = $state<{ key: number; label: string; grams: number | null }[]>(
    (start?.portions ?? []).map((p) => ({ key: nextKey++, label: p.label, grams: round2(p.gram_weight) })),
  );

  let url = $state('');
  let urlEl = $state<HTMLInputElement | null>(null);
  let importing = $state(false);
  let pasteOpen = $state(false);
  let pasteText = $state('');
  let perServing = $state(true);
  let submitting = $state(false);

  const unitWord = $derived(baseUnit === 'milliliter' ? 'ml' : 'g');

  onMount(() => {
    if (focusUrl) urlEl?.focus();
  });

  function setNutrients(values: Partial<Record<Key, number>>) {
    for (const f of FIELDS) {
      const v = values[f.key];
      if (v !== undefined && Number.isFinite(v)) n[f.key] = round2(v);
    }
  }

  /** The first portion becomes the given serving (one is added if there is none). */
  function setServing(label: string, grams: number) {
    if (!(grams > 0)) return;
    if (portions.length === 0) portions.push({ key: nextKey++, label, grams: round2(grams) });
    else portions[0] = { ...portions[0], label, grams: round2(grams) };
  }

  async function importUrl() {
    const link = url.trim();
    if (!link) {
      salo.toast('Paste a link first');
      return;
    }
    importing = true;
    try {
      const found = await api.importFoodUrl(link);
      name = found.name;
      brand = found.brand ?? '';
      baseUnit = 'gram';
      setNutrients(found.nutrients_per_100);
      setServing(found.serving_label, found.serving_grams);
      salo.toast('Imported. Check the values and save');
    } catch (err) {
      salo.toast(readFailure(err, 'Importing'));
    } finally {
      importing = false;
    }
  }

  function fillFromLabel() {
    const parsed = parseNutritionText(pasteText);
    const firstGrams = portions[0]?.grams;
    const grams = parsed.serving_grams ?? (firstGrams && firstGrams > 0 ? firstGrams : 100);
    if (parsed.serving_grams) setServing(`1 serving (${parsed.serving_grams}${unitWord})`, parsed.serving_grams);
    const factor = perServing ? 100 / grams : 1;
    const scaled: Partial<Record<Key, number>> = {};
    // Scaled label values keep one decimal, sodium none, as the 0.1.x picker did.
    for (const f of FIELDS) {
      const v = parsed[f.key];
      if (v === undefined) continue;
      scaled[f.key] = f.key === 'sodium_mg' ? Math.round(v * factor) : Math.round(v * factor * 10) / 10;
    }
    if (Object.keys(scaled).length === 0) {
      salo.toast('No nutrition values found in that text');
      return;
    }
    setNutrients(scaled);
    pasteText = '';
    pasteOpen = false;
    salo.toast('Filled from the label');
  }

  function value(v: number | null | undefined, empty: number): number {
    return v === null || v === undefined ? empty : v;
  }

  function bodyNow(): CustomFoodBody {
    return {
      name: name.trim(),
      brand: brand.trim() || null,
      barcode: code.trim() || null,
      base_unit: baseUnit,
      nutrients_per_100: {
        // Calories must be given; the other values are 0 when left empty.
        kcal: value(n.kcal, Number.NaN),
        protein_g: value(n.protein_g, 0),
        carbs_g: value(n.carbs_g, 0),
        fat_g: value(n.fat_g, 0),
        fiber_g: value(n.fiber_g, 0),
        sugar_g: value(n.sugar_g, 0),
        sodium_mg: value(n.sodium_mg, 0),
      },
      portions: portions.map((p) => ({ label: p.label.trim(), gram_weight: value(p.grams, Number.NaN) })),
    };
  }

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (submitting) return;
    const body = bodyNow();
    const issue = customFoodIssue(body);
    if (issue) {
      salo.toast(issue);
      return;
    }
    submitting = true;
    let saved: FoodDto;
    if (!start) {
      saved = pantry.createFood(body);
    } else if (owned) {
      pantry.updateFood(start.id, body);
      saved = pantry.findFood(start.id) ?? start;
    } else {
      saved = pantry.editSharedFood(start, body);
    }
    salo.toast(`Saved ${saved.name}`);
    onSaved(saved);
  }

  function remove() {
    if (!start || !owned) return;
    pantry.deleteFood(start);
    onDeleted();
  }
</script>

<form class="form" onsubmit={save} novalidate>
  {#if start && !owned}
    <p class="hint">Saves your own copy. The original stays as it is.</p>
  {/if}

  <div class="field">
    <label class="salo-label" for="{uid}-url">Import from a link</label>
    <div class="inline">
      <input
        id="{uid}-url"
        class="salo-input"
        type="url"
        inputmode="url"
        autocomplete="off"
        placeholder="https://"
        bind:this={urlEl}
        bind:value={url}
      />
      <button type="button" class="salo-btn-secondary pill" disabled={importing} onclick={importUrl}>
        {importing ? 'Importing…' : 'Import'}
      </button>
    </div>
  </div>

  {#if pasteOpen}
    <div class="field">
      <label class="salo-label" for="{uid}-paste">Paste label text</label>
      <textarea
        id="{uid}-paste"
        class="salo-input"
        rows="3"
        placeholder="Calories 420, Protein 28g, Carbs 35g, Fat 18g, Serving (350g)"
        bind:value={pasteText}
      ></textarea>
      <div class="inline">
        <label class="check" for="{uid}-per-serving">
          <input id="{uid}-per-serving" type="checkbox" bind:checked={perServing} />
          Values are per serving
        </label>
        <button type="button" class="salo-btn-secondary pill" onclick={fillFromLabel}>Fill in</button>
      </div>
    </div>
  {:else}
    <button type="button" class="salo-btn-secondary pill start" onclick={() => (pasteOpen = true)}>
      Paste label text
    </button>
  {/if}

  <div class="field">
    <label class="salo-label" for="{uid}-name">Name</label>
    <input id="{uid}-name" class="salo-input" maxlength="120" bind:value={name} />
  </div>

  <div class="field">
    <label class="salo-label" for="{uid}-brand">Brand (optional)</label>
    <input id="{uid}-brand" class="salo-input" maxlength="120" bind:value={brand} />
  </div>

  <div class="field">
    <span class="salo-label">Measured in</span>
    <Segmented
      options={BASE_UNITS}
      value={baseUnit}
      onChange={(v) => (baseUnit = v as BaseUnit)}
      ariaLabel="Measured in"
    />
  </div>

  {#if startCode}
    <div class="field">
      <label class="salo-label" for="{uid}-code">Barcode</label>
      <input id="{uid}-code" class="salo-input tabular" inputmode="numeric" bind:value={code} />
    </div>
  {/if}

  <section>
    <SectionHeading title="Per 100 {unitWord}" />
    <div class="grid">
      {#each FIELDS as f (f.key)}
        <div class="field">
          <label class="salo-label" for="{uid}-{f.key}">{f.label}</label>
          <input
            id="{uid}-{f.key}"
            class="salo-input tabular number"
            type="number"
            inputmode="decimal"
            min="0"
            step="any"
            bind:value={n[f.key]}
          />
        </div>
      {/each}
    </div>
  </section>

  <section>
    <SectionHeading title="Portions" count={portions.length} />
    {#each portions as p, i (p.key)}
      <div class="portion">
        <div class="field grow">
          <label class="salo-label" for="{uid}-pl-{p.key}">Portion</label>
          <input
            id="{uid}-pl-{p.key}"
            class="salo-input"
            maxlength="60"
            placeholder="1 cup"
            bind:value={p.label}
          />
        </div>
        <div class="field grams">
          <label class="salo-label" for="{uid}-pg-{p.key}">{unitWord === 'ml' ? 'Millilitres' : 'Grams'}</label>
          <input
            id="{uid}-pg-{p.key}"
            class="salo-input tabular number"
            type="number"
            inputmode="decimal"
            min="0"
            step="any"
            bind:value={p.grams}
          />
        </div>
        <button
          type="button"
          class="icon-btn"
          aria-label="Remove portion {p.label || i + 1}"
          onclick={() => portions.splice(i, 1)}
        >
          <Icon name="close" size={16} />
        </button>
      </div>
    {/each}
    {#if portions.length < MAX_PORTIONS}
      <button
        type="button"
        class="salo-btn-secondary pill start"
        onclick={() => portions.push({ key: nextKey++, label: '', grams: null })}
      >
        <Icon name="plus" size={16} />
        Add portion
      </button>
    {/if}
  </section>

  {#if owned}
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

  .hint {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .inline {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .inline .salo-input {
    flex: 1;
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

  .pill {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 44px;
    padding: 0 16px;
    white-space: nowrap;
  }

  .start {
    align-self: flex-start;
  }

  .check {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 44px;
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
    cursor: pointer;
  }

  .check input {
    width: 18px;
    height: 18px;
    accent-color: var(--sage);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .portion {
    display: flex;
    align-items: flex-end;
    gap: 8px;
    margin-bottom: 10px;
  }

  .grow {
    flex: 1;
  }

  .grams {
    width: 92px;
    flex-shrink: 0;
  }

  .icon-btn {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .icon-btn:active {
    transform: scale(0.97);
  }

  .icon-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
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
