<script lang="ts">
  // One day on the canvas: its heading and + Add, the workout line with Swap, then that day's
  // dailies and to-dos. Rows come from the server's day, or from local quests while local changes
  // are newer; the workout line only ever comes from the server (or its cached copy).
  import { questsApi } from '../../lib/api/quests';
  import {
    agendaCounts,
    agendaRows,
    dayLabel,
    localDay,
    preferLocal,
    workoutLine,
  } from '../../lib/calendar';
  import { currentDay } from '../../lib/currentDay.svelte';
  import { salo } from '../../lib/state.svelte';
  import { openQuestSheet } from '../../lib/stores/planUi.svelte';
  import { liveRead } from '../../lib/stores/quests.svelte';
  import { water } from '../../lib/stores/water.svelte';
  import { litres } from '../../lib/water';
  import type { PlanDayResponse } from '../../lib/types/quests';
  import Icon from '../ui/Icon.svelte';
  import JournalCard from './JournalCard.svelte';
  import PixelEmpty from '../ui/PixelEmpty.svelte';
  import TaskRow from './TaskRow.svelte';

  let {
    date,
    zoomed,
    onZoom,
    onSwapWorkout,
  }: {
    date: string;
    zoomed: boolean;
    onZoom: () => void;
    onSwapWorkout: (date: string) => void;
  } = $props();

  const today = $derived(currentDay.value);

  const key = $derived(`cal_day_${date}`);
  const read = liveRead<PlanDayResponse>(() => {
    const [d, t] = [date, today];
    return { key: `cal_day_${d}`, fetch: () => questsApi.calendarDay(d, t) };
  });
  const server = $derived(read.key === key ? read.data : null);
  const local = $derived(
    preferLocal(salo.queuedCount, read.key === key ? read.version : null, salo.questsVersion),
  );
  const rows = $derived(
    agendaRows(server, localDay(date, salo.tasks, salo.dailyCompletions), local),
  );
  const workout = $derived(workoutLine(server, today));
  // This device's copy wins once loaded: it holds water still waiting to sync.
  const waterMl = $derived(
    water.days[date] !== undefined ? water.totalFor(date) : (server?.water_ml ?? null),
  );
  const empty = $derived(rows.dailies.length + rows.todos.length === 0);
</script>

<section class="agenda" aria-label="Day agenda">
  <div class="head">
    <div class="titles">
      <h2 class="title">
        {#if date === today}<span class="now">Today</span>{' · '}{/if}{dayLabel(date)}
      </h2>
      <p class="meta">{agendaCounts(rows.dailies.length, rows.todos.length)}</p>
    </div>
    <div class="actions">
      <button
        type="button"
        class="icon-btn"
        aria-label={zoomed ? 'Back to month' : 'Open day'}
        onclick={onZoom}
      >
        <Icon name="expand" size={20} />
      </button>
    </div>
  </div>

  <JournalCard {date} {today} />

  <div class="workout border-b border-[var(--hair)]">
    <span class="label">Workout</span>
    <span class="status {workout.tone}">
      {#if workout.check}<Icon name="check" size={16} />{/if}
      <span class="status-text">{workout.text}</span>
    </span>
    <button
      type="button"
      class="salo-btn-secondary swap"
      aria-label="Change this day's workout"
      onclick={() => onSwapWorkout(date)}
    >
      <Icon name="edit" size={16} />
      <span>Swap</span>
    </button>
  </div>

  {#if waterMl !== null}
    <div class="workout border-b border-[var(--hair)]">
      <span class="label">Water</span>
      <span class="status">
        <span class="status-text tabular">{litres(waterMl)} L</span>
      </span>
    </div>
  {/if}

  {#if empty}
    <PixelEmpty
      art="planner"
      title="Nothing planned for this day"
      body={date >= today
        ? 'A free day by the fire. Add a to-do for this day, or change its workout with Swap.'
        : 'A free day by the fire.'}
    />
    {#if date >= today}
      <button
        type="button"
        class="salo-btn-secondary add-todo"
        onclick={() => openQuestSheet({ mode: 'new', kind: 'todo', date })}
      >
        Add a to-do for this day
      </button>
    {/if}
  {:else}
    {#each rows.dailies as r (r.task.id)}
      <TaskRow task={r.task} {date} done={r.done} locked={r.locked} />
    {/each}
    {#each rows.todos as r (r.task.id)}
      <TaskRow task={r.task} {date} done={r.done} locked={r.locked} />
    {/each}
  {/if}
</section>

<style>
  .add-todo {
    display: flex;
    margin: 0 auto var(--s-3);
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 4px;
  }

  .titles {
    min-width: 0;
  }

  .title {
    margin: 0;
    overflow-wrap: anywhere;
    font-size: 17px; /* SectionHeading's size */
    font-weight: 700;
    line-height: 1.3;
    color: var(--cream);
  }

  .now {
    color: var(--amber-ink);
  }

  .meta {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  .actions {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 4px;
  }

  .icon-btn {
    display: grid;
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

  .icon-btn:active {
    transform: scale(0.97);
    background: var(--raised);
  }

  .icon-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .workout {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 60px;
    padding: 8px 0;
  }

  .label {
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
  }

  .status {
    display: inline-flex;
    flex: 1;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
    min-width: 0;
    font-size: 14px;
    font-weight: 700;
    color: var(--muted);
  }

  .status-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .status.done {
    color: var(--sage-ink);
  }

  .status.scheduled {
    color: var(--teal-ink);
  }

  .status.now {
    color: var(--amber-ink);
  }

  .status :global(svg) {
    flex-shrink: 0;
  }

  .swap {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    gap: 4px;
    min-height: 44px;
    padding: 0 12px;
    white-space: nowrap;
  }
</style>
