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
    onclick={onClick}
  >
    <span class="glyph" aria-hidden="true">
      <Icon name={open ? 'close' : 'plus'} size={26} />
    </span>
  </button>
{/if}

<style>
  /* Placed in the shell (the app's frame, which pads by the safe area), above the bar. */
  .add {
    position: absolute;
    right: var(--s-4);
    bottom: calc(var(--nav-h) + var(--s-4) + env(safe-area-inset-bottom, 0px));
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

  /* Over the (+) sheet, which covers the bar and sits at the foot of the window, 430px at
     most: above its backdrop, below the toast. */
  .add.open {
    position: fixed;
    right: calc(max(0px, (100% - 430px) / 2) + var(--s-4));
    bottom: calc(var(--s-5) + env(safe-area-inset-bottom, 0px));
    z-index: 55;
  }

  /* Wide screens: the bar is phone-width and centred in the frame; the sheet is a centred
     dialog with its own Close, so the × steps aside. */
  @media (min-width: 900px) {
    .add {
      right: calc((100% - 480px) / 2 + var(--s-4));
    }

    .add.open {
      display: none;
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
