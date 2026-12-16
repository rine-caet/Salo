<script lang="ts">
  // One tag as a toggle: a 44px-high button around a 36px pill, raised cream when selected.
  // Used for the Quests tag filter and the quest sheet's tag picker; the parent lays the row out.
  let {
    label,
    selected,
    onclick,
  }: {
    label: string;
    selected: boolean;
    onclick: () => void;
  } = $props();
</script>

<button type="button" class="chip" aria-pressed={selected} {onclick}>
  <span class="pill">{label}</span>
</button>

<style>
  /* The button is the full-height target; flex-shrink keeps it whole inside a scroller. */
  .chip {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    min-height: 44px;
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    cursor: pointer;
  }

  .pill {
    display: inline-flex;
    align-items: center;
    height: 36px;
    padding: 0 14px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    color: color-mix(in srgb, var(--cream) 70%, var(--muted));
    font-size: 13px;
    font-weight: 700;
    white-space: nowrap;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy),
      color var(--ease-cozy);
  }

  .chip[aria-pressed='true'] .pill {
    background: var(--raised);
    color: var(--cream);
  }

  .chip:active .pill {
    transform: scale(0.97);
  }

  .chip:focus-visible {
    outline: none;
  }

  .chip:focus-visible .pill {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }
</style>
