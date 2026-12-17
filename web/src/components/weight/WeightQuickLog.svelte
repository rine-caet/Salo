<script lang="ts">
  // Log a weigh-in: the number in the user's unit, pre-filled from the latest weigh-in, four
  // nudges and the screen's one sage button. Also used by the (+) sheet, with its own date.
  import { onDestroy } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { currentDay } from '../../lib/stores/today.svelte';
  import { weightStore } from '../../lib/stores/weight.svelte';
  import { formatWeight } from '../../lib/units';
  import {
    dayLabel,
    displayToKg,
    kgToDisplay,
    logDateFor,
    stepWeight,
    weightBounds,
    weightInBounds,
  } from '../../lib/weight';

  let { date, onLogged }: { date?: string; onLogged?: () => void } = $props();

  const uid = $props.id();
  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const unit = $derived(imperial ? 'lb' : 'kg');
  const bounds = $derived(weightBounds(imperial));
  const today = $derived(currentDay.value);
  const day = $derived(logDateFor(date, today));

  /** The weight the field starts from, in kg: the latest weigh-in, else the profile's. */
  const baseKg = $derived(weightStore.latestKg ?? salo.profile?.current_weight_kg ?? null);
  const prefill = $derived(baseKg === null ? null : kgToDisplay(baseKg, imperial));
  /** What the user typed or nudged to, in the unit it was typed in. */
  let typed = $state<{ v: number | null; imperial: boolean } | null>(null);
  const value = $derived(typed !== null && typed.imperial === imperial ? typed.v : prefill);
  let submitting = $state(false);

  function setValue(v: number | null | undefined) {
    typed = { v: typeof v === 'number' && Number.isFinite(v) ? v : null, imperial };
  }

  /** Hold a stepper 400 ms and it repeats in 0.5 steps; a quick tap steps 0.1. */
  const HOLD_MS = 400;
  const REPEAT_MS = 150;
  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  let repeatTimer: ReturnType<typeof setInterval> | undefined;
  let heldFired = false;

  function step(dir: 1 | -1, held: boolean) {
    if (value === null) return;
    setValue(stepWeight(value, held, dir));
  }

  function holdStart(dir: 1 | -1) {
    holdStop();
    heldFired = false;
    holdTimer = setTimeout(() => {
      heldFired = true;
      step(dir, true);
      repeatTimer = setInterval(() => step(dir, true), REPEAT_MS);
    }, HOLD_MS);
  }

  function holdStop() {
    clearTimeout(holdTimer);
    clearInterval(repeatTimer);
  }

  /** A tap (click) steps 0.1 unless the hold already stepped. Keyboard clicks have no pointerdown. */
  function onClick(dir: 1 | -1) {
    if (heldFired) {
      heldFired = false;
      return;
    }
    step(dir, false);
  }

  onDestroy(holdStop);

  function log(e: SubmitEvent) {
    e.preventDefault();
    if (submitting) return;
    const v = value;
    // The untouched pre-fill logs its own kg, so a pound value never drifts by rounding.
    const kg = v === null ? Number.NaN : v === prefill && baseKg !== null ? baseKg : displayToKg(v, imperial);
    if (!weightInBounds(kg)) {
      salo.toast('Enter a weight between 25 and 350 kg');
      return;
    }
    submitting = true;
    try {
      // Today as of this tap: a tab left open overnight must not log onto yesterday.
      weightStore.logWeight(kg, logDateFor(date, currentDay.refresh()));
      salo.toast(`Logged ${formatWeight(kg, imperial)}`);
      typed = null;
      onLogged?.();
    } finally {
      submitting = false;
    }
  }
</script>

<form class="quick" onsubmit={log} novalidate>
  <label class="salo-label" for="{uid}-kg">
    {day === today ? 'Today’s weight' : `Weight on ${dayLabel(day, today)}`} ({unit})
  </label>
  <div class="entry">
    <button
      type="button"
      class="step tabular"
      aria-label="Subtract 0.1 (hold for 0.5)"
      disabled={value === null}
      onpointerdown={() => holdStart(-1)}
      onpointerup={holdStop}
      onpointerleave={holdStop}
      onpointercancel={holdStop}
      oncontextmenu={(e) => e.preventDefault()}
      onclick={() => onClick(-1)}
    >
      −
    </button>
    <span class="field">
      <input
        id="{uid}-kg"
        class="salo-input salo-num num tabular"
        type="number"
        inputmode="decimal"
        min={bounds.min}
        max={bounds.max}
        step="0.1"
        placeholder={imperial ? '165.0' : '75.0'}
        bind:value={() => value, setValue}
      />
      <span class="unit">{unit}</span>
    </span>
    <button
      type="button"
      class="step tabular"
      aria-label="Add 0.1 (hold for 0.5)"
      disabled={value === null}
      onpointerdown={() => holdStart(1)}
      onpointerup={holdStop}
      onpointerleave={holdStop}
      onpointercancel={holdStop}
      oncontextmenu={(e) => e.preventDefault()}
      onclick={() => onClick(1)}
    >
      +
    </button>
    <button type="submit" class="salo-btn-primary log" disabled={submitting}>Log</button>
  </div>
  <p class="hint">Tap for 0.1 · hold for 0.5</p>
</form>

<style>
  .quick {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    margin-bottom: var(--s-4);
  }

  /* [−] [76.0 kg] [+] [Log] */
  .entry {
    display: grid;
    grid-template-columns: 44px minmax(0, 1fr) 44px auto;
    align-items: center;
    gap: var(--s-2);
  }

  .field {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
  }

  .num {
    padding-right: 36px;
    font-family: var(--font-display);
    font-size: var(--t-lg);
    font-weight: 700;
    text-align: center;
  }

  .unit {
    position: absolute;
    right: var(--s-3);
    font-size: var(--t-sm);
    font-weight: 700;
    color: var(--muted);
    pointer-events: none;
  }

  .step {
    min-width: 44px;
    min-height: 44px;
    border: 1px solid var(--hair-strong);
    border-radius: var(--r-control);
    background: transparent;
    color: var(--cream);
    font: inherit;
    font-size: var(--t-lg);
    font-weight: 800;
    touch-action: manipulation;
    user-select: none;
    cursor: pointer;
  }

  .step:active:not(:disabled) {
    background: var(--amber-soft);
  }

  .step:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .step:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .log {
    min-width: 64px;
  }

  .hint {
    margin: 0;
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--muted);
    text-align: center;
  }
</style>
