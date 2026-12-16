<script lang="ts">
  // Hero › Gear Shop: the catalog, with buy, equip and unequip. Buying is online-only because the
  // gold balance is the server's; equipping is offline-first like every other look change.
  import { getShopItemIconGrid } from '../../lib/pixelHero';
  import { salo } from '../../lib/state.svelte';
  import { heroStore } from '../../lib/stores/hero.svelte';
  import type { PixelShopItem } from '../../lib/types';
  import Icon from '../ui/Icon.svelte';
  import Segmented from '../ui/Segmented.svelte';

  type Filter = 'all' | 'hat' | 'outfit' | 'accessory' | 'pet';

  const FILTERS: { value: Filter; label: string }[] = [
    { value: 'all', label: 'All' },
    { value: 'hat', label: 'Hats' },
    { value: 'outfit', label: 'Outfits' },
    { value: 'accessory', label: 'Props' },
    { value: 'pet', label: 'Pets' },
  ];

  let filter = $state<Filter>('all');
  let buyingId = $state<string | null>(null);

  const profile = $derived(salo.heroProfile);
  const coins = $derived(profile?.coins ?? 0);
  // The starting tunic counts as owned even on an old cache without the list.
  const unlocked = $derived(new Set(profile?.unlocked_items ?? ['adventurer_tunic']));
  const items = $derived(
    filter === 'all' ? salo.shopCatalog : salo.shopCatalog.filter((item) => item.slot === filter),
  );

  function isEquipped(item: PixelShopItem): boolean {
    const p = profile;
    if (!p) return false;
    switch (item.slot) {
      case 'outfit':
        return p.outfit === item.id;
      case 'hat':
        return p.hat === item.id;
      case 'accessory':
        return p.accessory === item.id;
      case 'pet':
        return p.pet === item.id;
      default:
        return false;
    }
  }

  /** Equip (`on`) or take off an item. An outfit is only ever swapped, never taken off. */
  function wear(item: PixelShopItem, on: boolean) {
    const id = on ? item.id : null;
    switch (item.slot) {
      case 'outfit':
        if (!id) return;
        salo.updateHeroAvatarLocal({ outfit: id });
        break;
      case 'hat':
        salo.updateHeroAvatarLocal({ hat: id });
        break;
      case 'accessory':
        salo.updateHeroAvatarLocal({ accessory: id });
        break;
      case 'pet':
        salo.updateHeroAvatarLocal({ pet: id });
        break;
      default:
        return;
    }
    salo.toast(on ? `Equipped ${item.name}` : `Unequipped ${item.name}`);
  }

  async function buy(item: PixelShopItem) {
    if (buyingId) return;
    buyingId = item.id;
    try {
      await heroStore.buyItem(item);
    } finally {
      buyingId = null;
    }
  }
</script>

<div class="shop">
  <div class="filter">
    <Segmented
      options={FILTERS}
      value={filter}
      onChange={(v) => (filter = v as Filter)}
      ariaLabel="Gear slot"
    />
  </div>

  {#if salo.shopCatalog.length === 0}
    <p class="empty">The shop opens once you're online.</p>
  {:else if items.length === 0}
    <p class="empty">Nothing here yet.</p>
  {:else}
    <ul class="list">
      {#each items as item (item.id)}
        {@const owned = item.price === 0 || unlocked.has(item.id)}
        {@const equipped = isEquipped(item)}
        <li class="row">
          <svg
            class="icon"
            width="36"
            height="36"
            viewBox="0 0 16 16"
            shape-rendering="crispEdges"
            aria-hidden="true"
          >
            {#each getShopItemIconGrid(item.id) as cells, y}
              {#each cells as colour, x}
                {#if colour}
                  <rect {x} {y} width="1" height="1" fill={colour} />
                {/if}
              {/each}
            {/each}
          </svg>

          <div class="text">
            <span class="name">{item.name}</span>
            <span class="desc">{item.description}</span>
          </div>

          <div class="action">
            {#if equipped && item.slot === 'outfit'}
              <span class="equipped"><Icon name="check" size={16} />Equipped</span>
            {:else if equipped}
              <button
                type="button"
                class="salo-btn-secondary pill"
                aria-label="Unequip {item.name}"
                disabled={buyingId !== null}
                onclick={() => wear(item, false)}
              >
                Unequip
              </button>
            {:else if owned}
              <button
                type="button"
                class="salo-btn-secondary pill"
                aria-label="Equip {item.name}"
                disabled={buyingId !== null}
                onclick={() => wear(item, true)}
              >
                Equip
              </button>
            {:else}
              <button
                type="button"
                class="salo-btn-secondary pill tabular"
                aria-label="Buy {item.name} for {item.price} gold"
                aria-busy={buyingId === item.id}
                disabled={coins < item.price || buyingId !== null}
                onclick={() => buy(item)}
              >
                {item.price} gold
              </button>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .shop {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  /* Five options in a 296px card at 360px: the shared 8px side padding would cut "Outfits" to
     "Outfi…", so this one control uses 4px. The labels stay centred, so it looks the same. */
  .filter :global(.seg) {
    padding-inline: 4px;
  }

  .empty {
    margin: 8px 0 0;
    font-size: 13px;
    color: var(--muted);
  }

  .list {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* Hairline rows: icon, name over description, then the one control in a right-hand column. */
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
    padding: 12px 0;
  }

  .row:last-child {
    padding-bottom: 0;
  }

  .row + .row {
    border-top: 1px solid var(--hair);
  }

  .icon {
    flex-shrink: 0;
    border-radius: var(--r-well);
    background: var(--well);
  }

  .text {
    display: flex;
    flex: 1 1 0;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .desc {
    display: -webkit-box;
    overflow: hidden;
    font-size: 13px;
    line-height: 1.35;
    color: var(--muted);
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .action {
    display: flex;
    flex-shrink: 0;
    justify-content: flex-end;
  }

  .equipped {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
    font-weight: 700;
    color: var(--sage-ink);
    white-space: nowrap;
  }

  /* Ghost pill: 36px tall, 44px hit area. */
  .pill {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 44px;
    min-height: 36px;
    padding: 0 12px;
    white-space: nowrap;
  }

  .pill::after {
    content: '';
    position: absolute;
    inset: -5px -1px;
  }

  .pill:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  /* Too little gold, or a purchase in flight: muted text, still readable. */
  .pill:disabled {
    opacity: 1;
    color: var(--muted);
  }
</style>
