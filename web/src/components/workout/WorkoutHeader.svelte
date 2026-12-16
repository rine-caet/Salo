<script lang="ts">
  import { workouts } from '../../lib/stores/workouts.svelte';
  import type { DayStatus, WorkoutDayResponse } from '../../lib/types/workouts';
  import {
    completionAction,
    overrideLabel,
    primaryAction,
    shortDate,
    statusLabel,
    type WorkoutSubTab,
  } from '../../lib/workout';
  import DayOverrideSheet from './DayOverrideSheet.svelte';

  let { day, tab }: { day: WorkoutDayResponse; tab: WorkoutSubTab } = $props();

  const ACTION_LABEL = {
    mark_done: 'Mark Done ✓',
    reopen: 'Reopen',
    add_routine: '+ Routine',
  } as const;

  /** Status colours (spec 8.1): scheduled teal, active amber, done sage, rest muted. */
  const TONE: Record<DayStatus, string> = {
    scheduled: 'scheduled',
    in_progress: 'active',
    done: 'done',
    rest: 'rest',
    none: 'rest',
  };

  let sheetOpen = $state(false);

  // The Plan tab asked for this day's override sheet.
  $effect(() => {
    if (workouts.overrideRequest !== null && workouts.overrideRequest === day.plan.date) {
      workouts.overrideRequest = null;
      sheetOpen = true;
    }
  });

  const plan = $derived(day.plan);
  const action = $derived(completionAction(day.status));
  const exerciseCount = $derived((day.session?.exercises ?? day.preview).length);
  const filled = $derived(primaryAction(tab, day.status, exerciseCount) === 'completion');

  function complete() {
    if (action === 'mark_done') workouts.markDone();
    else if (action === 'reopen') workouts.reopen();
    else sheetOpen = true;
  }
</script>

<div class="header">
  <div class="row">
    <span class="status {TONE[day.status]}">
      <span class="dot" aria-hidden="true">●</span>
      <span class="label">{statusLabel(day.status)}</span>
    </span>
    <button type="button" class="salo-btn-secondary pill" onclick={() => (sheetOpen = true)}>
      {overrideLabel(plan)}
    </button>
    <button
      type="button"
      class="pill end {filled ? 'salo-btn-primary' : 'salo-btn-secondary'}"
      onclick={complete}
    >
      {ACTION_LABEL[action]}
    </button>
  </div>
  {#if plan.source === 'override'}
    <p class="caption">
      {plan.swapped_with_date ? `Swapped with ${shortDate(plan.swapped_with_date)}` : 'Changed for this day'}
    </p>
  {/if}
</div>

<DayOverrideSheet open={sheetOpen} date={plan.date} onClose={() => (sheetOpen = false)} />

<style>
  .header {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    min-height: 44px;
  }

  .status {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    font-size: 13px;
    font-weight: 800;
    white-space: nowrap;
  }

  .label {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dot {
    flex-shrink: 0;
    font-size: 10px;
  }

  .status.scheduled {
    color: var(--teal-ink);
  }

  .status.active {
    color: var(--amber-ink, var(--amber));
  }

  .status.done {
    color: var(--sage-ink);
  }

  .status.rest {
    color: var(--muted);
  }

  /* Compact pills: 36px tall, with a 44px hit area (the 1px border, then 4px beyond it). */
  .pill {
    position: relative;
    flex-shrink: 0;
    min-height: 36px;
    padding: 0 14px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    font-size: 13px;
    white-space: nowrap;
  }

  .pill.salo-btn-primary {
    border-color: transparent;
  }

  .pill::after {
    content: '';
    position: absolute;
    inset: -5px -1px;
  }

  .pill:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .end {
    margin-left: auto;
  }

  .caption {
    margin: 0;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }
</style>
