<script lang="ts">
  // The Plan tab: a sub-view switch, then the sub-view. The calendar is the 0.1.x view until the
  // v0.2 calendar lands (it will take `onSwapWorkout`).
  import { onMount } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { openQuestSheet, planUi } from '../../lib/stores/planUi.svelte';
  import CalendarView from '../CalendarView.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import PlanQuests from './PlanQuests.svelte';

  let { onSwapWorkout }: { onSwapWorkout: (date: string) => void } = $props();

  const VIEWS = [
    { value: 'quests', label: 'Quests' },
    { value: 'calendar', label: 'Calendar' },
  ];

  const view = $derived(planUi.sub === 'calendar' ? 'calendar' : 'quests');

  onMount(() => {
    void salo.loadQuestsSnapshot();
  });
</script>

<div class="head">
  <Segmented
    options={VIEWS}
    value={view}
    onChange={(v) => (planUi.sub = v === 'calendar' ? 'calendar' : 'quests')}
    ariaLabel="Plan view"
  />
</div>

{#if view === 'calendar'}
  <CalendarView
    onAddForDate={(d) => openQuestSheet({ mode: 'new', kind: 'todo', date: d })}
    onEditTask={(t) => openQuestSheet({ mode: 'edit', item: { kind: 'task', task: t } })}
  />
{:else}
  <PlanQuests />
{/if}

<style>
  .head {
    margin-bottom: 12px;
  }
</style>
