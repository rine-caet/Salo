<script lang="ts">
  // The Diet tab's one card: calories against the target on a 10-segment meter, and the three
  // macro tracks. Pressing it opens the day's details.
  import { fuelMeter, macroTrack } from '../../lib/diet';
  import type { DiarySummaryDto } from '../../lib/types';
  import Icon from '../ui/Icon.svelte';

  let {
    summary,
    targets,
    onOpen,
  }: {
    summary: DiarySummaryDto | null;
    targets: { protein_g: number; carbs_g: number; fat_g: number };
    onOpen: () => void;
  } = $props();

  const fmt = (n: number) => Math.round(n).toLocaleString();

  const eaten = $derived(summary?.food_kcal ?? 0);
  const target = $derived(summary?.effective_goal_kcal ?? 0);
  const meter = $derived(fuelMeter(eaten, target));
  const left = $derived(
    eaten > target ? `${fmt(eaten - target)} over` : `${fmt(target - eaten)} left`,
  );
  const exercise = $derived(
    summary?.include_exercise_in_budget ? Math.round(summary.exercise_kcal) : 0,
  );

  const tracks = $derived([
    { label: 'Protein', value: summary?.protein_g ?? 0, target: targets.protein_g },
    { label: 'Carbs', value: summary?.carbs_g ?? 0, target: targets.carbs_g },
    { label: 'Fat', value: summary?.fat_g ?? 0, target: targets.fat_g },
  ]);

</script>

<button type="button" class="salo-card fuel" onclick={onOpen}>
  <span class="top">
    <span class="label">Daily fuel <span class="left tabular">· {left}</span></span>
    <span class="details">Details <Icon name="chevron-right" size={14} /></span>
  </span>

  <span class="kcal tabular">
    <span class="eaten">{fmt(eaten)}</span>
    <span class="of">/ {fmt(target)} kcal</span>
  </span>

  <span class="meter {meter.tone}" aria-hidden="true">
    {#each { length: 10 }, i}
      <span class="seg" class:on={i < meter.filled}></span>
    {/each}
  </span>

  <span class="tracks">
    {#each tracks as t (t.label)}
      {@const m = macroTrack(t.value, t.target)}
      <span class="name">{t.label}</span>
      <span class="bar" aria-hidden="true">
        <span class="fill" class:over={m.over} style="width: {m.pct}%"></span>
      </span>
      <span class="value tabular" class:over={m.over}>{fmt(t.value)}/{fmt(t.target)} g</span>
      {#if m.over}
        <span class="over-note tabular">over by {m.overBy} g</span>
      {/if}
    {/each}
  </span>

  {#if exercise > 0}
    <span class="note">Target includes {exercise.toLocaleString()} kcal exercise</span>
  {/if}
</button>

<style>
  .fuel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: 100%;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .fuel:active {
    transform: scale(0.99);
  }

  .fuel:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .label {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 15px;
    color: var(--cream);
  }

  .left {
    font-family: var(--font-sans);
    font-size: var(--t-sm);
    font-weight: 700;
    color: var(--muted);
  }

  .details {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--muted);
  }

  .kcal {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: -6px;
  }

  .eaten {
    font-size: 26px;
    font-weight: 800;
    line-height: 1.1;
    color: var(--cream);
  }

  .of {
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
  }

  /* Candlelight meter: lit segments glow in the tone's colour. */
  .meter {
    display: grid;
    grid-template-columns: repeat(10, minmax(0, 1fr));
    gap: 5px;
  }

  .meter.amber {
    color: var(--amber);
  }

  .meter.sage {
    color: var(--sage);
  }

  .meter.terra {
    color: var(--terra);
  }

  .seg {
    height: 12px;
    border-radius: 999px;
    background: var(--raised);
    border: 1px solid var(--hair);
    transition:
      background-color var(--ease-cozy),
      box-shadow var(--ease-cozy);
  }

  .seg.on {
    background: currentColor;
    border-color: transparent;
    box-shadow: 0 0 8px color-mix(in srgb, currentColor 45%, transparent);
  }

  /* Macro tracks: name | bar | value, values in one right-hand tabular column. */
  .tracks {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    column-gap: 10px;
    row-gap: 8px;
  }

  .name {
    font-size: 12.5px;
    font-weight: 700;
    color: var(--muted);
  }

  .bar {
    height: 6px;
    border-radius: 999px;
    background: var(--well);
    overflow: hidden;
  }

  .fill {
    display: block;
    height: 100%;
    border-radius: 999px;
    background: var(--sage);
    transition: width var(--ease-cozy);
  }

  .fill.over {
    background: var(--terra);
  }

  .value {
    font-size: 12.5px;
    font-weight: 700;
    color: var(--cream);
    text-align: right;
  }

  .value.over {
    color: var(--terra-ink);
  }

  .over-note {
    grid-column: 2 / 4;
    margin-top: -6px;
    font-size: 12px;
    font-weight: 700;
    color: var(--terra-ink);
    text-align: right;
  }

  .note {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }
</style>
