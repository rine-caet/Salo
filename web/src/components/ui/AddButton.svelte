<script lang="ts">
  // The round (+) at the bottom right, above the bar, inside the phone-width column. It opens
  // the (+) sheet; while the sheet is open it sits over the sheet as ×, which closes it. It hides
  // with the bar (keyboard open, or a text field focused), so it never covers a field.
  import Icon from './Icon.svelte';

  let { open, hidden = false, onClick }: { open: boolean; hidden?: boolean; onClick: () => void } = $props();
</script>

{#if open || !hidden}
  <button
    type="button"
    class="add"
    class:open
    aria-label={open ? 'Close' : 'Add'}
    aria-expanded={open}
    onclick={onClick}
  >
    <span class="glyph" aria-hidden="true">
      <Icon name={open ? 'close' : 'plus'} size={26} />
    </span>
  </button>
{/if}

<style>
  .add {
    position: fixed;
    right: var(--s-4);
    bottom: calc(var(--nav-h) + var(--s-4));
    z-index: 30;
    display: grid;
    place-items: center;
    width: var(--add-btn);
    height: var(--add-btn);
    padding: 0;
    border: none;
    border-radius: 50%;
    background: var(--sage-btn);
    box-shadow: var(--shadow-card);
    color: var(--on-sage);
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  /* Over the (+) sheet, which covers the bar: above its backdrop, below the toast. */
  .add.open {
    bottom: var(--s-5);
    z-index: 55;
  }

  @media (min-width: 900px) {
    .add {
      right: calc((100% - 480px) / 2 + var(--s-4));
    }
  }

  .glyph {
    display: grid;
    transition: transform var(--ease-snappy);
  }

  .open .glyph {
    transform: rotate(90deg);
  }

  .add:active {
    transform: scale(0.96);
  }

  .add:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  @media (prefers-reduced-motion: reduce) {
    .add,
    .glyph {
      transition: none;
    }
  }
</style>
