<script lang="ts">
  // The shared `.salo-switch`, as an on/off switch with a 44px hit area.
  let {
    on,
    label,
    onToggle,
    disabled = false,
  }: {
    on: boolean;
    label: string;
    onToggle: () => void;
    disabled?: boolean;
  } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={on}
  aria-label={label}
  class="salo-switch hit"
  class:on
  {disabled}
  onclick={onToggle}
></button>

<style>
  /* 44 x 24 switch; the 1px border is outside the padding box, so -11px / -1px reach 44 x 44. */
  .hit::before {
    content: '';
    position: absolute;
    inset: -11px -1px;
  }

  .hit:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .hit:disabled {
    opacity: 0.55;
    cursor: default;
  }
</style>
