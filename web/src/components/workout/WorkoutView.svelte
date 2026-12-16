<script lang="ts" module>
  /** The user the store last loaded for. It outlives a mount, so a return visit reloads instead. */
  let loadedFor: string | null = null;
</script>

<script lang="ts">
  import { untrack } from 'svelte';
  import { MediaQuery } from 'svelte/reactivity';
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import { todayIsoDate } from '../../lib/units';
  import type { WorkoutSubTab } from '../../lib/workout';
  import DateSwitcher from '../ui/DateSwitcher.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import LogPanel from './LogPanel.svelte';
  import RoutinesPanel from './RoutinesPanel.svelte';
  import SaveWeightsSheet from './SaveWeightsSheet.svelte';
  import SessionPanel from './SessionPanel.svelte';
  import WorkoutHeader from './WorkoutHeader.svelte';

  const SUB_TABS: { value: WorkoutSubTab; label: string }[] = [
    { value: 'session', label: 'Session' },
    { value: 'routines', label: 'Routines' },
    { value: 'log', label: 'Log' },
  ];

  const desktop = new MediaQuery('min-width: 900px');
  const userId = $derived(salo.user?.id ?? null);

  // Load on mount, and from scratch for another user. A sync may have finished while the tab was
  // closed, so a return visit for the same user reloads.
  $effect(() => {
    const id = userId;
    if (id === null) return;
    untrack(() => {
      if (loadedFor === id) {
        void workouts.afterSync();
        return;
      }
      if (loadedFor !== null) workouts.reset();
      loadedFor = id;
      void workouts.init();
    });
  });

  // The queue drained: the server's copy is the truth again.
  let hadQueued = false;
  $effect(() => {
    const queued = salo.queuedCount;
    const syncing = salo.syncing;
    if (queued > 0) {
      hadQueued = true;
    } else if (hadQueued && !syncing) {
      hadQueued = false;
      untrack(() => void workouts.afterSync());
    }
  });

  // Pull-to-refresh finished.
  let seenRefresh = untrack(() => salo.refreshVersion);
  $effect(() => {
    const version = salo.refreshVersion;
    if (version === seenRefresh) return;
    seenRefresh = version;
    untrack(() => void workouts.afterSync());
  });
</script>

<div class="head">
  <div class="date-row">
    <DateSwitcher
      date={workouts.date}
      today={todayIsoDate()}
      onChange={(iso) => void workouts.setDate(iso)}
    />
  </div>
  {#if workouts.day}
    <WorkoutHeader day={workouts.day} tab={workouts.subTab} />
  {:else}
    <p class="loading">Loading…</p>
  {/if}
  <Segmented
    options={SUB_TABS}
    value={workouts.subTab}
    onChange={(v) => (workouts.subTab = v as WorkoutSubTab)}
    ariaLabel="Workout view"
  />
</div>

{#if workouts.subTab === 'session'}
  {#if workouts.day}
    <SessionPanel wide={desktop.current} />
  {/if}
{:else if workouts.subTab === 'routines'}
  <RoutinesPanel />
{:else}
  <LogPanel />
{/if}

<SaveWeightsSheet />

<style>
  .head {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 16px;
  }

  .date-row {
    display: flex;
    justify-content: center;
  }

  .loading {
    margin: 0;
    min-height: 36px;
    display: flex;
    align-items: center;
    font-size: 14px;
    color: var(--muted);
  }
</style>
