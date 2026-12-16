<script lang="ts">
  // Amount, unit and serving for one food, with the live calories and macros. Shared by the
  // entry sheet and the food logger's portion step.
  import { untrack } from 'svelte';
  import {
    amountForUnit,
    anchorForServing,
    isApproximate,
    measureFor,
    PORTION_UNITS,
    portionAnchor,
    scaleMacros,
    servingOptions,
  } from '../../lib/diet';
  import type { FoodDto } from '../../lib/types';
  import type { PortionUnit, ServingOption } from '../../lib/types/diet';
  import Segmented from '../ui/Segmented.svelte';

  let {
    food,
    amount = $bindable(),
    unit = $bindable(),
    serving = $bindable(),
    extraServings = [],
    locked = false,
  }: {
    food: FoodDto | null;
    amount: number;
    unit: PortionUnit;
    serving: ServingOption | null;
    /** Prepended to the food's servings; the first of each label wins. */
    extraServings?: ServingOption[];
    /** Only the current unit is offered (the food is not known on this device). */
    locked?: boolean;
  } = $props();

  const uid = $props.id();

  const servings = $derived.by(() => {
    const seen = new Set<string>();
    return [...extraServings, ...(food ? servingOptions(food) : [])].filter((o) => {
      if (seen.has(o.label)) return false;
      seen.add(o.label);
      return true;
    });
  });

  const unitChoices = $derived(
    (locked ? [unit] : PORTION_UNITS).map((u) => ({ value: u, label: u })),
  );

  const live = $derived(
    food && Number.isFinite(amount) && amount > 0
      ? scaleMacros(food.nutrients_per_100, amount, measureFor(unit, serving))
      : null,
  );
  const approx = $derived(food !== null && isApproximate(unit, food.base_unit));

  /** What the unit bar converts from: the amount opened with, then each amount typed. */
  let anchor = untrack(() => portionAnchor(amount, unit, serving));

  function typeAmount(next: number) {
    amount = next;
    anchor = portionAnchor(next, unit, serving);
  }

  /** A new unit keeps the same quantity of food (150 g becomes 0.15 kg), and switching back
   *  restores the amount exactly; a serving pill keeps the count (1 bowl becomes 1 cup). */
  function pickUnit(next: string) {
    if (next === unit) return;
    unit = next as PortionUnit;
    if (unit === 'serv' && serving === null) serving = servings[0] ?? null;
    amount = amountForUnit(anchor, unit, serving);
  }

  function pickServing(next: ServingOption) {
    if (next.label === serving?.label) return;
    anchor = anchorForServing(anchor, serving, next);
    serving = next;
  }
</script>

<div class="picker">
  <div>
    <label class="salo-label" for="{uid}-amount">Amount</label>
    <input
      id="{uid}-amount"
      class="salo-input tabular amount"
      type="number"
      inputmode="decimal"
      min="0"
      step="any"
      bind:value={() => amount, typeAmount}
    />
  </div>

  <Segmented options={unitChoices} value={unit} onChange={pickUnit} ariaLabel="Unit" />

  {#if unit === 'serv' && servings.length > 0}
    <div class="servings" role="radiogroup" aria-label="Serving">
      {#each servings as o (o.label)}
        <button
          type="button"
          role="radio"
          aria-checked={serving?.label === o.label}
          class="serving"
          class:selected={serving?.label === o.label}
          disabled={locked && serving?.label !== o.label}
          onclick={() => pickServing(o)}
        >
          {o.label}
        </button>
      {/each}
    </div>
  {/if}

  {#if live}
    <p class="live tabular">
      {#if approx}<span class="approx" title="Assumes 1 g = 1 ml">≈</span>{/if}
      <strong>{Math.round(live.kcal)} kcal</strong> · {Math.round(live.protein_g)}g P · {Math.round(
        live.carbs_g,
      )}g C · {Math.round(live.fat_g)}g F
    </p>
  {/if}
</div>

<style>
  .picker {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .salo-label {
    margin-bottom: 6px;
  }

  .amount {
    min-height: 44px;
    font-size: 16px;
    font-weight: 700;
    -moz-appearance: textfield;
    appearance: textfield;
  }

  .amount::-webkit-inner-spin-button,
  .amount::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  /* One scrolling row; the 4px padding holds each pill's 44px hit area. */
  .servings {
    display: flex;
    gap: 6px;
    padding: 4px 0;
    overflow-x: auto;
    scrollbar-width: none;
    overscroll-behavior-x: contain;
  }

  .servings::-webkit-scrollbar {
    display: none;
  }

  .serving {
    position: relative;
    flex-shrink: 0;
    min-height: 36px;
    padding: 0 14px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: transparent;
    color: color-mix(in srgb, var(--cream) 70%, var(--muted));
    font: inherit;
    font-size: 13px;
    font-weight: 700;
    white-space: nowrap;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy),
      color var(--ease-cozy);
  }

  .serving::after {
    content: '';
    position: absolute;
    inset: -5px -1px;
  }

  .serving:active:not(:disabled) {
    transform: scale(0.97);
  }

  .serving:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .serving.selected {
    background: var(--raised);
    color: var(--cream);
    box-shadow: var(--shadow-card);
  }

  .serving:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .live {
    margin: 0;
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
    text-align: center;
  }

  .live strong {
    color: var(--cream);
  }

  .approx {
    margin-right: 2px;
    color: var(--cream);
  }
</style>
