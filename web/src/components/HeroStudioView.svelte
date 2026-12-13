<script lang="ts">
  import { api } from '../lib/api';
  import {
    cloneGrid16,
    composeHeroGrid16,
    createEmptyGrid16,
    getShopItemIconGrid,
    HAIR_COLORS,
    HAIR_STYLES,
    SKIN_TONES,
    type PixelGrid16,
  } from '../lib/pixelHero';
  import { salo } from '../lib/state.svelte';
  import type { HeroProfileDto, PixelShopItem } from '../lib/types';
  import PixelAvatar from './PixelAvatar.svelte';
  import PixelPainter from './PixelPainter.svelte';

  let subTab = $state<'customize' | 'shop' | 'painter'>('customize');
  let shopSlot = $state<'all' | 'hat' | 'outfit' | 'accessory' | 'pet'>('all');

  let draftName = $state('Salo Hero');
  let draftSkin = $state('#f1c27d');
  let draftHairStyle = $state('spiky');
  let draftHairColor = $state('#1f2937');
  let draftOutfit = $state('adventurer_tunic');
  let draftHat = $state<string | null>(null);
  let draftAccessory = $state<string | null>(null);
  let draftPet = $state<string | null>(null);
  let painterGrid = $state<PixelGrid16>(createEmptyGrid16());

  let savingAvatar = $state(false);
  let buyingId = $state<string | null>(null);
  let syncedUpdatedAt = '';

  function syncDraftsFromProfile(hero: HeroProfileDto) {
    draftName = hero.hero_name;
    draftSkin = hero.skin_tone;
    draftHairStyle = hero.hair_style;
    draftHairColor = hero.hair_color;
    draftOutfit = hero.outfit;
    draftHat = hero.hat;
    draftAccessory = hero.accessory;
    draftPet = hero.pet;
    painterGrid =
      hero.custom_pixel_grid && hero.custom_pixel_grid.length === 16
        ? cloneGrid16(hero.custom_pixel_grid)
        : composeHeroGrid16(hero);
  }

  $effect(() => {
    const hero = salo.heroProfile;
    if (hero && hero.updated_at !== syncedUpdatedAt) {
      syncedUpdatedAt = hero.updated_at;
      syncDraftsFromProfile(hero);
    }
  });

  const unlockedSet = $derived(new Set(salo.heroProfile?.unlocked_items ?? ['adventurer_tunic']));

  const unlockedBySlot = $derived.by(() => {
    const map: Record<string, PixelShopItem[]> = {
      outfit: [],
      hat: [],
      accessory: [],
      pet: [],
    };
    for (const item of salo.shopCatalog) {
      if (item.price === 0 || unlockedSet.has(item.id)) {
        map[item.slot]?.push(item);
      }
    }
    return map;
  });

  const filteredShop = $derived(
    shopSlot === 'all'
      ? salo.shopCatalog
      : salo.shopCatalog.filter((item) => item.slot === shopSlot),
  );

  const previewProfile = $derived.by(() => ({
    skin_tone: draftSkin,
    hair_style: draftHairStyle,
    hair_color: draftHairColor,
    outfit: draftOutfit,
    hat: draftHat,
    accessory: draftAccessory,
    pet: draftPet,
    custom_pixel_grid:
      subTab === 'painter'
        ? painterGrid
        : salo.heroProfile?.custom_pixel_grid ?? null,
  }));

  const showCustomInPreview = $derived(
    subTab === 'painter' ||
      (subTab !== 'customize' && Boolean(salo.heroProfile?.custom_pixel_grid)),
  );

  const xpPct = $derived(
    salo.heroProfile
      ? Math.min(
          100,
          Math.round((salo.heroProfile.xp / Math.max(1, salo.heroProfile.xp_to_next)) * 100),
        )
      : 0,
  );
  const hpPct = $derived(
    salo.heroProfile
      ? Math.min(
          100,
          Math.round((salo.heroProfile.hp / Math.max(1, salo.heroProfile.max_hp)) * 100),
        )
      : 0,
  );

  function saveModularAppearance() {
    salo.updateHeroAvatarLocal({
      hero_name: draftName.trim() || 'Salo Hero',
      skin_tone: draftSkin,
      hair_style: draftHairStyle,
      hair_color: draftHairColor,
      outfit: draftOutfit,
      hat: draftHat,
      accessory: draftAccessory,
      pet: draftPet,
    });
    syncedUpdatedAt = salo.heroProfile?.updated_at ?? '';
    salo.toast('Hero appearance saved!');
  }

  function saveCustomPixelArt() {
    salo.updateHeroAvatarLocal({
      hero_name: draftName.trim() || 'Salo Hero',
      custom_pixel_grid: painterGrid,
    });
    syncedUpdatedAt = salo.heroProfile?.updated_at ?? '';
    salo.toast('Custom pixel hero saved!');
  }

  function switchToModularHero() {
    salo.updateHeroAvatarLocal({
      custom_pixel_grid: null,
    });
    syncedUpdatedAt = salo.heroProfile?.updated_at ?? '';
    salo.toast('Switched to modular hero');
  }

  async function handleBuyAndEquip(item: PixelShopItem) {
    if (buyingId) return;
    buyingId = item.id;
    try {
      const updated = await api.buyShopItem(item.id, true);
      salo.heroProfile = updated;
      syncedUpdatedAt = updated.updated_at;
      syncDraftsFromProfile(updated);
      salo.toast(`Unlocked & equipped ${item.name}!`);
    } catch (err) {
      salo.toast(err instanceof Error ? err.message : 'Shop purchases need server connection');
    } finally {
      buyingId = null;
    }
  }

  function handleEquipSlot(slot: string, itemId: string | null) {
    const payload: Record<string, string | null> = {};
    payload[slot] = itemId;
    salo.updateHeroAvatarLocal(payload);
    if (salo.heroProfile) {
      syncedUpdatedAt = salo.heroProfile.updated_at;
      syncDraftsFromProfile(salo.heroProfile);
    }
    salo.toast(itemId ? 'Equipped!' : 'Unequipped');
  }

  function isEquipped(item: PixelShopItem): boolean {
    const h = salo.heroProfile;
    if (!h) return false;
    switch (item.slot) {
      case 'outfit':
        return h.outfit === item.id;
      case 'hat':
        return h.hat === item.id;
      case 'accessory':
        return h.accessory === item.id;
      case 'pet':
        return h.pet === item.id;
      default:
        return false;
    }
  }

  function toggleHpPenalty() {
    if (!salo.heroProfile) return;
    const next = !salo.heroProfile.enable_hp_penalty;
    salo.updateHeroSettingsLocal({ enable_hp_penalty: next });
    syncedUpdatedAt = salo.heroProfile?.updated_at ?? '';
    salo.toast(next ? 'HP penalties enabled' : 'HP penalties paused');
  }
</script>

{#if !salo.heroProfile}
  <div class="salo-card py-10 text-center text-xs text-[var(--text-muted)]">
    Loading Pixel Hero Studio...
  </div>
{:else}
  <div class="space-y-3">
    <!-- HERO PIXEL STAGE -->
    <div class="salo-card space-y-3">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2 min-w-0">
          <span class="shrink-0 rounded-full bg-[var(--purple-soft)] px-2.5 py-0.5 text-xs font-extrabold text-[var(--purple)]">
            Lv {salo.heroProfile.level}
          </span>
          <span class="truncate text-base font-extrabold">{draftName || salo.heroProfile.hero_name}</span>
        </div>
        <span class="shrink-0 rounded-full bg-[var(--amber-soft)] px-3 py-1 text-xs font-extrabold text-[var(--amber)]">
          {salo.heroProfile.coins} Coins
        </span>
      </div>

      <!-- Checkerboard pixel stage -->
      <div
        class="relative flex flex-col items-center justify-center rounded-2xl border border-[var(--border)] bg-[var(--bg-input)] py-5"
        style="background-image: radial-gradient(var(--accent-soft) 1px, transparent 1px); background-size: 14px 14px;"
      >
        <PixelAvatar
          profile={previewProfile}
          size={128}
          showPet={subTab !== 'painter'}
          useCustomGrid={showCustomInPreview}
          animate={true}
        />

        {#if salo.heroProfile.custom_pixel_grid && subTab !== 'painter'}
          <div class="mt-2 flex items-center gap-2">
            <span class="rounded-full bg-[var(--purple-soft)] px-2.5 py-0.5 text-[10.5px] font-bold text-[var(--purple)]">
              Custom 16&times;16 Art Active
            </span>
            <button
              type="button"
              onclick={switchToModularHero}
              class="rounded-full border border-[var(--border)] bg-[var(--bg-card)] px-2.5 py-0.5 text-[10.5px] font-semibold text-[var(--accent)]"
            >
              Use Modular
            </button>
          </div>
        {/if}
      </div>

      <!-- XP & HP Bars -->
      <div class="grid grid-cols-2 gap-3 text-xs">
        <div>
          <div class="mb-1 flex justify-between font-semibold">
            <span class="text-[var(--accent)]">XP</span>
            <span>{salo.heroProfile.xp}/{salo.heroProfile.xp_to_next}</span>
          </div>
          <div class="h-1.5 overflow-hidden rounded-full bg-[var(--bg-input)]">
            <div
              class="h-full rounded-full transition-all"
              style="width: {xpPct}%; background: linear-gradient(90deg, var(--accent), var(--purple));"
            ></div>
          </div>
        </div>
        <div>
          <div class="mb-1 flex justify-between font-semibold">
            <span class="text-[var(--rose)]">HP</span>
            <span>{salo.heroProfile.hp}/{salo.heroProfile.max_hp}</span>
          </div>
          <div class="h-1.5 overflow-hidden rounded-full bg-[var(--bg-input)]">
            <div class="h-full rounded-full bg-[var(--rose)] transition-all" style="width: {hpPct}%;"></div>
          </div>
        </div>
      </div>
    </div>

    <!-- STUDIO TABS -->
    <div class="grid grid-cols-3 gap-1 rounded-2xl border border-[var(--border)] bg-[var(--bg-card)] p-1">
      {#each [
        ['customize', 'Customize'],
        ['shop', 'Gear Shop'],
        ['painter', 'Pixel Painter'],
      ] as [key, label]}
        <button
          type="button"
          onclick={() => (subTab = key as typeof subTab)}
          class="rounded-xl py-2 text-xs font-bold transition {subTab === key
            ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
            : 'text-[var(--text-muted)]'}"
        >
          {label}
        </button>
      {/each}
    </div>

    {#if subTab === 'customize'}
      <div class="salo-card space-y-4">
        <div>
          <label class="salo-label" for="hero-name-input">Hero Name</label>
          <input id="hero-name-input" type="text" class="salo-input" bind:value={draftName} maxlength="40" />
        </div>

        <!-- Skin Tone -->
        <div>
          <span class="salo-label">Skin Tone</span>
          <div class="flex flex-wrap items-center gap-2">
            {#each SKIN_TONES as tone}
              <button
                type="button"
                aria-label={`Skin ${tone}`}
                onclick={() => (draftSkin = tone)}
                class="h-7 w-7 rounded-full border-2 transition"
                style="background: {tone}; border-color: {draftSkin.toLowerCase() === tone
                  ? 'var(--accent)'
                  : 'var(--border)'};"
              ></button>
            {/each}
            <label class="flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text-muted)]">
              <span>Custom</span>
              <input type="color" bind:value={draftSkin} class="sr-only" />
            </label>
          </div>
        </div>

        <!-- Hair Style -->
        <div>
          <span class="salo-label">Hair Style</span>
          <div class="flex flex-wrap gap-1.5">
            {#each HAIR_STYLES as hs}
              <button
                type="button"
                onclick={() => (draftHairStyle = hs.id)}
                class="rounded-full border px-3 py-1 text-xs font-semibold transition {draftHairStyle ===
                hs.id
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
              >
                {hs.label}
              </button>
            {/each}
          </div>
        </div>

        <!-- Hair Color -->
        <div>
          <span class="salo-label">Hair Color</span>
          <div class="flex flex-wrap items-center gap-2">
            {#each HAIR_COLORS as hc}
              <button
                type="button"
                aria-label={`Hair ${hc}`}
                onclick={() => (draftHairColor = hc)}
                class="h-7 w-7 rounded-full border-2 transition"
                style="background: {hc}; border-color: {draftHairColor.toLowerCase() === hc
                  ? 'var(--accent)'
                  : 'var(--border)'};"
              ></button>
            {/each}
            <label class="flex cursor-pointer items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1 text-[11px] font-semibold text-[var(--text-muted)]">
              <span>Custom</span>
              <input type="color" bind:value={draftHairColor} class="sr-only" />
            </label>
          </div>
        </div>

        <!-- Unlocked Gear Slots -->
        <div>
          <span class="salo-label">Outfit</span>
          <div class="flex flex-wrap gap-1.5">
            {#each unlockedBySlot.outfit as item}
              <button
                type="button"
                onclick={() => (draftOutfit = item.id)}
                class="rounded-full border px-3 py-1 text-xs font-semibold {draftOutfit === item.id
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
              >
                {item.name}
              </button>
            {/each}
          </div>
        </div>

        <div>
          <span class="salo-label">Hat</span>
          <div class="flex flex-wrap gap-1.5">
            <button
              type="button"
              onclick={() => (draftHat = null)}
              class="rounded-full border px-3 py-1 text-xs font-semibold {draftHat === null
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
            >
              None
            </button>
            {#each unlockedBySlot.hat as item}
              <button
                type="button"
                onclick={() => (draftHat = item.id)}
                class="rounded-full border px-3 py-1 text-xs font-semibold {draftHat === item.id
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
              >
                {item.name}
              </button>
            {/each}
          </div>
        </div>

        <div>
          <span class="salo-label">Accessory</span>
          <div class="flex flex-wrap gap-1.5">
            <button
              type="button"
              onclick={() => (draftAccessory = null)}
              class="rounded-full border px-3 py-1 text-xs font-semibold {draftAccessory === null
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
            >
              None
            </button>
            {#each unlockedBySlot.accessory as item}
              <button
                type="button"
                onclick={() => (draftAccessory = item.id)}
                class="rounded-full border px-3 py-1 text-xs font-semibold {draftAccessory === item.id
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
              >
                {item.name}
              </button>
            {/each}
          </div>
        </div>

        <div>
          <span class="salo-label">Pet Companion</span>
          <div class="flex flex-wrap gap-1.5">
            <button
              type="button"
              onclick={() => (draftPet = null)}
              class="rounded-full border px-3 py-1 text-xs font-semibold {draftPet === null
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
            >
              None
            </button>
            {#each unlockedBySlot.pet as item}
              <button
                type="button"
                onclick={() => (draftPet = item.id)}
                class="rounded-full border px-3 py-1 text-xs font-semibold {draftPet === item.id
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
              >
                {item.name}
              </button>
            {/each}
          </div>
        </div>

        <button
          type="button"
          disabled={savingAvatar}
          onclick={saveModularAppearance}
          class="salo-btn-primary w-full py-2.5 text-sm disabled:opacity-50"
        >
          {savingAvatar ? 'Saving...' : 'Save Appearance'}
        </button>
      </div>
    {:else if subTab === 'shop'}
      <div class="space-y-2.5">
        <!-- Slot filter pills -->
        <div class="flex gap-1.5 overflow-x-auto pb-1">
          {#each [
            ['all', 'All'],
            ['hat', 'Hats'],
            ['outfit', 'Outfits'],
            ['accessory', 'Props'],
            ['pet', 'Pets'],
          ] as [slotKey, slotLabel]}
            <button
              type="button"
              onclick={() => (shopSlot = slotKey as typeof shopSlot)}
              class="shrink-0 rounded-full border px-3 py-1 text-xs font-semibold transition {shopSlot ===
              slotKey
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg-card)] text-[var(--text-muted)]'}"
            >
              {slotLabel}
            </button>
          {/each}
        </div>

        {#each filteredShop as item (item.id)}
          {@const owned = item.price === 0 || unlockedSet.has(item.id)}
          {@const equipped = isEquipped(item)}
          {@const iconGrid = getShopItemIconGrid(item.id)}
          {@const canAfford = salo.heroProfile.coins >= item.price}

          <div class="salo-card mb-0 flex items-center gap-3 p-3">
            <div class="grid h-12 w-12 shrink-0 place-items-center rounded-xl border border-[var(--border)] bg-[var(--bg-input)]">
              <svg width="36" height="36" viewBox="0 0 16 16" shape-rendering="crispEdges">
                {#each iconGrid as row, y}
                  {#each row as color, x}
                    {#if color}
                      <rect {x} {y} width="1" height="1" fill={color} />
                    {/if}
                  {/each}
                {/each}
              </svg>
            </div>

            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-1.5">
                <span class="truncate text-sm font-bold">{item.name}</span>
                <span class="shrink-0 rounded-full bg-[var(--bg-card-2)] px-2 py-0.5 text-[10px] font-semibold text-[var(--text-muted)] uppercase">
                  {item.slot}
                </span>
              </div>
              <div class="mt-0.5 text-xs text-[var(--text-dim)]">{item.description}</div>
              <div class="mt-1 whitespace-nowrap text-[11px] font-bold {owned ? 'text-[var(--green)]' : 'text-[var(--amber)]'}">
                {owned ? 'Owned' : `${item.price} Coins`}
              </div>
            </div>

            {#if equipped}
              {#if item.slot === 'outfit'}
                <span class="shrink-0 whitespace-nowrap rounded-xl bg-[var(--green-soft)] px-3 py-1.5 text-xs font-bold text-[var(--green)]">
                  Equipped
                </span>
              {:else}
                <button
                  type="button"
                  disabled={buyingId !== null}
                  onclick={() => handleEquipSlot(item.slot, null)}
                  class="salo-btn-secondary shrink-0 whitespace-nowrap px-3 py-1.5 text-xs"
                >
                  Unequip
                </button>
              {/if}
            {:else if owned}
              <button
                type="button"
                disabled={buyingId !== null}
                onclick={() => handleEquipSlot(item.slot, item.id)}
                class="salo-btn-primary shrink-0 whitespace-nowrap px-3 py-1.5 text-xs"
              >
                Equip
              </button>
            {:else}
              <button
                type="button"
                disabled={!canAfford || buyingId !== null}
                onclick={() => handleBuyAndEquip(item)}
                class="salo-btn-primary shrink-0 whitespace-nowrap px-3 py-1.5 text-xs disabled:opacity-45"
              >
                {buyingId === item.id ? '...' : canAfford ? 'Buy & Equip' : `${item.price}c`}
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {:else}
      <!-- PIXEL PAINTER -->
      <div class="salo-card space-y-3">
        <div class="text-xs text-[var(--text-muted)]">
          Paint your own 16&times;16 pixel character sprite, or copy your modular hero and customize pixel-by-pixel.
        </div>

        <PixelPainter
          grid={painterGrid}
          onChange={(next) => (painterGrid = next)}
          onCopyFromHero={() => {
            painterGrid = composeHeroGrid16({
              skin_tone: draftSkin,
              hair_style: draftHairStyle,
              hair_color: draftHairColor,
              outfit: draftOutfit,
              hat: draftHat,
              accessory: draftAccessory,
            });
          }}
          onClear={() => (painterGrid = createEmptyGrid16())}
        />

        <div class="flex gap-2 pt-1">
          {#if salo.heroProfile.custom_pixel_grid}
            <button
              type="button"
              disabled={savingAvatar}
              onclick={switchToModularHero}
              class="salo-btn-secondary flex-1 py-2.5 text-xs"
            >
              Use Modular Hero
            </button>
          {/if}
          <button
            type="button"
            disabled={savingAvatar}
            onclick={saveCustomPixelArt}
            class="salo-btn-primary flex-1 py-2.5 text-xs disabled:opacity-50"
          >
            {savingAvatar ? 'Saving...' : 'Save Custom Art'}
          </button>
        </div>
      </div>
    {/if}

    <!-- HERO SETTINGS -->
    <div class="salo-card py-1">
      <div class="flex items-center justify-between py-3">
        <div class="pr-3">
          <div class="text-sm font-semibold">Negative Habit HP Damage</div>
          <div class="text-xs text-[var(--text-dim)]">
            Deducts 5 HP when scoring negative (&minus;) habits
          </div>
        </div>
        <button
          type="button"
          aria-label="Toggle Negative Habit HP Damage"
          class="salo-switch {salo.heroProfile.enable_hp_penalty ? 'on' : ''}"
          onclick={toggleHpPenalty}
        ></button>
      </div>
    </div>
  </div>
{/if}
