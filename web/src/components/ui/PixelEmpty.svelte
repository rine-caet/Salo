<!-- An empty state with small pixel art (the one place besides the hero and shop that uses it). -->
<script lang="ts">
  let { art, title, body }: { art: 'board' | 'planner'; title: string; body: string } = $props();
</script>

<div class="empty">
  <svg
    class="art"
    viewBox="0 0 16 16"
    width="64"
    height="64"
    shape-rendering="crispEdges"
    aria-hidden="true"
  >
    {#if art === 'board'}
      <!-- posts and frame -->
      <rect x="3" y="13" width="2" height="3" fill="var(--hair-strong)" />
      <rect x="11" y="13" width="2" height="3" fill="var(--hair-strong)" />
      <rect x="1" y="1" width="14" height="12" fill="var(--amber)" opacity="0.55" />
      <rect x="2" y="2" width="12" height="10" fill="var(--raised)" />
      <!-- pinned note -->
      <rect x="5" y="4" width="6" height="6" fill="var(--cream)" />
      <rect x="6" y="6" width="4" height="1" fill="var(--muted)" />
      <rect x="6" y="8" width="3" height="1" fill="var(--muted)" />
      <rect x="7" y="3" width="2" height="2" fill="var(--terra)" />
    {:else}
      <rect x="2" y="2" width="12" height="13" fill="var(--cream)" />
      <rect x="2" y="2" width="12" height="3" fill="var(--terra)" />
      <rect x="4" y="1" width="1" height="3" fill="var(--hair-strong)" />
      <rect x="11" y="1" width="1" height="3" fill="var(--hair-strong)" />
      {#each [0, 1, 2] as r (r)}
        {#each [0, 1, 2] as c (c)}
          <rect x={4 + c * 3} y={7 + r * 3} width="2" height="2" fill="var(--muted)" opacity="0.6" />
        {/each}
      {/each}
      <rect x="10" y="10" width="2" height="2" fill="var(--sage)" />
    {/if}
  </svg>
  <p class="title">{title}</p>
  <p class="body">{body}</p>
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s-1);
    padding: var(--s-4) var(--s-2);
    text-align: center;
  }

  .art {
    margin-bottom: var(--s-1);
  }

  .title {
    margin: 0;
    font-size: var(--t-md);
    font-weight: 700;
    color: var(--cream);
  }

  .body {
    margin: 0;
    max-width: 28ch;
    font-size: var(--t-sm);
    color: var(--muted);
  }
</style>
