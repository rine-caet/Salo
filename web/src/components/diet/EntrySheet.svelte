<script lang="ts">
  // Edit one logged row: meal, amount and unit (food rows), and calories and macros. Mounted
  // per row, so the form starts from that row.
  import { untrack } from 'svelte';
  import {
    applyEntryPatch,
    buildEntryPatch,
    initialEntryForm,
    MEAL_LABELS,
  } from '../../lib/diet';
  import { diet } from '../../lib/stores/diet.svelte';
  import { salo } from '../../lib/state.svelte';
  import type { MealSlot } from '../../lib/types';
  import type { DietEntry, EntryForm, Macros } from '../../lib/types/diet';
  import ModalSheet from '../ModalSheet.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import PortionPicker from './PortionPicker.svelte';

  let { entry, onClose }: { entry: DietEntry; onClose: () => void } = $props();

  const uid = $props.id();
  const MEALS = Object.entries(MEAL_LABELS).map(([value, label]) => ({ value, label }));
  const MACRO_FIELDS: { key: keyof Macros; label: string }[] = [
    { key: 'kcal', label: 'Calories (kcal)' },
    { key: 'protein_g', label: 'Protein (g)' },
    { key: 'carbs_g', label: 'Carbs (g)' },
    { key: 'fat_g', label: 'Fat (g)' },
  ];

  const start = untrack(() => initialEntryForm(entry));
  let meal = $state<MealSlot>(start.meal_slot);
  let amount = $state(start.amount);
  let unit = $state(start.unit);
  let serving = $state(start.serving);
  /** A serv row's own serving leads the pills; other rows have none ('1 g' is no serving). */
  const rowServing = start.serving ? [start.serving] : [];
  /** The macro inputs once the user has edited one of them (null while a field is empty). */
  let typed = $state<Record<keyof Macros, number | null> | null>(null);
  let submitting = $state(false);

  const isFood = $derived(entry.food_source !== 'quick_add');
  const food = $derived(diet.findFood(entry.food_id));
  const portionForm = $derived<EntryForm>({
    meal_slot: meal,
    amount,
    unit,
    serving,
    macros: null,
  });

  /** What saving would record without macro edits: the server's own rules, run locally. */
  const preview = $derived(
    isFood && !(Number.isFinite(amount) && amount > 0)
      ? entry
      : applyEntryPatch(entry, buildEntryPatch(entry, portionForm), food),
  );

  function shown(key: keyof Macros): number | null {
    if (typed) return typed[key];
    const v = preview[key];
    return key === 'kcal' ? Math.round(v) : Math.round(v * 10) / 10;
  }

  function editMacro(key: keyof Macros, value: number | null) {
    // The first edit freezes all four at what they showed.
    typed ??= {
      kcal: shown('kcal'),
      protein_g: shown('protein_g'),
      carbs_g: shown('carbs_g'),
      fat_g: shown('fat_g'),
    };
    typed[key] = value;
  }

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (submitting) return;
    if (isFood && !(Number.isFinite(amount) && amount > 0)) {
      salo.toast('Enter an amount above 0');
      return;
    }
    let macros: Macros | null = null;
    if (typed) {
      const { kcal, protein_g, carbs_g, fat_g } = typed;
      const valid = (v: number | null): v is number => Number.isFinite(v) && (v as number) >= 0;
      if (!valid(kcal) || !valid(protein_g) || !valid(carbs_g) || !valid(fat_g)) {
        salo.toast('Enter calories and macros of 0 or more');
        return;
      }
      macros = { kcal, protein_g, carbs_g, fat_g };
    }
    submitting = true;
    const patch = buildEntryPatch(entry, { ...portionForm, macros });
    if (Object.keys(patch).length > 0) {
      diet.patchEntry(entry, patch);
      salo.toast(`Updated ${entry.food_name}`);
    }
    onClose();
  }

  function remove() {
    diet.deleteEntry(entry);
    onClose();
  }
</script>

<ModalSheet open={true} title={entry.food_name} {onClose}>
  <form class="form" onsubmit={save}>
    <div class="field">
      <span class="salo-label">Meal</span>
      <Segmented
        options={MEALS}
        value={meal}
        onChange={(v) => (meal = v as MealSlot)}
        ariaLabel="Meal"
      />
    </div>

    {#if isFood}
      <PortionPicker
        {food}
        bind:amount
        bind:unit
        bind:serving
        extraServings={rowServing}
        locked={food === null}
      />
      {#if food === null}
        <p class="hint">Unit changes need this food in your pantry or recent foods.</p>
      {/if}
    {/if}

    <div class="macros">
      {#each MACRO_FIELDS as f (f.key)}
        <div>
          <label class="salo-label" for="{uid}-{f.key}">{f.label}</label>
          <input
            id="{uid}-{f.key}"
            class="salo-input tabular"
            type="number"
            inputmode="decimal"
            min="0"
            step="any"
            bind:value={() => shown(f.key), (v) => editMacro(f.key, v)}
          />
        </div>
      {/each}
    </div>

    <button type="button" class="delete" onclick={remove}>Delete</button>
    <button type="submit" class="salo-btn-primary save" disabled={submitting}>Save</button>
  </form>
</ModalSheet>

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
  }

  .hint {
    margin: -4px 0 0;
    font-size: 12.5px;
    color: var(--muted);
  }

  .macros {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .macros .salo-label {
    margin-bottom: 6px;
  }

  .macros .salo-input {
    min-height: 44px;
    -moz-appearance: textfield;
    appearance: textfield;
  }

  .macros .salo-input::-webkit-inner-spin-button,
  .macros .salo-input::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  /* Terracotta ghost pill: the sheet's only destructive action. */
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
