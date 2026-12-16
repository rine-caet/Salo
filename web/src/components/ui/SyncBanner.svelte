<script lang="ts">
  // The sync status under the top nav. It floats over the page, so showing it never moves the
  // content; a write that syncs at once shows nothing at all.
  import { outboxStatus, SLOW_SYNC_MS } from '../../lib/outbox';
  import { salo } from '../../lib/state.svelte';
  import Icon from './Icon.svelte';

  // True once changes have waited online for SLOW_SYNC_MS.
  let slow = $state(false);
  const waiting = $derived(salo.online && salo.queuedCount > 0 && !salo.syncFailed);
  $effect(() => {
    if (!waiting) {
      slow = false;
      return;
    }
    const timer = setTimeout(() => (slow = true), SLOW_SYNC_MS);
    return () => clearTimeout(timer);
  });

  const status = $derived(
    outboxStatus({
      online: salo.online,
      queued: salo.queuedCount,
      syncing: salo.syncing,
      failed: salo.syncFailed,
      slow,
    }),
  );
</script>

<div class="anchor" aria-live="polite">
  {#if status}
    <button type="button" class="banner" onclick={() => salo.syncNow()}>
      <span class="icon"><Icon name="sync" size={16} /></span>
      <span class="status">{status.text}</span>
      {#if status.action}<span class="action">Sync now</span>{/if}
    </button>
  {/if}
</div>

<style>
  /* No height of its own: the banner hangs from it over the top of <main>, under the nav
     (z 20) and below sheets (z 50). */
  .anchor {
    position: relative;
    z-index: 15;
    flex-shrink: 0;
    height: 0;
  }

  .banner {
    position: absolute;
    top: 8px;
    left: 16px;
    right: 16px;
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 0 14px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: var(--raised);
    box-shadow: var(--shadow-card);
    color: var(--cream);
    font: inherit;
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .banner:active {
    transform: scale(0.97);
  }

  .banner:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .icon {
    flex-shrink: 0;
    color: var(--muted);
  }

  .status {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
  }

  .action {
    flex-shrink: 0;
    font-weight: 800;
    color: var(--sage-ink);
  }
</style>
