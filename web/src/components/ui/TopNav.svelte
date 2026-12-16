<script lang="ts">
  import { navTabs, type TabId } from '../../lib/appearance';
  import Icon from './Icon.svelte';

  let {
    active,
    nutritionOnly,
    onSelect,
    onAdd,
  }: {
    active: TabId;
    nutritionOnly: boolean;
    onSelect: (t: TabId) => void;
    onAdd: () => void;
  } = $props();

  const LABELS: Record<TabId, string> = {
    workout: 'Workout',
    diet: 'Diet',
    weight: 'Weight',
    plan: 'Plan',
    hero: 'Hero',
    settings: 'Settings',
  };

  // Workout, Diet, Weight, (+), then the rest (Plan, Hero, Settings).
  const cells = $derived.by(() => {
    const tabs = navTabs(nutritionOnly);
    return [...tabs.slice(0, 3), 'add' as const, ...tabs.slice(3)];
  });
</script>

<nav class="topnav" aria-label="Primary" style="--cols: {cells.length}">
  {#each cells as cell (cell)}
    {#if cell === 'add'}
      <button type="button" class="cell" aria-label="Add" title="Add" onclick={onAdd}>
        <span class="plus"><Icon name="plus" size={16} /></span>
      </button>
    {:else}
      <button
        type="button"
        class="cell"
        class:on={active === cell}
        aria-label={LABELS[cell]}
        title={LABELS[cell]}
        aria-current={active === cell ? 'page' : undefined}
        onclick={() => onSelect(cell)}
      >
        <span class="glyph"><Icon name={cell} size={22} active={active === cell} /></span>
      </button>
    {/if}
  {/each}
</nav>

<style>
  .topnav {
    position: relative;
    z-index: 20;
    flex-shrink: 0;
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    align-items: center;
    padding: 6px 8px;
    border-bottom: 1px solid var(--hair);
    background: color-mix(in srgb, var(--canvas) 80%, transparent);
    -webkit-backdrop-filter: blur(10px);
    backdrop-filter: blur(10px);
  }

  .cell {
    display: grid;
    place-items: center;
    width: 100%;
    min-width: 44px;
    height: 44px;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .cell:active {
    transform: scale(0.97);
  }

  .cell:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
    border-radius: 999px;
  }

  .glyph {
    display: grid;
    place-items: center;
    width: 40px;
    height: 34px;
    border-radius: 999px;
    transition:
      background-color var(--ease-cozy),
      color var(--ease-cozy);
  }

  .on {
    color: var(--amber-ink, var(--amber));
  }

  .on .glyph {
    background: var(--amber-soft);
  }

  .plus {
    display: grid;
    place-items: center;
    width: 40px;
    height: 30px;
    border-radius: 999px;
    background: var(--sage-btn);
    color: var(--on-sage);
    box-shadow: var(--shadow-card);
  }
</style>
