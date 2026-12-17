<script lang="ts">
  // The Diet tab: date, the fuel card, and the day's food in the order it was logged.
  import { onMount, untrack } from 'svelte';
  import { entryMeta } from '../../lib/diet';
  import { dietSub } from '../../lib/stores/dietSub.svelte';
  import { diet } from '../../lib/stores/diet.svelte';
  import { currentDay } from '../../lib/stores/today.svelte';
  import { salo } from '../../lib/state.svelte';
  import type { MealSlot } from '../../lib/types';
  import type { DietEntry } from '../../lib/types/diet';
  import DateSwitcher from '../ui/DateSwitcher.svelte';
  import TabBar from '../ui/TabBar.svelte';
  import WeightTab from '../weight/WeightTab.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import DetailsSheet from './DetailsSheet.svelte';
  import EntrySheet from './EntrySheet.svelte';
  import FuelCard from './FuelCard.svelte';

  // `onLogFood` is kept for the caller; logging food is the + tile's job now.
  let { onLogFood: _onLogFood }: { onLogFood: (meal: MealSlot) => void } = $props();

  const SUBS = [
    { value: 'food', label: 'Food' },
    { value: 'weight', label: 'Weight' },
  ];

  let editing = $state<DietEntry | null>(null);
  let detailsOpen = $state(false);
  let copying = $state(false);

  const entries = $derived(diet.entries);
  const macroTargets = $derived({
    protein_g: salo.diary?.targets?.target_protein ?? salo.targets?.protein_g ?? 0,
    carbs_g: salo.diary?.targets?.target_carbs ?? salo.targets?.carbs_g ?? 0,
    fat_g: salo.diary?.targets?.target_fat ?? salo.targets?.fat_g ?? 0,
  });

  onMount(() => {
    void diet.ensureFoodIndex();
    void salo.loadProgressData();
  });

  // Reload the day after a pull-to-refresh and whenever the outbox drains.
  const queueEmpty = $derived(salo.queuedCount === 0);
  $effect(() => {
    void salo.refreshVersion;
    if (!queueEmpty) return;
    untrack(() => void salo.loadDiary(salo.activeDate));
  });

  async function copyYesterday() {
    if (copying) return;
    copying = true;
    try {
      await diet.copyYesterday();
    } finally {
      copying = false;
    }
  }
</script>

<div class="subtabs">
  <TabBar
    options={SUBS}
    value={dietSub.value}
    onChange={(v) => (dietSub.value = v as 'food' | 'weight')}
    ariaLabel="Food or Weight"
  />
</div>

{#if dietSub.value === 'weight'}
  <WeightTab />
{:else}
<div class="diet">
  <div class="summary-col">
    <div class="date-row">
      <DateSwitcher
        date={salo.activeDate}
        today={currentDay.value}
        onChange={(iso) => void salo.loadDiary(iso)}
      />
    </div>
    <FuelCard summary={diet.summary} targets={macroTargets} onOpen={() => (detailsOpen = true)} />
  </div>

  <section class="list-col">
    <SectionHeading title="Logged food" count={entries.length} />

    {#if entries.length > 0}
      <ul class="rows">
        {#each entries as entry (entry.id)}
          <li>
            <button type="button" class="row" onclick={() => (editing = entry)}>
              <span class="text">
                <span class="name">{entry.food_name}</span>
                <span class="meta">{entryMeta(entry)}</span>
              </span>
              <span class="kcal tabular">{Math.round(entry.kcal).toLocaleString()}</span>
            </button>
          </li>
        {/each}
      </ul>
    {:else if salo.loadingDiary}
      <p class="empty">Loading…</p>
    {:else}
      <p class="empty">Nothing logged yet.</p>
    {/if}

    <button type="button" class="copy" disabled={copying} onclick={copyYesterday}>
      Copy yesterday
    </button>
  </section>
</div>
{/if}

{#if editing}
  <EntrySheet entry={editing} onClose={() => (editing = null)} />
{/if}
<DetailsSheet open={detailsOpen} onClose={() => (detailsOpen = false)} />

<style>
  .diet {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .date-row {
    display: flex;
    justify-content: center;
    margin-bottom: 12px;
  }

  .subtabs {
    margin-bottom: var(--s-3);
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
    min-height: 56px;
    padding: 10px 2px;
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

  .kcal {
    flex-shrink: 0;
    font-size: 14.5px;
    font-weight: 800;
    color: var(--cream);
  }

  .empty {
    margin: 4px 0 8px;
    font-size: 14px;
    color: var(--muted);
  }

  .copy {
    min-height: 44px;
    margin-top: 4px;
    padding: 0 2px;
    border: none;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 13.5px;
    font-weight: 700;
    text-decoration: underline;
    text-decoration-color: var(--hair-strong);
    text-underline-offset: 4px;
    cursor: pointer;
  }

  .copy:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .copy:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
    border-radius: 6px;
  }

  @media (min-width: 900px) {
    .diet {
      display: grid;
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      align-items: start;
      gap: 24px;
    }
  }
</style>
