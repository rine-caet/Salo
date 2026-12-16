<script lang="ts">
  // The day's full breakdown against its targets, calories per meal, and the last 7 days.
  import { fuelMeter, macroTrack, MEAL_LABELS, mealTotals } from '../../lib/diet';
  import { diet } from '../../lib/stores/diet.svelte';
  import { salo } from '../../lib/state.svelte';
  import type { MealSlot } from '../../lib/types';
  import ModalSheet from '../ModalSheet.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';

  let { open, onClose }: { open: boolean; onClose: () => void } = $props();

  const fmt = (n: number) => Math.round(n).toLocaleString();

  const summary = $derived(diet.summary);
  const t = $derived(salo.diary?.targets ?? null);

  type Kind = 'goal' | 'floor' | 'limit';

  function row(label: string, value: number, target: number, unit: string, kind: Kind) {
    // Calories turn terracotta past the meter's band; other goals and limits once over; fiber
    // is a floor, never over.
    const over =
      kind === 'floor'
        ? false
        : unit === 'kcal'
          ? fuelMeter(value, target).tone === 'terra'
          : macroTrack(value, target).over;
    return { label, value, target, unit, kind, over };
  }

  const rows = $derived(
    summary
      ? [
          row('Calories', summary.food_kcal, summary.effective_goal_kcal, 'kcal', 'goal'),
          row('Protein', summary.protein_g, t?.target_protein ?? 0, 'g', 'goal'),
          row('Carbs', summary.carbs_g, t?.target_carbs ?? 0, 'g', 'goal'),
          row('Fat', summary.fat_g, t?.target_fat ?? 0, 'g', 'goal'),
          row('Fiber', summary.fiber_g, t?.target_fiber ?? 0, 'g', 'floor'),
          row('Sugar', summary.sugar_g, t?.target_sugar ?? 0, 'g', 'limit'),
          row('Sodium', summary.sodium_mg, t?.target_sodium_mg ?? 0, 'mg', 'limit'),
        ]
      : [],
  );

  const meals = $derived(mealTotals(diet.entries));
  const week = $derived(salo.statsSummary);
</script>

<ModalSheet {open} title="Nutrition details" {onClose}>
  <div class="details">
    <ul class="rows">
      {#each rows as r (r.label)}
        <li class="row">
          <span class="name">{r.label}</span>
          <span class="num tabular" class:over={r.over}>
            {fmt(r.value)}
            <span class="of">
              / {fmt(r.target)} {r.unit}{r.kind === 'limit' ? ' limit' : ''}
            </span>
          </span>
        </li>
      {/each}
    </ul>

    <section>
      <SectionHeading title="Calories by meal" />
      <ul class="rows">
        {#each Object.keys(MEAL_LABELS) as slot (slot)}
          <li class="row">
            <span class="name">{MEAL_LABELS[slot as MealSlot]}</span>
            <span class="num tabular">{fmt(meals[slot as MealSlot])} <span class="of">kcal</span></span>
          </li>
        {/each}
      </ul>
    </section>

    {#if week}
      <section>
        <SectionHeading title="Last 7 days" />
        <ul class="rows">
          <li class="row">
            <span class="name">Average calories</span>
            <span class="num tabular">{fmt(week.avg_kcal)} <span class="of">kcal</span></span>
          </li>
          <li class="row">
            <span class="name">Average protein</span>
            <span class="num tabular">{fmt(week.avg_protein_g)} <span class="of">g</span></span>
          </li>
          <li class="row">
            <span class="name">Days logged</span>
            <span class="num tabular">{week.days_logged} <span class="of">of {week.days_requested}</span></span>
          </li>
        </ul>
      </section>
    {/if}
  </div>
</ModalSheet>

<style>
  /* The right padding keeps the numbers clear of an overlay scrollbar. */
  .details {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding-right: 6px;
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 0;
    border-bottom: 1px solid var(--hair-strong);
  }

  .row:last-child {
    border-bottom: none;
  }

  .name {
    min-width: 0;
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
  }

  .num {
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 800;
    color: var(--cream);
    text-align: right;
  }

  .num.over {
    color: var(--terra-ink);
  }

  .of {
    font-weight: 700;
    color: var(--muted);
  }
</style>
