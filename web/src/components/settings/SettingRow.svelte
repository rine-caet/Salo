<script lang="ts">
  import type { Snippet } from 'svelte';

  // One Settings row on the canvas: the label (and an optional muted hint) on the left, the
  // control on the right. `stack` puts the control under a field label instead, for wide inputs.
  let {
    label,
    hint,
    forId,
    stack = false,
    children,
  }: {
    label: string;
    hint?: string;
    /** The id of the input or select this label names. */
    forId?: string;
    stack?: boolean;
    children: Snippet;
  } = $props();
</script>

<div class="row" class:stack>
  <div class="text">
    {#if forId}
      <label class:name={!stack} class:salo-label={stack} for={forId}>{label}</label>
    {:else}
      <span class:name={!stack} class:salo-label={stack}>{label}</span>
    {/if}
    {#if hint}<span class="hint">{hint}</span>{/if}
  </div>
  <div class="control">{@render children()}</div>
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 52px;
    padding: 8px 0;
  }

  /* Rows of other SettingRow instances: Svelte cannot see them from here, hence :global. */
  .row + :global(.row) {
    border-top: 1px solid var(--hair);
  }

  .text {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .name {
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
  }

  .hint {
    font-size: 13px;
    line-height: 1.35;
    color: var(--muted);
  }

  .control {
    display: flex;
    flex: 0 1 auto;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    min-width: 0;
  }

  .stack {
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
  }

  .stack .control {
    justify-content: stretch;
  }
</style>
