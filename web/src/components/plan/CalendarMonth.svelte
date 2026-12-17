<script lang="ts">
  // The month grid inside the calendar's card: a Monday-first weekday row, one tile per day
  // (number, workout, journal and urgent marks, a done/total counter), then the legend.
  import { dayCounter, monthGrid, tileLabel, workoutDot } from '../../lib/calendar';
  import { journalStore } from '../../lib/stores/journal.svelte';
  import type { PlanMonthDay } from '../../lib/types/quests';

  let {
    year,
    month,
    days,
    selected,
    today,
    onPick,
  }: {
    year: number;
    month: number;
    days: PlanMonthDay[];
    selected: string;
    today: string;
    onPick: (iso: string) => void;
  } = $props();

  const WEEKDAYS = ['M', 'T', 'W', 'T', 'F', 'S', 'S'];

  const cells = $derived(monthGrid(year, month));
  const byDate = $derived(new Map(days.map((d) => [d.date, d])));

  // The day card must know a day is written even when its text cannot be read (offline).
  $effect(() => {
    journalStore.markRemote(days.filter((d) => d.has_journal).map((d) => d.date));
  });
</script>

<div class="weekdays" aria-hidden="true">
  {#each WEEKDAYS as w, i (i)}<span>{w}</span>{/each}
</div>

<div class="grid">
  {#each cells as iso, i (iso ?? `lead-${i}`)}
    {#if iso === null}
      <span aria-hidden="true"></span>
    {:else}
      {@const d = byDate.get(iso)}
      {@const dot = d ? workoutDot(d.workout_status) : null}
      {@const counter = d ? dayCounter(d) : null}
      <!-- This device's saves first (they may not have synced), then the server's mark. -->
      {@const journal = journalStore.hasEntry(iso) ?? d?.has_journal ?? false}
      <button
        type="button"
        class="tile"
        class:selected={iso === selected}
        aria-pressed={iso === selected}
        aria-current={iso === today ? 'date' : undefined}
        aria-label={journal ? `${tileLabel(iso, d)}, journal entry` : tileLabel(iso, d)}
        onclick={() => onPick(iso)}
      >
        <span class="vis">
          <span class="num tabular" class:today={iso === today}>{Number(iso.slice(8, 10))}</span>
          <span class="dots" aria-hidden="true">
            {#if dot}<span class="dot {dot}"></span>{/if}
            {#if journal}<span class="dot journal"></span>{/if}
            {#if d && d.urgent_count > 0}<span class="dot urgent"></span>{/if}
          </span>
        </span>
        <span class="count tabular" aria-hidden="true">
          {counter ? `${counter.done}/${counter.total}` : ''}
        </span>
      </button>
    {/if}
  {/each}
</div>

<p class="legend">
  <span class="key"><span class="dot workout" aria-hidden="true"></span>Workout</span>
  <span class="key"><span class="dot journal" aria-hidden="true"></span>Journal</span>
  <span class="key"><span class="dot urgent" aria-hidden="true"></span>Urgent</span>
  <span class="hint">Tap again to open the day</span>
</p>

<style>
  /* Full card width with a 2px gap, so a tile is at least 44px wide at 360px. */
  .weekdays,
  .grid {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 2px;
  }

  .weekdays {
    margin-bottom: 4px;
    font-size: 12px;
    font-weight: 700;
    line-height: 16px;
    text-align: center;
    color: var(--muted);
  }

  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    min-width: 0;
    height: 56px;
    padding: 0;
    border: none;
    border-radius: var(--r-control);
    background: transparent;
    color: var(--cream);
    font: inherit;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .tile:active {
    transform: scale(0.97);
  }

  /* 34px visual inside the 44px+ hit area. */
  .vis {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    width: 100%;
    max-width: 44px;
    height: 34px;
    border-radius: var(--r-control);
    background: var(--raised);
  }

  .tile.selected .vis {
    box-shadow: inset 0 0 0 2px var(--amber);
  }

  .tile:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .num {
    font-size: 14px;
    font-weight: 700;
    line-height: 14px;
  }

  .num.today {
    color: var(--amber-ink);
  }

  .dots {
    display: flex;
    gap: 4px;
    height: 6px;
  }

  .dot {
    display: inline-block;
    flex-shrink: 0;
    width: 6px;
    height: 6px;
    border-radius: 999px;
  }

  .dot.workout {
    background: var(--teal);
  }

  .dot.workout-done {
    background: var(--sage);
  }

  .dot.workout-missed {
    box-shadow: inset 0 0 0 1.5px var(--teal);
  }

  /* A square, so it reads apart from the round workout and urgent dots. */
  .dot.journal {
    border-radius: 1px;
    background: var(--amber-ink);
  }

  .dot.urgent {
    background: var(--terra);
  }

  .count {
    min-height: 12px;
    font-size: 12px;
    font-weight: 700;
    line-height: 12px;
    color: var(--muted);
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
    margin: 12px 0 0;
    padding: 0 12px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  .key {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    white-space: nowrap;
  }

  .hint {
    white-space: nowrap;
  }
</style>
