<script lang="ts">
  // The Routines sub-tab (spec 8.3): the weekly default as the tab's one card, then the routines
  // as rows on the canvas. A row opens its editor; its weekday pills toggle its days in place.
  // Side by side from 900px.
  import { tick } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import type { RoutineDto } from '../../lib/types/workouts';
  import {
    clashWeekdays,
    MONDAY_FIRST,
    toggleWeekday,
    WEEKDAY_LETTER,
    WEEKDAY_NAME,
    weekStrip,
  } from '../../lib/workout';
  import Icon from '../ui/Icon.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import RoutineEditorSheet from './RoutineEditorSheet.svelte';

  const uid = $props.id();

  const routines = $derived(workouts.routines);
  const strip = $derived(weekStrip(routines));

  let reordering = $state(false);
  /** Reorder mode needs two routines; it ends by itself when fewer are left. */
  const reorderOn = $derived(reordering && routines.length > 1);
  /** The editor: closed, a new routine (`id` null) or one being edited. */
  let editor = $state<{ id: string | null } | null>(null);
  let listEl: HTMLUListElement | undefined = $state();

  const firstWord = (name: string) => name.trim().split(/\s+/)[0];

  function toggle(r: RoutineDto, weekday: number) {
    // Only adding a day can make a clash; say so when another routine keeps it.
    const clash = r.weekdays.includes(weekday)
      ? undefined
      : clashWeekdays(routines, r.id, r.name, toggleWeekday(r.weekdays, weekday)).find(
          (c) => c.weekday === weekday,
        );
    workouts.toggleWeekday(r.id, weekday);
    if (clash && clash.winner !== r.name) {
      salo.toast(`${WEEKDAY_NAME[weekday]}: ${clash.winner} comes first in your list`);
    }
  }

  async function move(id: string, dir: -1 | 1) {
    workouts.moveRoutine(id, dir);
    await tick();
    // A moved row can drop keyboard focus: put it back on the same button, or on its partner
    // when the row reached an end.
    const button = (d: number) => listEl?.querySelector<HTMLButtonElement>(`[data-move="${id}:${d}"]`);
    const same = button(dir);
    (same && !same.disabled ? same : button(-dir))?.focus();
  }
</script>

<div class="panel">
  <section class="salo-card week" aria-labelledby="{uid}-week">
    <h2 id="{uid}-week" class="week-title">This week</h2>
    <ol class="strip">
      {#each strip as day (day.weekday)}
        <li class="col">
          <span class="letter" aria-hidden="true">{WEEKDAY_LETTER[day.weekday]}</span>
          <span class="plan" class:set={day.routineName !== null} title={day.routineName ?? undefined} aria-hidden="true">
            {day.routineName ? firstWord(day.routineName) : 'Rest'}
          </span>
          <span class="sr-only">{WEEKDAY_NAME[day.weekday]}: {day.routineName ?? 'Rest'}</span>
        </li>
      {/each}
    </ol>
  </section>

  <section class="list" aria-label="Routines">
    <SectionHeading title="Routines" count={routines.length}>
      {#snippet action()}
        <div class="actions">
          <button type="button" class="salo-btn-secondary pill" onclick={() => (editor = { id: null })}>
            + New
          </button>
          <button
            type="button"
            class="salo-btn-secondary pill"
            aria-pressed={reorderOn}
            disabled={routines.length < 2}
            onclick={() => (reordering = !reorderOn)}
          >
            {reorderOn ? 'Done' : 'Reorder'}
          </button>
        </div>
      {/snippet}
    </SectionHeading>

    {#if routines.length === 0}
      <p class="muted">No routines yet. Tap + New to build one.</p>
    {:else}
      <ul class="rows" bind:this={listEl}>
        {#each routines as r, i (r.id)}
          {@const count = r.exercises.length}
          <li class="routine" class:moving={reorderOn}>
            {#if reorderOn}
              <div class="reorder-row">
                <span class="text">
                  <span class="name">{r.name}</span>
                  <span class="meta tabular">{count} {count === 1 ? 'exercise' : 'exercises'}</span>
                </span>
                <button
                  type="button"
                  class="salo-btn-secondary icon-btn"
                  aria-label="Move up"
                  data-move="{r.id}:-1"
                  disabled={i === 0}
                  onclick={() => move(r.id, -1)}
                >
                  <span class="up"><Icon name="chevron-right" size={18} /></span>
                </button>
                <button
                  type="button"
                  class="salo-btn-secondary icon-btn"
                  aria-label="Move down"
                  data-move="{r.id}:1"
                  disabled={i === routines.length - 1}
                  onclick={() => move(r.id, 1)}
                >
                  <Icon name="chevron-down" size={18} />
                </button>
              </div>
            {:else}
              <button type="button" class="open" onclick={() => (editor = { id: r.id })}>
                <span class="name">{r.name}</span>
                <span class="meta tabular">{count} {count === 1 ? 'exercise' : 'exercises'}</span>
              </button>
              <div class="days" role="group" aria-label="Days for {r.name}">
                {#each MONDAY_FIRST as d (d)}
                  {@const on = r.weekdays.includes(d)}
                  <button
                    type="button"
                    class="day"
                    class:on
                    aria-pressed={on}
                    aria-label={WEEKDAY_NAME[d]}
                    onclick={() => toggle(r, d)}
                  >
                    {WEEKDAY_LETTER[d]}
                  </button>
                {/each}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<RoutineEditorSheet
  open={editor !== null}
  routineId={editor?.id ?? null}
  onClose={() => (editor = null)}
/>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  /* Desktop: the week on the left, the routines on the right. */
  @media (min-width: 900px) {
    .panel {
      display: grid;
      grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
      gap: 24px;
      align-items: start;
    }

    .panel .week {
      margin-bottom: 0;
    }

    .panel .list {
      margin-top: 0;
    }
  }

  .week-title {
    margin: 0 0 10px;
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 15px;
    color: var(--cream);
  }

  .strip {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .col {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .letter {
    font-size: 12px;
    font-weight: 800;
    color: var(--muted);
  }

  .plan {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
    font-weight: 700;
    color: var(--muted);
  }

  .plan.set {
    color: var(--sage-ink);
  }

  .list {
    min-width: 0;
    margin-top: 8px;
  }

  .actions {
    display: flex;
    gap: 8px;
  }

  .muted {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--muted);
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows li + li {
    border-top: 1px solid var(--hair);
  }

  .routine {
    padding: 4px 0 14px;
  }

  .routine.moving {
    padding: 4px 0;
  }

  .open {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
    min-height: 52px;
    padding: 8px 4px;
    border: none;
    border-radius: var(--r-well);
    background: transparent;
    color: var(--cream);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .open:active {
    transform: scale(0.97);
  }

  .open:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 15px;
    font-weight: 700;
  }

  .meta {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  /* Seven pills that fit 360px: at least 36px each, never wider than a thumb needs. */
  .days {
    display: grid;
    grid-template-columns: repeat(7, minmax(36px, 1fr));
    gap: 6px;
    max-width: 400px;
    margin-top: 6px;
  }

  .day {
    position: relative;
    height: 36px;
    min-width: 0;
    padding: 0;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    font-weight: 800;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy),
      color var(--ease-cozy);
  }

  /* A 44px-tall hit area (5px beyond the 34px padding box) that also fills half of the 6px
     gap on each side, so a tap between two pills still lands on one. */
  .day::after {
    content: '';
    position: absolute;
    inset: -5px -4px;
  }

  .day:active {
    transform: scale(0.97);
  }

  .day:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  /* A chosen day: a raised cream pill, never amber (cleanup 3). */
  .day.on {
    background: var(--raised);
    color: var(--cream);
    box-shadow: var(--shadow-card);
  }

  .reorder-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 52px;
    padding: 4px;
  }

  .up {
    display: grid;
    transform: rotate(-90deg);
  }

  /* 36px round buttons with a 44px hit area; the 8px gap keeps neighbours' areas apart. */
  .icon-btn {
    position: relative;
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
  }

  .icon-btn::after {
    content: '';
    position: absolute;
    inset: -5px;
  }

  .icon-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  /* 36px pills with a 44px hit area: 4px beyond the 1px border, measured from the padding box. */
  .pill {
    position: relative;
    min-height: 36px;
    padding: 0 14px;
    white-space: nowrap;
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
</style>
