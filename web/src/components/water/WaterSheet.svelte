<script lang="ts">
  // The water sheet: today's total against the goal, three quick sizes, any other amount, and
  // today's entries with Remove. Rules and sizes live in lib/water.ts; writes go through the
  // water store and the outbox.
  import { untrack } from 'svelte';
  import { currentDay } from '../../lib/currentDay.svelte';
  import { salo } from '../../lib/state.svelte';
  import { water } from '../../lib/stores/water.svelte';
  import {
    BOTTLE_ML,
    CUP_ML,
    MAX_ENTRY_ML,
    entryTime,
    litres,
    validEntryMl,
    waterProgressText,
  } from '../../lib/water';
  import ModalSheet from '../ModalSheet.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import IconButton from '../workout/IconButton.svelte';

  let { open, onClose }: { open: boolean; onClose: () => void } = $props();

  const uid = $props.id();
  const today = $derived(currentDay.value);
  const goal = $derived(salo.preferences.water_goal_ml);
  const glass = $derived(salo.preferences.glass_ml);
  const total = $derived(water.totalFor(today));
  const entries = $derived(water.entriesFor(today));
  const filled = $derived(goal > 0 ? Math.min(1, total / goal) : 0);

  let other = $state<number | null>(null);
  const otherValid = $derived(other !== null && validEntryMl(other));

  // Loads when the sheet opens or the day turns; the reply itself must not re-run this.
  $effect(() => {
    if (!open) return;
    const day = today;
    untrack(() => void water.load(day));
  });

  function add(ml: number) {
    water.add(ml, today);
  }

  function addOther() {
    if (other === null || !validEntryMl(other)) return;
    add(other);
    other = null;
  }

  function remove(id: string, ml: number) {
    const undo = water.removeLater(id, today);
    salo.toast(`Removed ${ml} ml`, { undo });
  }

  // The glass: 40 wide, 56 tall; the water rises from the base towards the rim.
  const GLASS_TOP = 6;
  const GLASS_BOTTOM = 52;
  const level = $derived(GLASS_BOTTOM - (GLASS_BOTTOM - GLASS_TOP) * filled);
</script>

<ModalSheet {open} title="Water" onClose={onClose}>
  <div class="water">
    <div class="headline">
      <svg class="glass" viewBox="0 0 40 56" width="40" height="56" aria-hidden="true">
        <defs>
          <clipPath id="{uid}-glass">
            <path d="M5 6h30l-3.5 44a2.5 2.5 0 0 1-2.5 2.3H11a2.5 2.5 0 0 1-2.5-2.3Z" />
          </clipPath>
        </defs>
        <path class="glass-empty" d="M5 6h30l-3.5 44a2.5 2.5 0 0 1-2.5 2.3H11a2.5 2.5 0 0 1-2.5-2.3Z" />
        <rect
          class="glass-water"
          x="0"
          y={level}
          width="40"
          height={56 - level}
          clip-path="url(#{uid}-glass)"
        />
        <path class="glass-rim" d="M5 6h30l-3.5 44a2.5 2.5 0 0 1-2.5 2.3H11a2.5 2.5 0 0 1-2.5-2.3Z" />
      </svg>
      <div>
        <p class="total tabular">{litres(total)} / {litres(goal)} L</p>
        <p class="progress" aria-live="polite">{waterProgressText(total, goal, glass)}</p>
      </div>
    </div>

    <div class="quick">
      <button type="button" class="salo-btn-secondary size" onclick={() => add(CUP_ML)}>
        <span class="amount tabular">+{CUP_ML} ml</span>
        <span class="kind">Cup</span>
      </button>
      <button type="button" class="salo-btn-primary size main" onclick={() => add(glass)}>
        <span class="amount tabular">+{glass} ml</span>
        <span class="kind">Glass</span>
      </button>
      <button type="button" class="salo-btn-secondary size" onclick={() => add(BOTTLE_ML)}>
        <span class="amount tabular">+{BOTTLE_ML} ml</span>
        <span class="kind">Bottle</span>
      </button>
    </div>

    <form
      class="other"
      onsubmit={(e) => {
        e.preventDefault();
        addOther();
      }}
    >
      <label class="salo-label" for="{uid}-other">Other amount</label>
      <div class="other-row">
        <input
          id="{uid}-other"
          class="salo-input salo-num"
          type="number"
          inputmode="numeric"
          min="1"
          max={MAX_ENTRY_ML}
          step="1"
          placeholder="ml"
          bind:value={other}
        />
        <span class="unit">ml</span>
        <button type="submit" class="salo-btn-primary" disabled={!otherValid}>Add</button>
      </div>
    </form>

    <section class="today" aria-label="Today's water">
      <SectionHeading title="Today" />
      {#if entries.length === 0}
        <p class="note">Nothing logged yet today.</p>
      {:else}
        <ul class="list">
          {#each entries as e (e.id)}
            <li class="row">
              <span class="time tabular">{entryTime(e.created_at)}</span>
              <span class="ml tabular">{e.ml} ml</span>
              <IconButton icon="trash" label="Remove" onclick={() => remove(e.id, e.ml)} />
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <p class="note">Goal and glass size live in Settings › Targets.</p>
  </div>
</ModalSheet>

<style>
  .water {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
  }

  .headline {
    display: flex;
    align-items: center;
    gap: var(--s-4);
  }

  .glass {
    flex-shrink: 0;
  }

  .glass-empty {
    fill: var(--teal-soft);
  }

  .glass-water {
    fill: var(--teal);
    transition: y var(--ease-cozy), height var(--ease-cozy);
  }

  .glass-rim {
    fill: none;
    stroke: var(--teal-ink);
    stroke-width: 2;
    stroke-linejoin: round;
  }

  .total {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 700;
  }

  .progress {
    margin: 0;
    font-size: var(--t-sm);
    color: var(--muted);
  }

  .quick {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--s-2);
  }

  .size {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s-1);
    padding: var(--s-3) var(--s-2);
  }

  .main {
    background: var(--teal-btn);
    box-shadow: inset 0 1px 0 color-mix(in srgb, var(--teal-btn) 70%, white);
  }

  .amount {
    font-size: var(--t-sm);
    font-weight: 800;
  }

  .kind {
    font-size: var(--t-xs);
    font-weight: 600;
  }

  .other {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }

  .other-row {
    display: flex;
    align-items: center;
    gap: var(--s-2);
  }

  .other-row input {
    flex: 1;
    min-width: 0;
  }

  .unit {
    font-size: var(--t-sm);
    color: var(--muted);
  }

  .today {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
  }

  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    padding: var(--s-1) 0;
    border-bottom: 1px solid var(--hair);
  }

  .row:last-child {
    border-bottom: none;
  }

  .time {
    min-width: 3.5em;
    font-size: var(--t-sm);
    color: var(--muted);
  }

  .ml {
    flex: 1;
    font-size: var(--t-md);
    font-weight: 700;
  }

  .note {
    margin: 0;
    font-size: var(--t-sm);
    color: var(--muted);
  }

  @media (prefers-reduced-motion: reduce) {
    .glass-water {
      transition: none;
    }
  }
</style>
