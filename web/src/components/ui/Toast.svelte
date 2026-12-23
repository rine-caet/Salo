<script lang="ts">
  import { salo } from '../../lib/state.svelte';

  async function undo() {
    const fn = salo.toastUndo;
    salo.clearToast();
    await fn?.();
  }
</script>

<div class="toast-host" role="status" aria-live="polite">
  {#if salo.toastMsg}
    <div class="pill" class:interactive={salo.toastUndo !== null}>
      <span class="msg">{salo.toastMsg}</span>
      {#if salo.toastUndo}
        <button type="button" class="undo" onclick={undo}>Undo</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .toast-host {
    position: fixed;
    left: 16px;
    right: 16px;
    /* Above the bottom bar and the round (+) that sits on it. */
    bottom: calc(var(--nav-h) + var(--s-4) + var(--add-btn) + var(--s-3) + env(safe-area-inset-bottom, 0px));
    z-index: 60;
    display: flex;
    justify-content: center;
    pointer-events: none;
  }

  /* While a sheet is open the toast moves to the top, clear of its action buttons. */
  :global(body:has([aria-modal='true'])) .toast-host {
    bottom: auto;
    top: calc(16px + env(safe-area-inset-top, 0px));
    z-index: 80;
  }

  .pill {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    padding: 9px 16px;
    border-radius: 999px;
    border: 1px solid var(--hair-strong);
    background: var(--raised);
    color: var(--cream);
    box-shadow: var(--shadow-card);
    font-size: 13px;
    font-weight: 700;
    animation: toast-in var(--ease-cozy) both;
  }

  .pill.interactive {
    padding-right: 6px;
    pointer-events: auto;
  }

  .msg {
    min-width: 0;
    text-align: center;
    overflow-wrap: anywhere;
  }

  .undo {
    flex-shrink: 0;
    min-height: 44px;
    margin-block: -6px;
    padding: 0 12px;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: var(--cream);
    font: inherit;
    font-weight: 800;
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .undo:active {
    transform: scale(0.97);
  }

  .undo:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  @keyframes toast-in {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
</style>
