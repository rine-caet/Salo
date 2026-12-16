<script lang="ts">
  // The Plan tab: a sub-view switch, then Quests, Calendar or Consistency.
  import { onMount } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { planUi, type PlanSub } from '../../lib/stores/planUi.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import PlanCalendar from './PlanCalendar.svelte';
  import PlanConsistency from './PlanConsistency.svelte';
  import PlanQuests from './PlanQuests.svelte';

  let { onSwapWorkout }: { onSwapWorkout: (date: string) => void } = $props();

  const VIEWS: { value: PlanSub; label: string }[] = [
    { value: 'quests', label: 'Quests' },
    { value: 'calendar', label: 'Calendar' },
    { value: 'consistency', label: 'Consistency' },
  ];

  onMount(() => {
    void salo.loadQuestsSnapshot();
  });
</script>

<div class="head">
  <Segmented
    options={VIEWS}
    value={planUi.sub}
    onChange={(v) => (planUi.sub = VIEWS.find((o) => o.value === v)?.value ?? 'quests')}
    ariaLabel="Plan view"
  />
</div>

{#if planUi.sub === 'calendar'}
  <PlanCalendar {onSwapWorkout} />
{:else if planUi.sub === 'consistency'}
  <PlanConsistency />
{:else}
  <PlanQuests />
{/if}

<style>
  .head {
    margin-bottom: 12px;
  }
</style>
