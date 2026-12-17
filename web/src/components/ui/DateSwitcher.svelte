<script lang="ts">
  import { dayStepperLabel, shiftIsoDate } from '../../lib/units';
  import Icon from './Icon.svelte';

  let {
    date,
    onChange,
    today,
    max,
  }: {
    date: string;
    onChange: (iso: string) => void;
    today: string;
    /** The last day Next may reach (e.g. today); none when omitted. */
    max?: string;
  } = $props();

  const label = $derived(dayStepperLabel(date, today));
</script>

<div class="switcher">
  <button
    type="button"
    class="step"
    aria-label="Previous day"
    onclick={() => onChange(shiftIsoDate(date, -1))}
  >
    <Icon name="chevron-left" size={18} />
  </button>
  <div class="label" class:now={date === today} aria-live="polite">{label}</div>
  <button
    type="button"
    class="step"
    aria-label="Next day"
    disabled={max !== undefined && date >= max}
    onclick={() => onChange(shiftIsoDate(date, 1))}
  >
    <Icon name="chevron-right" size={18} />
  </button>
</div>

<style>
  /* A full-width row: chevrons at the edges, the day centred; no pill, no box. */
  .switcher {
    display: flex;
    align-items: center;
    justify-content: space-between;
    width: 100%;
  }

  .step {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 44px;
    height: 44px;
    padding: 0;
    border: none;
    border-radius: var(--r-control);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy);
  }

  .step:active {
    transform: scale(0.97);
    background: var(--raised);
  }

  .step:disabled {
    opacity: 0.35;
    cursor: default;
  }

  .step:disabled:active {
    transform: none;
    background: transparent;
  }

  .step:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .label {
    flex: 1;
    min-width: 0;
    padding: 0 var(--s-1);
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--font-display);
    font-weight: 700;
    font-size: var(--t-md);
    color: var(--cream);
  }

  .label.now {
    color: var(--amber-ink, var(--amber));
  }
</style>
