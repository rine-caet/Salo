<script lang="ts">
  import type { Snippet } from 'svelte';
  import { FOCUSABLE, trapTab } from '../lib/focusTrap';
  import Icon from './ui/Icon.svelte';

  let {
    open,
    title,
    onClose,
    children,
  }: {
    open: boolean;
    title: string;
    onClose: () => void;
    children: Snippet;
  } = $props();

  const titleId = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  // The element focused before the sheet opened (the (+) button, a row): focus returns to it.
  let returnTo: HTMLElement | null = null;

  // Runs before the sheet is drawn, while the opener still has focus.
  $effect.pre(() => {
    if (open) returnTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  });

  // On open: focus moves into the sheet, unless something in it took focus already. On close:
  // focus goes back to the opener if it is still on the page.
  $effect(() => {
    const el = sheet;
    if (!open || !el) return;
    queueMicrotask(() => {
      if (el.isConnected && !el.contains(document.activeElement)) {
        (el.querySelector<HTMLElement>(FOCUSABLE) ?? el).focus({ preventScroll: true });
      }
    });
    return () => {
      const back = returnTo;
      returnTo = null;
      if (back?.isConnected) back.focus({ preventScroll: true });
    };
  });

  function onKeydown(e: KeyboardEvent) {
    // Esc while an IME composes cancels the composition, not the sheet.
    if (e.isComposing) return;
    if (e.key === 'Escape') {
      e.stopPropagation();
      onClose();
      return;
    }
    if (e.key !== 'Tab' || !sheet) return;
    // Tab and Shift+Tab stay inside the sheet.
    const items = [...sheet.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((x) => x.getClientRects().length > 0);
    const next = trapTab(items.length, items.indexOf(document.activeElement as HTMLElement), e.shiftKey);
    if (next === null) return;
    e.preventDefault();
    (items[next] ?? sheet).focus();
  }
</script>

{#if open}
  <div
    class="backdrop"
    role="presentation"
    onclick={(e) => {
      if (e.target === e.currentTarget) onClose();
    }}
    onkeydown={onKeydown}
  >
    <div class="sheet" bind:this={sheet} role="dialog" aria-modal="true" aria-labelledby={titleId} tabindex="-1">
      <div class="head">
        <h2 id={titleId}>{title}</h2>
        <button type="button" class="close" onclick={onClose} aria-label="Close">
          <Icon name="close" size={18} />
        </button>
      </div>
      <div class="body">
        {@render children()}
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    background: rgba(0, 0, 0, 0.45);
    animation: backdrop-in var(--ease-cozy) both;
  }

  .sheet {
    outline: none;
    display: flex;
    flex-direction: column;
    width: 100%;
    max-width: 430px;
    max-height: 88dvh;
    overflow: hidden;
    padding: 16px 16px calc(24px + env(safe-area-inset-bottom, 0px));
    border-top: 1px solid var(--hair-strong);
    border-radius: 24px 24px 0 0;
    background: var(--card);
    box-shadow: 0 -8px 24px rgba(0, 0, 0, 0.4);
    animation: sheet-up var(--ease-cozy) both;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
  }

  h2 {
    min-width: 0;
    margin: 0;
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 18px;
    color: var(--cream);
  }

  .close {
    position: relative;
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: var(--raised);
    color: var(--cream);
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  /* 40px pill, 44px hit area */
  .close::after {
    content: '';
    position: absolute;
    inset: -3px;
  }

  .close:active {
    transform: scale(0.97);
  }

  .close:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .body {
    flex: 1;
    overflow-y: auto;
    padding-right: 2px;
  }

  @media (min-width: 900px) {
    .backdrop {
      align-items: center;
    }
    .sheet {
      max-width: 480px;
      padding-bottom: 24px;
      border: 1px solid var(--hair-strong);
      border-radius: 24px;
      animation-name: sheet-fade;
    }
  }

  @keyframes backdrop-in {
    from {
      opacity: 0;
    }
  }

  @keyframes sheet-up {
    from {
      transform: translateY(100%);
    }
  }

  @keyframes sheet-fade {
    from {
      opacity: 0;
      transform: translateY(12px);
    }
  }
</style>
