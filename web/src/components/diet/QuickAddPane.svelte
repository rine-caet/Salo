<script lang="ts">
  // The logger's Quick add mode: calories (and macros if known) without a food.
  import { MEAL_LABELS } from '../../lib/diet';
  import { diet } from '../../lib/stores/diet.svelte';
  import { salo } from '../../lib/state.svelte';
  import type { MealSlot } from '../../lib/types';
  import Segmented from '../ui/Segmented.svelte';

  let {
    date,
    meal = $bindable(),
    onDone,
  }: { date: string; meal: MealSlot; onDone: () => void } = $props();

  const uid = $props.id();
  const MEALS = Object.entries(MEAL_LABELS).map(([value, label]) => ({ value, label }));
  const MACROS = [
    { key: 'protein_g', label: 'Protein (g)' },
    { key: 'carbs_g', label: 'Carbs (g)' },
    { key: 'fat_g', label: 'Fat (g)' },
  ] as const;

  let name = $state('');
  let kcal = $state<number | null>(null);
  let macros = $state<Record<'protein_g' | 'carbs_g' | 'fat_g', number | null>>({
    protein_g: null,
    carbs_g: null,
    fat_g: null,
  });
  let submitting = $state(false);

  /** An empty macro is 0; anything typed must be a number of 0 or more. */
  function macro(v: number | null | undefined): number {
    return v === null || v === undefined ? 0 : v;
  }

  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (submitting) return;
    if (!(typeof kcal === 'number' && Number.isFinite(kcal) && kcal > 0)) {
      salo.toast('Enter calories above 0');
      return;
    }
    const p = macro(macros.protein_g);
    const c = macro(macros.carbs_g);
    const f = macro(macros.fat_g);
    if (![p, c, f].every((v) => Number.isFinite(v) && v >= 0)) {
      salo.toast('Enter macros of 0 or more');
      return;
    }
    submitting = true;
    const label = name.trim() || null;
    diet.quickAdd({ date, meal, label, kcal, protein_g: p, carbs_g: c, fat_g: f });
    salo.toast(label ? `Logged ${label}` : `Logged ${Math.round(kcal).toLocaleString()} kcal`);
    onDone();
  }
</script>

<form class="pane" onsubmit={submit} novalidate>
  <div class="field">
    <span class="salo-label">Meal</span>
    <Segmented options={MEALS} value={meal} onChange={(v) => (meal = v as MealSlot)} ariaLabel="Meal" />
  </div>

  <div class="field">
    <label class="salo-label" for="{uid}-name">Name (optional)</label>
    <input
      id="{uid}-name"
      class="salo-input"
      maxlength="120"
      placeholder="Takeout lunch"
      bind:value={name}
    />
  </div>

  <div class="field">
    <label class="salo-label" for="{uid}-kcal">Calories (kcal)</label>
    <input
      id="{uid}-kcal"
      class="salo-input tabular number"
      type="number"
      inputmode="decimal"
      min="0"
      step="any"
      bind:value={kcal}
    />
  </div>

  <div class="macros">
    {#each MACROS as m (m.key)}
      <div class="field">
        <label class="salo-label" for="{uid}-{m.key}">{m.label}</label>
        <input
          id="{uid}-{m.key}"
          class="salo-input tabular number"
          type="number"
          inputmode="decimal"
          min="0"
          step="any"
          bind:value={macros[m.key]}
        />
      </div>
    {/each}
  </div>

  <button type="submit" class="salo-btn-primary submit" disabled={submitting}>
    Add to {MEAL_LABELS[meal]}
  </button>
</form>

<style>
  .pane {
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

  .macros {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }

  .number {
    min-height: 44px;
    -moz-appearance: textfield;
    appearance: textfield;
  }

  .number::-webkit-inner-spin-button,
  .number::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  .salo-input {
    min-height: 44px;
  }

  .submit {
    width: 100%;
    min-height: 44px;
  }
</style>
