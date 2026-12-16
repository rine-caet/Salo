<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    title,
    count,
    action,
  }: {
    title: string;
    count?: number | string;
    action?: Snippet;
  } = $props();
</script>

<div class="head">
  <h2>
    {title}
    {#if count !== undefined && count !== ''}<span class="count tabular">{count}</span>{/if}
  </h2>
  {#if action}
    <div class="action">{@render action()}</div>
  {/if}
</div>

<style>
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-width: 0;
    margin: 0 0 8px;
  }

  h2 {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 17px;
    line-height: 1.3;
    color: var(--cream);
  }

  .count {
    margin-left: 6px;
    font-family: var(--font-sans);
    font-weight: 700;
    font-size: 14px;
    color: var(--muted);
  }

  .action {
    flex-shrink: 0;
  }
</style>
