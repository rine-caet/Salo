<script lang="ts">
  // The Weight tab: one card (current weight, trend, range, stats), then the quick log and the
  // history on the canvas. Desktop puts the card left and the log and history right.
  import { untrack } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { currentDay } from '../../lib/stores/today.svelte';
  import { weightStore } from '../../lib/stores/weight.svelte';
  import type { MilestoneDto, WeightPoint, WeightRange } from '../../lib/types/weight';
  import { formatWeight } from '../../lib/units';
  import {
    dayLabel,
    inRange,
    kgToDisplay,
    milestoneReached,
    movingAverage7,
    toGoal,
    WEIGHT_RANGES,
    weightStats,
  } from '../../lib/weight';
  import Icon from '../ui/Icon.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import MilestoneSheet from './MilestoneSheet.svelte';
  import WeighInSheet from './WeighInSheet.svelte';
  import WeightChart from './WeightChart.svelte';
  import WeightQuickLog from './WeightQuickLog.svelte';

  const RANGE_OPTIONS = WEIGHT_RANGES.map((r) => ({ value: r, label: r }));

  let range = $state<WeightRange>('30D');
  let editing = $state<WeightPoint | null>(null);
  let milestoneOpen = $state(false);
  let milestoneEditing = $state<MilestoneDto | null>(null);

  const today = $derived(currentDay.value);
  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const points = $derived(weightStore.points);
  const avgAll = $derived(movingAverage7(points));
  const shown = $derived(inRange(points, range, today));
  // The average runs over every point, so a range's first days still average the week before them.
  const shownAvg = $derived(avgAll.slice(points.length - shown.length));
  const stats = $derived(weightStats(points, today));
  const currentKg = $derived(stats.currentKg ?? salo.profile?.current_weight_kg ?? null);
  const goalKg = $derived(salo.preferences.goal_weight_kg);
  const toGo = $derived(
    goalKg !== null && stats.currentKg !== null
      ? toGoal(stats.currentKg, goalKg, salo.profile?.goal_type ?? 'maintain')
      : null,
  );
  const flags = $derived(
    weightStore.shownMilestones.map((m) => ({
      kg: m.target_kg,
      reached: milestoneReached(m, stats.currentKg),
      label: `${m.label} · ${formatWeight(m.target_kg, imperial)}`,
    })),
  );
  const history = $derived([...points].reverse());

  // Loads at mount (the offline copy, then the server's unless changes wait to sync), again
  // after a pull-to-refresh, and whenever the outbox drains.
  const queueEmpty = $derived(salo.queuedCount === 0);
  $effect(() => {
    void salo.refreshVersion;
    void queueEmpty;
    untrack(() => void weightStore.load());
  });

  function newMilestone() {
    if (weightStore.milestoneStartKg() === null) {
      salo.toast('Log a weigh-in first');
      return;
    }
    milestoneEditing = null;
    milestoneOpen = true;
  }

  function rowMeta(p: WeightPoint): string {
    const parts: string[] = [];
    if (p.entry.note) parts.push(p.entry.note);
    if (p.older.length > 0) parts.push(`${p.older.length} older`);
    return parts.join(' · ');
  }
</script>

<div class="weight">
  <section class="salo-card summary">
    <div class="head">
      <div class="now">
        <span class="cap">Current weight</span>
        <span class="now-kg tabular">{currentKg === null ? '—' : formatWeight(currentKg, imperial)}</span>
      </div>
      <button type="button" class="text-btn" onclick={newMilestone}>
        <Icon name="plus" size={15} />
        Milestone
      </button>
    </div>

    {#if points.length === 0}
      <p class="empty chart-empty">Log your first weigh-in below.</p>
    {:else if shown.length === 0}
      <p class="empty chart-empty">No weigh-ins in this range.</p>
    {:else}
      <WeightChart points={shown} avg={shownAvg} {goalKg} {flags} {imperial} {today} />
    {/if}

    <div class="range">
      <Segmented
        options={RANGE_OPTIONS}
        value={range}
        onChange={(v) => (range = v as WeightRange)}
        ariaLabel="Range"
      />
    </div>

    <dl class="stats">
      <div>
        <dt>7-day avg</dt>
        <dd class="tabular">{stats.avg7Kg === null ? '—' : formatWeight(stats.avg7Kg, imperial)}</dd>
      </div>
      <div>
        <dt>Goal</dt>
        <dd class="tabular">
          {#if goalKg === null}
            <button type="button" class="set" onclick={() => salo.setTab('settings')}>Set</button>
          {:else}
            {formatWeight(goalKg, imperial)}
          {/if}
        </dd>
      </div>
      <div>
        <dt>To goal</dt>
        <dd class="tabular" class:reached={toGo?.reached}>
          {#if toGo === null}
            —
          {:else if toGo.reached}
            Reached
          {:else}
            {kgToDisplay(toGo.kg, imperial).toFixed(1)} {imperial ? 'lb' : 'kg'}
          {/if}
        </dd>
      </div>
    </dl>
  </section>

  <div class="side">
    <WeightQuickLog />

    {#if history.length > 0}
      <section>
        <SectionHeading title="History" count={history.length} />
        <ul class="rows">
          {#each history as p (p.date)}
            {@const meta = rowMeta(p)}
            <li>
              <button type="button" class="row" onclick={() => (editing = p)}>
                <span class="text">
                  <span class="date">{dayLabel(p.date, today, true)}</span>
                  {#if meta}<span class="meta">{meta}</span>{/if}
                </span>
                <span class="kg tabular">{formatWeight(p.kg, imperial)}</span>
              </button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  </div>
</div>

{#if editing}
  {#key editing.entry.id}
    <WeighInSheet point={editing} onClose={() => (editing = null)} />
  {/key}
{/if}
<MilestoneSheet open={milestoneOpen} milestone={milestoneEditing} onClose={() => (milestoneOpen = false)} />

<style>
  .weight {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .summary {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .now {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .cap {
    font-size: 12.5px;
    font-weight: 700;
    color: var(--muted);
  }

  .now-kg {
    font-family: var(--font-display);
    font-size: 26px;
    font-weight: 700;
    line-height: 1.2;
    color: var(--cream);
  }

  /* A quiet text button: sage ink, 44px tall hit area. */
  .text-btn {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    gap: 4px;
    min-height: 44px;
    margin: -6px -6px 0 0;
    padding: 0 8px;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: var(--sage-ink);
    font: inherit;
    font-size: 13.5px;
    font-weight: 800;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .text-btn:active {
    transform: scale(0.97);
  }

  .text-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .empty {
    margin: 0;
    font-size: 14px;
    color: var(--muted);
  }

  .chart-empty {
    display: grid;
    place-items: center;
    min-height: 120px;
    text-align: center;
  }

  .range {
    margin-top: 2px;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
    margin: 4px 0 0;
    padding-top: 12px;
    border-top: 1px solid var(--hair);
  }

  .stats div {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    min-width: 0;
  }

  dt {
    font-size: 12px;
    font-weight: 700;
    color: var(--muted);
    white-space: nowrap;
  }

  dd {
    margin: 0;
    font-size: 15px;
    font-weight: 800;
    color: var(--cream);
    white-space: nowrap;
  }

  dd.reached {
    color: var(--sage-ink);
  }

  .set {
    position: relative;
    padding: 0 4px;
    border: none;
    background: transparent;
    color: var(--sage-ink);
    font: inherit;
    text-decoration: underline;
    text-decoration-color: color-mix(in srgb, var(--sage-ink) 45%, transparent);
    text-underline-offset: 3px;
    cursor: pointer;
  }

  /* A short word, a 44×44 hit area. */
  .set::after {
    content: '';
    position: absolute;
    inset: -12px -8px;
  }

  .set:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
    border-radius: 6px;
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

  .date {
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

  .kg {
    flex-shrink: 0;
    font-size: 14.5px;
    font-weight: 800;
    color: var(--cream);
  }

  @media (min-width: 900px) {
    .weight {
      display: grid;
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      align-items: start;
      gap: 24px;
    }
  }
</style>
