<script lang="ts">
  // Log a weigh-in: the number in the user's unit, pre-filled from the latest weigh-in, four
  // nudges and the screen's one sage button. Also used by the (+) sheet, with its own date.
  import { salo } from '../../lib/state.svelte';
  import { currentDay } from '../../lib/stores/today.svelte';
  import { weightStore } from '../../lib/stores/weight.svelte';
  import { formatWeight } from '../../lib/units';
  import {
    applyNudge,
    dayLabel,
    displayToKg,
    kgToDisplay,
    logDateFor,
    nudgesFor,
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

  function nudge(step: number) {
    if (value === null) return;
    setValue(applyNudge(value, step));
  }

  function stepLabel(step: number): string {
    return step > 0 ? `+${step}` : `−${Math.abs(step)}`;
  }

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
  <input
    id="{uid}-kg"
    class="salo-input num tabular"
    type="number"
    inputmode="decimal"
    min={bounds.min}
    max={bounds.max}
    step="0.1"
    placeholder={imperial ? '165.0' : '75.0'}
    bind:value={() => value, setValue}
  />
  <div class="nudges" role="group" aria-label="Adjust by">
    {#each nudgesFor(imperial) as step (step)}
      <button
        type="button"
        class="nudge tabular"
        aria-label="{step > 0 ? 'Add' : 'Subtract'} {Math.abs(step)} {unit}"
        disabled={value === null}
        onclick={() => nudge(step)}
      >
        {stepLabel(step)}
      </button>
    {/each}
  </div>
  <button type="submit" class="salo-btn-primary log" disabled={submitting}>Log</button>
</form>

<style>
  .quick {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-bottom: 20px;
  }

  .num {
    min-height: 48px;
    font-family: var(--font-display);
    font-size: 20px;
    font-weight: 700;
    text-align: center;
    /* No spinner arrows: the nudges do that job. */
    -moz-appearance: textfield;
    appearance: textfield;
  }

  .num::-webkit-inner-spin-button,
  .num::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  .nudges {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
  }

  .nudge {
    min-height: 44px;
    padding: 0 6px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: var(--raised);
    color: var(--cream);
    font: inherit;
    font-size: 14px;
    font-weight: 800;
    white-space: nowrap;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .nudge:active:not(:disabled) {
    transform: scale(0.97);
  }

  .nudge:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .nudge:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .log {
    width: 100%;
    min-height: 44px;
  }
</style>
