<script lang="ts">
  // Hero › Customize: the look as a draft. Nothing is written until "Save appearance"; the
  // diorama follows the draft as it changes, unless saved hero art covers it ("Art active").
  import { HAIR_COLORS, HAIR_STYLES, SKIN_TONES } from '../../lib/pixelHero';
  import { salo } from '../../lib/state.svelte';
  import { heroStore } from '../../lib/stores/hero.svelte';
  import type { PixelShopItem } from '../../lib/types';
  import type { HeroDraft } from '../../lib/types/hero';
  import SegmentedChoice from '../ui/SegmentedChoice.svelte';

  let {
    draft,
    onDraft,
    onSave,
  }: {
    draft: HeroDraft;
    onDraft: (d: HeroDraft) => void;
    onSave: () => void;
  } = $props();

  type GearSlot = 'outfit' | 'hat' | 'accessory' | 'pet';
  type Option = { id: string | null; label: string };

  const NAME_MAX = 40;

  // Saved hero art shows instead of the look until "Use composed hero" clears it.
  const artActive = $derived(Boolean(salo.heroProfile?.custom_pixel_grid));

  // Free items and the ones bought in the shop; the starting tunic counts even on an old cache.
  const unlocked = $derived(new Set(salo.heroProfile?.unlocked_items ?? ['adventurer_tunic']));

  const gear = $derived.by(() => {
    const bySlot: Record<GearSlot, PixelShopItem[]> = { outfit: [], hat: [], accessory: [], pet: [] };
    for (const item of salo.shopCatalog) {
      if (item.price === 0 || unlocked.has(item.id)) bySlot[item.slot as GearSlot]?.push(item);
    }
    return bySlot;
  });

  const options = (slot: GearSlot, withNone: boolean): Option[] => [
    ...(withNone ? [{ id: null, label: 'None' }] : []),
    ...gear[slot].map((item) => ({ id: item.id, label: item.name })),
  ];

  const pillRows = $derived<{ key: keyof HeroDraft; label: string; options: Option[] }[]>([
    { key: 'outfit', label: 'Outfit', options: options('outfit', false) },
    { key: 'hat', label: 'Hat', options: options('hat', true) },
    { key: 'accessory', label: 'Accessory', options: options('accessory', true) },
    { key: 'pet', label: 'Pet', options: options('pet', true) },
  ]);

  const swatchRows: { key: 'skin_tone' | 'hair_color'; label: string; colours: string[] }[] = [
    { key: 'skin_tone', label: 'Skin tone', colours: SKIN_TONES },
    { key: 'hair_color', label: 'Hair colour', colours: HAIR_COLORS },
  ];

  function set<K extends keyof HeroDraft>(key: K, value: HeroDraft[K]) {
    onDraft({ ...draft, [key]: value });
  }

  const isCustom = (key: 'skin_tone' | 'hair_color', colours: string[]) =>
    !colours.includes(draft[key].toLowerCase());
</script>

<div class="customize">
  {#if artActive}
    <div class="row art">
      <span class="art-chip">Art active</span>
      <button
        type="button"
        class="salo-btn-secondary pill"
        onclick={() => heroStore.useComposedHero()}
      >
        Use composed hero
      </button>
    </div>
  {/if}

  <div class="row">
    <label class="salo-label" for="hero-name">Hero name</label>
    <input
      id="hero-name"
      type="text"
      class="salo-input"
      maxlength={NAME_MAX}
      autocomplete="off"
      value={draft.hero_name}
      oninput={(e) => set('hero_name', e.currentTarget.value)}
    />
  </div>

  <!-- Skin, hair style, hair colour, then the gear slots. -->
  {@render swatches(swatchRows[0])}
  <div class="row">
    <span class="salo-label" id="hero-hair_style">Hair style</span>
    <SegmentedChoice
      options={HAIR_STYLES.map((s) => ({ value: s.id, label: s.label }))}
      value={draft.hair_style}
      onChange={(v) => set('hair_style', v as HeroDraft['hair_style'])}
      ariaLabel="Hair style"
      perRow={3}
    />
  </div>
  {@render swatches(swatchRows[1])}
  {#each pillRows as row (row.key)}
    {@render pills(row)}
  {/each}

  <button type="button" class="salo-btn-primary save" onclick={onSave}>Save appearance</button>
</div>

{#snippet swatches(row: { key: 'skin_tone' | 'hair_color'; label: string; colours: string[] })}
  <div class="row">
    <span class="salo-label" id="hero-{row.key}">{row.label}</span>
    <div class="swatches" role="group" aria-labelledby="hero-{row.key}">
      {#each row.colours as colour, i}
        <button
          type="button"
          class="swatch"
          aria-label="{row.label} {i + 1}"
          aria-pressed={draft[row.key].toLowerCase() === colour}
          onclick={() => set(row.key, colour)}
        >
          <span class="chip" style:background={colour}></span>
        </button>
      {/each}
      <label class="salo-btn-secondary pill custom" class:on={isCustom(row.key, row.colours)}>
        <span class="dot" style:background={draft[row.key]}></span>
        <span>Custom</span>
        <input
          type="color"
          class="sr-only"
          aria-label="Custom {row.label.toLowerCase()}"
          value={draft[row.key]}
          oninput={(e) => set(row.key, e.currentTarget.value)}
        />
      </label>
    </div>
  </div>
{/snippet}

{#snippet pills(row: { key: keyof HeroDraft; label: string; options: Option[] })}
  <div class="row">
    <span class="salo-label" id="hero-{row.key}">{row.label}</span>
    <div class="pills" role="group" aria-labelledby="hero-{row.key}">
      {#each row.options as option (option.id ?? '')}
        <button
          type="button"
          class="salo-btn-secondary pill"
          class:on={draft[row.key] === option.id}
          aria-pressed={draft[row.key] === option.id}
          onclick={() => set(row.key, option.id as HeroDraft[typeof row.key])}
        >
          {option.label}
        </button>
      {/each}
    </div>
  </div>
{/snippet}

<style>
  .customize {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  /* Hairline rows on the card: the label above its control. */
  .row {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding: 12px 0;
  }

  .row:first-child {
    padding-top: 0;
  }

  .row + .row {
    border-top: 1px solid var(--hair);
  }

  /* Saved hero art covers the look: a calm teal status chip and the one way back. */
  .art {
    flex-direction: row;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
  }

  .art-chip {
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--teal-soft);
    color: var(--teal-ink);
    font-size: 12px;
    font-weight: 700;
    white-space: nowrap;
  }

  .swatches,
  .pills {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
  }

  .pills {
    gap: 8px;
  }

  /* A 28px swatch inside a 44×44 button, so the targets meet without overlapping. */
  .swatch {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: none;
    background: transparent;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .swatch:active {
    transform: scale(0.97);
  }

  .swatch:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
    border-radius: 999px;
  }

  .chip {
    width: 28px;
    height: 28px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
  }

  .swatch[aria-pressed='true'] .chip {
    outline: 2px solid var(--cream);
    outline-offset: 2px;
  }

  /* Ghost pill: the shared secondary button's 44px height, narrower padding. `relative` holds
     the Custom pill's hidden colour input. */
  .pill {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: 44px;
    max-width: 100%;
    padding: 0 12px;
    color: var(--muted);
  }

  .pill:focus-visible,
  .custom:focus-within {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .pill.on {
    background: var(--raised);
    color: var(--cream);
    box-shadow: var(--shadow-card);
  }

  .custom {
    margin-left: 4px;
    cursor: pointer;
  }

  .dot {
    width: 12px;
    height: 12px;
    flex-shrink: 0;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
  }

  .save {
    width: 100%;
    margin-top: 4px;
  }
</style>
