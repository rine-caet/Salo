<script lang="ts">
  // The year at a glance: 12 mini months, each a button over a Monday-first grid of 8px
  // squares on the heatmap's level scale. Tapping one opens that month.
  import { fullMonthLabel, levelStep, MONTH_SHORT, monthGrid } from '../../lib/calendar';
  import type { PlanYearResponse } from '../../lib/types/quests';

  let {
    year,
    days,
    today,
    onPickMonth,
  }: {
    year: number;
    days: PlanYearResponse['days'];
    today: string;
    onPickMonth: (m: number) => void;
  } = $props();

  const levels = $derived(new Map(days.map((d) => [d.date, d.level])));
  // 1..=12 when `year` holds today, else 0.
  const thisMonth = $derived(Number(today.slice(0, 4)) === year ? Number(today.slice(5, 7)) : 0);
</script>

<div class="minis">
  {#each MONTH_SHORT as name, i (name)}
    {@const m = i + 1}
    <button
      type="button"
      class="mini"
      aria-label={fullMonthLabel(year, m)}
      aria-current={m === thisMonth ? 'date' : undefined}
      onclick={() => onPickMonth(m)}
    >
      <span class="name" class:now={m === thisMonth}>{name}</span>
      <span class="squares" aria-hidden="true">
        {#each monthGrid(year, m) as iso, j (iso ?? `lead-${j}`)}
          {#if iso === null}
            <span></span>
          {:else}
            <span class="sq l-{levelStep(levels.get(iso) ?? null)}"></span>
          {/if}
        {/each}
      </span>
    </button>
  {/each}
</div>

<style>
  .minis {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }

  .mini {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
    padding: 8px;
    border: 1px solid var(--hair);
    border-radius: var(--r-well);
    background: transparent;
    color: var(--cream);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy);
  }

  .mini:active {
    transform: scale(0.97);
    background: var(--raised);
  }

  .mini:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .name {
    font-family: var(--font-display);
    font-size: 14px;
    font-weight: 700;
    line-height: 16px;
  }

  .name.now {
    color: var(--amber-ink);
  }

  .squares {
    display: grid;
    grid-template-columns: repeat(7, 8px);
    gap: 2px;
  }

  .sq {
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }

  /* The heatmap's scale (spec 10.2): empty, missed, then four sage steps. */
  .l-empty {
    box-shadow: inset 0 0 0 1px var(--hair);
  }

  .l-zero {
    background: var(--hair-strong);
  }

  .l-1 {
    background: color-mix(in srgb, var(--sage) 30%, transparent);
  }

  .l-2 {
    background: color-mix(in srgb, var(--sage) 55%, transparent);
  }

  .l-3 {
    background: color-mix(in srgb, var(--sage) 80%, transparent);
  }

  .l-4 {
    background: var(--sage);
  }
</style>
