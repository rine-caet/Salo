<script lang="ts">
  import type { Snippet } from 'svelte';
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
</script>

{#if open}
  <div
    class="backdrop"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    onclick={(e) => {
      if (e.target === e.currentTarget) onClose();
    }}
    onkeydown={(e) => {
      if (e.key === 'Escape') onClose();
    }}
  >
    <div class="sheet">
      <div class="head">
        <h2>{title}</h2>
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
    display: flex;
    flex-direction: column;
    width: 100%;
    max-width: 430px;
    max-height: 88dvh;
    overflow: hidden;
    padding: 16px 16px calc(24px + env(safe-area-inset-bottom, 0px));
    border-top: 1px solid var(--hair-strong);
    border-radius: 22px 22px 0 0;
    background: var(--card);
    box-shadow: var(--shadow-card);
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
      border-radius: 22px;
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
