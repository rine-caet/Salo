<script lang="ts">
  // The seven weekday toggles, Monday first (spec 8.3), on a routine row and in its editor.
  // A chosen day is a raised cream pill, never amber (cleanup 3).
  import { MONDAY_FIRST, WEEKDAY_LETTER, WEEKDAY_NAME } from '../../lib/workout';

  let {
    days,
    label,
    onToggle,
  }: { days: number[]; label: string; onToggle: (weekday: number) => void } = $props();
</script>

<div class="days" role="group" aria-label={label}>
  {#each MONDAY_FIRST as d (d)}
    {@const on = days.includes(d)}
    <button
      type="button"
      class="day"
      class:on
      aria-pressed={on}
      aria-label={WEEKDAY_NAME[d]}
      onclick={() => onToggle(d)}
    >
      {WEEKDAY_LETTER[d]}
    </button>
  {/each}
</div>

<style>
  /* Seven pills that fit 360px: at least 36px each, never wider than a thumb needs. */
  .days {
    display: grid;
    grid-template-columns: repeat(7, minmax(36px, 1fr));
    gap: 6px;
    max-width: 400px;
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

  /*
   * Hit areas 44px tall (5px beyond the 34px padding box) that tile the row: neighbours split
   * each 6px gap, so a tap between two pills still lands on one, and the end pills stop at the
   * row's edge, so a sheet never scrolls sideways. The split leans toward the ends, so each area
   * is its pill plus at least 5px: 44px wide from a 39px pill, the 360px editor's size.
   */
  .day::after {
    content: '';
    position: absolute;
    inset: -5px -4px;
  }

  .day:nth-child(1)::after {
    right: -6px;
    left: -1px;
  }

  .day:nth-child(2)::after {
    right: -5px;
    left: -2px;
  }

  .day:nth-child(3)::after {
    left: -3px;
  }

  .day:nth-child(5)::after {
    right: -3px;
  }

  .day:nth-child(6)::after {
    right: -2px;
    left: -5px;
  }

  .day:nth-child(7)::after {
    right: -1px;
    left: -6px;
  }

  .day:active {
    transform: scale(0.97);
  }

  .day:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .day.on {
    background: var(--raised);
    color: var(--cream);
    box-shadow: var(--shadow-card);
  }
</style>
