<script lang="ts">
  // The logger's Pantry mode: one search over the pantry, Salo's catalog and (on request) the
  // online databases; with no query, recent foods and the whole pantry. A row opens the portion step.
  import { filterPantry, portionKcal, rowMeta } from '../../lib/pantry';
  import { pantry, readFailure } from '../../lib/stores/pantry.svelte';
  import { salo } from '../../lib/state.svelte';
  import type { FoodDto } from '../../lib/types';
  import type { PantryKind } from '../../lib/types/diet';
  import Icon from '../ui/Icon.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';

  let {
    onPick,
    onNew,
  }: {
    onPick: (food: FoodDto) => void;
    onNew: (kind: 'food' | 'recipe' | 'link') => void;
  } = $props();

  const uid = $props.id();

  let query = $state('');
  let newOpen = $state(false);
  let dishes = $state.raw<FoodDto[]>([]);
  let searching = $state(false);
  /** Online results for the current query; null until "Search online" runs. */
  let online = $state.raw<FoodDto[] | null>(null);
  let searchingOnline = $state(false);

  const q = $derived(query.trim());
  const pantryHits = $derived(filterPantry(pantry.items, q));
  const dishRows = $derived.by(() => {
    const listed = new Set(pantryHits.map((i) => i.food.id));
    return dishes.filter((f) => !listed.has(f.id));
  });

  // Salo's catalog, 220 ms after typing stops; a newer query drops an older answer.
  $effect(() => {
    const term = q;
    online = null;
    searchingOnline = false;
    if (!term) {
      dishes = [];
      searching = false;
      return;
    }
    searching = true;
    let live = true;
    const timer = setTimeout(async () => {
      const found = await pantry.searchCatalog(term);
      if (!live) return;
      dishes = found;
      searching = false;
    }, 220);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  });

  async function searchOnline() {
    const term = q;
    if (term.length < 2) {
      salo.toast('Type at least 2 characters to search online');
      return;
    }
    searchingOnline = true;
    try {
      const found = await pantry.searchOnline(term);
      if (term === q) online = found;
    } catch (err) {
      salo.toast(readFailure(err, 'Online search'));
    } finally {
      if (term === q) searchingOnline = false;
    }
  }
</script>

{#snippet rows(list: { food: FoodDto; kind?: PantryKind }[])}
  <ul class="rows">
    {#each list as r (`${r.kind ?? ''}:${r.food.id}`)}
      <li>
        <button type="button" class="row" onclick={() => onPick(r.food)}>
          <span class="text">
            <span class="name">{r.food.name}</span>
            <span class="meta">{rowMeta(r.food, r.kind)}</span>
          </span>
          <span class="kcal tabular">{portionKcal(r.food).toLocaleString()}</span>
        </button>
      </li>
    {/each}
  </ul>
{/snippet}

<div class="pane">
  <div class="search-row">
    <div class="search">
      <label class="sr-only" for="{uid}-q">Search foods</label>
      <span class="search-icon"><Icon name="search" size={18} /></span>
      <input
        id="{uid}-q"
        class="salo-input"
        type="search"
        placeholder="Search foods"
        autocomplete="off"
        bind:value={query}
      />
    </div>
    <button
      type="button"
      class="salo-btn-secondary pill"
      aria-expanded={newOpen}
      onclick={() => (newOpen = !newOpen)}
    >
      <Icon name="plus" size={16} />
      New
    </button>
  </div>

  {#if newOpen}
    <div class="choices" role="group" aria-label="New">
      <button type="button" class="salo-btn-secondary pill" onclick={() => onNew('food')}>Food</button>
      <button type="button" class="salo-btn-secondary pill" onclick={() => onNew('recipe')}>Recipe</button>
      <button type="button" class="salo-btn-secondary pill" onclick={() => onNew('link')}>
        From a link
      </button>
    </div>
  {/if}

  {#if !q}
    {#if pantry.recent.length > 0}
      <section>
        <SectionHeading title="Recent" count={pantry.recent.length} />
        {@render rows(pantry.recent.map((food) => ({ food })))}
      </section>
    {/if}
    <section>
      <SectionHeading title="Pantry" count={pantry.items.length} />
      {#if pantry.items.length > 0}
        {@render rows(pantry.items)}
      {:else}
        <p class="muted">Nothing in your pantry yet.</p>
      {/if}
    </section>
  {:else}
    {#if pantryHits.length > 0}
      <section>
        <SectionHeading title="Pantry" count={pantryHits.length} />
        {@render rows(pantryHits)}
      </section>
    {/if}
    <section>
      <SectionHeading title="Salo dishes" count={searching ? undefined : dishRows.length} />
      {#if searching}
        <p class="muted">Searching…</p>
      {:else if dishRows.length > 0}
        {@render rows(dishRows.map((food) => ({ food })))}
      {:else}
        <p class="muted">No matches</p>
      {/if}
    </section>
    <section>
      <SectionHeading title="Online" count={online === null ? undefined : online.length} />
      {#if searchingOnline}
        <p class="muted">Searching…</p>
      {:else if online === null}
        <button type="button" class="row" onclick={searchOnline}>
          <span class="text">
            <span class="name">Search online</span>
            <span class="meta">Open Food Facts and USDA</span>
          </span>
          <span class="go"><Icon name="search" size={18} /></span>
        </button>
      {:else if online.length > 0}
        {@render rows(online.map((food) => ({ food })))}
      {:else}
        <p class="muted">No matches</p>
      {/if}
    </section>
  {/if}
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .search-row {
    display: flex;
    gap: 8px;
  }

  .search {
    position: relative;
    flex: 1;
    min-width: 0;
  }

  .search-icon {
    position: absolute;
    top: 50%;
    left: 12px;
    display: grid;
    color: var(--muted);
    transform: translateY(-50%);
    pointer-events: none;
  }

  .search .salo-input {
    min-height: 44px;
    padding-left: 38px;
  }

  .pill {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-height: 44px;
    padding: 0 16px;
    white-space: nowrap;
  }

  .pill[aria-expanded='true'] {
    background: var(--raised);
    box-shadow: var(--shadow-card);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: -4px;
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows li + li {
    border-top: 1px solid var(--hair-strong);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 56px;
    padding: 10px 2px;
    border: none;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: opacity var(--ease-snappy);
  }

  .row:active {
    opacity: 0.72;
  }

  .row:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
    border-radius: var(--r-well);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 14.5px;
    font-weight: 700;
    color: var(--cream);
  }

  .meta {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .kcal {
    flex-shrink: 0;
    font-size: 14.5px;
    font-weight: 800;
    color: var(--cream);
  }

  .go {
    display: grid;
    flex-shrink: 0;
    color: var(--sage-ink);
  }

  .muted {
    margin: 0 0 4px;
    font-size: 14px;
    color: var(--muted);
  }
</style>
