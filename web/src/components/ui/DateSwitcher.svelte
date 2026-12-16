<script lang="ts">
  import { formatFriendlyDate, shiftIsoDate } from '../../lib/units';
  import Icon from './Icon.svelte';

  let {
    date,
    onChange,
    today,
  }: {
    date: string;
    onChange: (iso: string) => void;
    today: string;
  } = $props();

  const label = $derived(formatFriendlyDate(date, today));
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
    onclick={() => onChange(shiftIsoDate(date, 1))}
  >
    <Icon name="chevron-right" size={18} />
  </button>
</div>

<style>
  .switcher {
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    border-radius: 999px;
    border: 1px solid var(--hair);
    background: var(--card);
  }

  .step {
    display: grid;
    place-items: center;
    flex-shrink: 0;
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

  .step:active {
    transform: scale(0.97);
    background: var(--raised);
  }

  .step:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .label {
    min-width: 92px;
    padding: 0 4px;
    text-align: center;
    white-space: nowrap;
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 14px;
    color: var(--cream);
  }

  .label.now {
    color: var(--amber-ink, var(--amber));
  }
</style>
