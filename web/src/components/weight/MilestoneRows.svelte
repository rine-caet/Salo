<script lang="ts">
  // Settings › Body: the milestones, each opening its sheet, and `+ Milestone`. Self-contained,
  // so the Body section mounts it with one line under the Goal weight row.
  import { onMount } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { currentDay } from '../../lib/stores/today.svelte';
  import { weightStore } from '../../lib/stores/weight.svelte';
  import type { MilestoneDto } from '../../lib/types/weight';
  import { formatWeight } from '../../lib/units';
  import { dayLabel, milestoneReached } from '../../lib/weight';
  import Icon from '../ui/Icon.svelte';
  import MilestoneSheet from './MilestoneSheet.svelte';

  let sheetOpen = $state(false);
  let editing = $state<MilestoneDto | null>(null);

  const today = $derived(currentDay.value);
  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const milestones = $derived(weightStore.shownMilestones);

  onMount(() => void weightStore.load());

  function open(m: MilestoneDto | null) {
    if (!m && weightStore.milestoneStartKg() === null) {
      salo.toast('Log a weigh-in first');
      return;
    }
    editing = m;
    sheetOpen = true;
  }
</script>

<div class="milestones">
  <p class="label">
    Milestones{#if milestones.length > 0}<span class="count tabular">{milestones.length}</span>{/if}
  </p>

  {#if milestones.length > 0}
    <ul class="rows">
      {#each milestones as m (m.id)}
        <li>
          <button type="button" class="row" onclick={() => open(m)}>
            <span class="text">
              <span class="name">{m.label}</span>
              {#if milestoneReached(m, weightStore.latestKg)}
                <span class="meta reached">Reached</span>
              {:else if m.target_date}
                <span class="meta">By {dayLabel(m.target_date, today)}</span>
              {/if}
            </span>
            <span class="kg tabular">{formatWeight(m.target_kg, imperial)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">No milestones yet.</p>
  {/if}

  <button type="button" class="salo-btn-secondary add" onclick={() => open(null)}>
    <Icon name="plus" size={16} />
    Milestone
  </button>
</div>

<MilestoneSheet open={sheetOpen} milestone={editing} onClose={() => (sheetOpen = false)} />

<style>
  .milestones {
    padding: 10px 0 12px;
    border-top: 1px solid var(--hair);
    border-bottom: 1px solid var(--hair);
  }

  .label {
    margin: 0 0 2px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--muted);
  }

  .count {
    margin-left: 6px;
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

  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
  }

  .meta {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .meta.reached {
    color: var(--sage-ink);
    font-weight: 700;
  }

  .kg {
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 800;
    color: var(--cream);
  }

  .empty {
    margin: 6px 0 4px;
    font-size: 13.5px;
    color: var(--muted);
  }

  .add {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 44px;
    margin-top: 8px;
    padding: 0 16px;
  }
</style>
