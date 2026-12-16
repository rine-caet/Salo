<script lang="ts">
  // The sync status under the top nav. It shows only for a sync slower than SLOW_SYNC_MS, a
  // failed one, or offline, and then takes its own room in the page, so it never covers a
  // control; a write that syncs at once shows nothing and moves nothing.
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

<div class="slot" aria-live="polite">
  {#if status}
    <button type="button" class="banner" onclick={() => salo.syncNow()}>
      <span class="icon"><Icon name="sync" size={16} /></span>
      <span class="status">{status.text}</span>
      {#if status.action}<span class="action">Sync now</span>{/if}
    </button>
  {/if}
</div>

<style>
  /* Between the nav and <main> (the scroller), so a banner stays at the top and pushes the page
     down instead of covering it. Empty, the slot has no height. */
  .slot {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
  }

  .banner {
    margin: 8px 16px 0;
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
