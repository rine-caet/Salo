<script lang="ts">
  // Plan › Consistency: the last 12 weeks as a heatmap (weeks across, Monday..Sunday down), a
  // selection line with a stepper, the legend, and the summary. Server data only, cached.
  import { questsApi } from '../../lib/api/quests';
  import {
    consistencyLine,
    heatIndexAt,
    heatmapColumns,
    lastIndexOnOrBefore,
    levelStep,
  } from '../../lib/calendar';
  import { currentDay } from '../../lib/currentDay.svelte';
  import { liveRead } from '../../lib/stores/quests.svelte';
  import type { ConsistencyResponse } from '../../lib/types/quests';
  import Icon from '../ui/Icon.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';

  const KEY = 'consistency_12';
  const STEPS = ['zero', 1, 2, 3, 4] as const;
  // Each new local day fetches again (liveRead stamps the day), ending the heatmap on it.
  const read = liveRead<ConsistencyResponse>(() => {
    const today = currentDay.value;
    return { key: KEY, fetch: () => questsApi.consistency(today, 12) };
  });
  const data = $derived(read.key === KEY ? read.data : null);
  const days = $derived(data?.days ?? []);
  const columns = $derived(heatmapColumns(days));
  // Days after `end` hold nothing yet, so the selection stops at `end`.
  const last = $derived(data ? lastIndexOnOrBefore(days, data.end) : -1);

  let picked = $state<string | null>(null);
  const selected = $derived.by(() => {
    const i = picked === null ? -1 : days.findIndex((d) => d.date === picked);
    return i >= 0 && i <= last ? i : last;
  });

  function pick(i: number) {
    if (i >= 0 && i <= last) picked = days[i].date;
  }

  function onPointerUp(e: PointerEvent) {
    const grid = e.currentTarget as HTMLElement;
    const r = grid.getBoundingClientRect();
    pick(heatIndexAt(e.clientX - r.left, e.clientY - r.top, r.width, r.height, columns.length, 7));
  }
</script>

{#if read.key === KEY && !data}
  <p class="offline">Consistency needs the server once.</p>
{:else if data}
  {@const s = data.summary}
  <section class="salo-card">
    <SectionHeading title="Last 12 weeks" />
    <div class="layout">
      <div>
        <div class="heat" role="group" aria-label="Last 12 weeks" onpointerup={onPointerUp}>
          {#each columns as week, c (week[0].date)}
            <div class="week">
              {#each week as d, r (d.date)}
                <span class="cell l-{levelStep(d.level)}" class:selected={c * 7 + r === selected}
                ></span>
              {/each}
            </div>
          {/each}
        </div>

        {#if selected >= 0}
          <div class="select">
            <button
              type="button"
              class="icon-btn"
              aria-label="Previous day"
              disabled={selected <= 0}
              onclick={() => pick(selected - 1)}
            >
              <Icon name="chevron-left" size={20} />
            </button>
            <p class="line" aria-live="polite">{consistencyLine(days[selected])}</p>
            <button
              type="button"
              class="icon-btn"
              aria-label="Next day"
              disabled={selected >= last}
              onclick={() => pick(selected + 1)}
            >
              <Icon name="chevron-right" size={20} />
            </button>
          </div>
        {/if}

        <div class="legend">
          <span>Less</span>
          {#each STEPS as step (step)}
            <span class="swatch l-{step}" aria-hidden="true"></span>
          {/each}
          <span>More</span>
        </div>
      </div>

      <dl class="stats">
        <div class="stat">
          <dt>Active days</dt>
          <dd class="tabular">{s.active_days}</dd>
        </div>
        <div class="stat">
          <dt>Current</dt>
          <dd class="tabular">{s.current_streak}d</dd>
        </div>
        <div class="stat">
          <dt>Best</dt>
          <dd class="tabular">{s.best_streak}d</dd>
        </div>
        <div class="stat">
          <dt>Done</dt>
          <dd class="tabular">{Math.round(s.completion_pct)}%</dd>
        </div>
      </dl>
    </div>
  </section>
{/if}

<style>
  .offline {
    margin: 0;
    padding: 8px 0;
    font-size: 14px;
    color: var(--muted);
  }

  .heat {
    display: grid;
    grid-template-columns: repeat(12, minmax(0, 1fr));
    gap: 4px;
    touch-action: manipulation;
    cursor: pointer;
  }

  .week {
    display: grid;
    grid-template-rows: repeat(7, auto);
    gap: 4px;
  }

  .cell {
    aspect-ratio: 1;
    border-radius: 4px;
  }

  .cell.selected {
    box-shadow: 0 0 0 1.5px var(--amber);
  }

  /* The level scale (spec 10.2), shared with the year view. */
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

  .select {
    display: flex;
    align-items: center;
    gap: 4px;
    margin-top: 8px;
  }

  .line {
    flex: 1;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: center;
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
  }

  .icon-btn {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy);
  }

  .icon-btn:active:not(:disabled) {
    transform: scale(0.97);
    background: var(--raised);
  }

  .icon-btn:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .icon-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .legend {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    margin-top: 4px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  .swatch {
    width: 12px;
    height: 12px;
    border-radius: 4px;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
    margin: 16px 0 0;
    padding-top: 12px;
    border-top: 1px solid var(--hair);
  }

  .stat {
    min-width: 0;
  }

  dt {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  dd {
    margin: 2px 0 0;
    font-size: 20px;
    font-weight: 800;
    color: var(--cream);
  }

  @media (min-width: 900px) {
    .layout {
      display: grid;
      grid-template-columns: minmax(0, 560px) minmax(0, 1fr);
      column-gap: 32px;
      align-items: start;
    }

    .stats {
      margin: 0;
      padding: 0;
      border-top: none;
    }
  }
</style>
