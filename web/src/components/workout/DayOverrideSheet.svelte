<script lang="ts">
  // Change one date's workout (spec 8.4): another routine, a rest day, a swap with another date,
  // or back to the weekly default. Self-contained, so the Plan calendar's day drawer can mount it.
  import { untrack } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import type { DayPlanDto, OverrideChoice } from '../../lib/types/workouts';
  import { currentDay } from '../../lib/currentDay.svelte';
  import { formatFriendlyDate } from '../../lib/units';
  import { shortDate } from '../../lib/workout';
  import ModalSheet from '../ModalSheet.svelte';
  import Icon from '../ui/Icon.svelte';

  let { open, date, onClose }: { open: boolean; date: string; onClose: () => void } = $props();

  type DayChoice = Extract<OverrideChoice, { kind: 'routine' } | { kind: 'rest' }>;

  const uid = $props.id();

  let plan = $state<DayPlanDto | null>(null);
  let choice = $state<DayChoice | null>(null);
  let swapWith = $state('');

  // Read the date's plan each time the sheet opens; start from what the day has now.
  $effect(() => {
    if (!open) return;
    const iso = date;
    let live = true;
    plan = null;
    choice = null;
    swapWith = '';
    untrack(() => workouts.planFor(iso)).then(
      (p) => {
        if (!live) return;
        plan = p;
        choice =
          p.kind === 'routine' && p.routine_id
            ? { kind: 'routine', routine_id: p.routine_id }
            : p.kind === 'rest'
              ? { kind: 'rest' }
              : null;
      },
      () => {
        if (!live) return;
        onClose();
        salo.toast('Could not open this day');
      },
    );
    return () => {
      live = false;
    };
  });

  /** Apply only changes something: a choice made, and not the day's plan already. */
  const canApply = $derived(
    plan !== null &&
      choice !== null &&
      !(choice.kind === 'rest'
        ? plan.kind === 'rest'
        : plan.kind === 'routine' && plan.routine_id === choice.routine_id),
  );

  /** The radio rows: each routine, then a rest day. */
  const rows = $derived<{ key: string; label: string; choice: DayChoice }[]>([
    ...workouts.routines.map((r) => ({
      key: `r:${r.id}`,
      label: r.name,
      choice: { kind: 'routine' as const, routine_id: r.id },
    })),
    { key: 'rest', label: 'Rest day', choice: { kind: 'rest' } },
  ]);
  const chosenKey = $derived(
    choice === null ? null : choice.kind === 'rest' ? 'rest' : `r:${choice.routine_id}`,
  );
  // Roving tabindex: the chosen row, or the first one when nothing is chosen.
  const tabbable = $derived(rows.some((r) => r.key === chosenKey) ? chosenKey : rows[0]?.key);

  function onRowKeydown(e: KeyboardEvent, index: number) {
    let next: number;
    if (e.key === 'ArrowDown' || e.key === 'ArrowRight') next = (index + 1) % rows.length;
    else if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') next = (index - 1 + rows.length) % rows.length;
    else return;
    e.preventDefault();
    choice = rows[next].choice;
    const group = (e.currentTarget as HTMLElement).parentElement;
    (group?.children[next] as HTMLElement | undefined)?.focus();
  }

  const canSwap = $derived(/^\d{4}-\d{2}-\d{2}$/.test(swapWith) && swapWith !== date);

  async function run(next: OverrideChoice, done: string) {
    const iso = date;
    onClose();
    try {
      await workouts.applyOverride(iso, next);
      salo.toast(done);
    } catch {
      salo.toast('Could not change this day');
    }
  }

  function apply() {
    if (!canApply || !choice) return;
    void run($state.snapshot(choice), `Updated ${shortDate(date)}`);
  }

  function swap() {
    if (!canSwap) return;
    void run({ kind: 'swap', other: swapWith }, `Swapped ${shortDate(date)} ⇄ ${shortDate(swapWith)}`);
  }

  /** To the Routines sub-tab with a new routine's editor open; from Plan too. */
  function newRoutine() {
    onClose();
    workouts.openNewRoutine();
    salo.setTab('workout');
  }

  function reset() {
    void run({ kind: 'reset' }, 'Back to the weekly plan');
  }
</script>

<ModalSheet {open} title="Change this day" {onClose}>
  {#if !plan}
    <p class="muted">Loading…</p>
  {:else}
    <p class="muted">
      {formatFriendlyDate(date, currentDay.value)} · {plan.source === 'override' ? 'override' : 'weekly default'}
    </p>

    <div class="choices" role="radiogroup" aria-label="Workout for this day">
      {#each rows as row, i (row.key)}
        {@const on = row.key === chosenKey}
        <button
          type="button"
          role="radio"
          aria-checked={on}
          tabindex={row.key === tabbable ? 0 : -1}
          class="choice"
          class:on
          onclick={() => (choice = row.choice)}
          onkeydown={(e) => onRowKeydown(e, i)}
        >
          <span class="name">{row.label}</span>
          {#if on}<span class="tick"><Icon name="check" size={18} /></span>{/if}
        </button>
      {/each}
    </div>
    {#if workouts.routines.length === 0}
      <p class="muted">No routines yet: make one, then give it this weekday.</p>
    {/if}

    <button type="button" class="salo-btn-primary apply" disabled={!canApply} onclick={apply}>
      Apply
    </button>
    <button type="button" class="salo-btn-secondary ghost wide new-routine" onclick={newRoutine}>
      + New routine
    </button>

    <div class="swap">
      {#if plan.swapped_with_date}
        <div class="swap-row">
          <p class="muted grow">Swapped with {shortDate(plan.swapped_with_date)}</p>
          <button type="button" class="salo-btn-secondary ghost" onclick={reset}>Undo swap</button>
        </div>
      {:else}
        <label class="salo-label" for="{uid}-swap">Swap with another day</label>
        <div class="swap-row">
          <input id="{uid}-swap" type="date" class="salo-input grow" bind:value={swapWith} />
          <button type="button" class="salo-btn-secondary ghost" disabled={!canSwap} onclick={swap}>
            Swap ⇄
          </button>
        </div>
      {/if}
    </div>

    {#if plan.source === 'override' && !plan.swapped_with_date}
      <button type="button" class="salo-btn-secondary ghost wide" onclick={reset}>
        Reset to weekly default
      </button>
    {/if}
  {/if}
</ModalSheet>

<style>
  .muted {
    margin: 0 0 12px;
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
  }

  .choices {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-bottom: 12px;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 44px;
    padding: 0 16px;
    border: 1px solid transparent;
    border-radius: 999px;
    background: transparent;
    color: var(--cream);
    font: inherit;
    font-size: 15px;
    font-weight: 700;
    text-align: left;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy);
  }

  .choice:active {
    transform: scale(0.97);
  }

  .choice:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  /* The chosen option: a raised cream pill, never amber (cleanup 3). */
  .choice.on {
    background: var(--raised);
    border-color: var(--hair-strong);
    box-shadow: var(--shadow-card);
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tick {
    display: grid;
    flex-shrink: 0;
  }

  .apply {
    width: 100%;
    min-height: 44px;
  }

  .swap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 16px;
    padding-top: 16px;
    border-top: 1px solid var(--hair);
  }

  .swap-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .swap-row .muted {
    margin: 0;
  }

  .grow {
    flex: 1;
    min-width: 0;
  }


  .ghost {
    flex-shrink: 0;
    min-height: 44px;
    white-space: nowrap;
  }

  .wide {
    width: 100%;
    margin-top: 12px;
  }
</style>
