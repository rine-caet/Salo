<script lang="ts">
  // Hero › Painter: two canvases, the hero's 16×16 sprite and the 12×12 wall tapestry. Both are
  // drafts held by the Hero tab, so the diorama follows every stroke; nothing is written until
  // the save button.
  import { createDefaultTapestry, createEmptyTapestry, TAPESTRY_PALETTE } from '../../lib/hero';
  import {
    cloneGrid,
    composeHeroGrid16,
    createEmptyGrid,
    PAINTER_PALETTE,
    type PixelGrid16,
  } from '../../lib/pixelHero';
  import { salo } from '../../lib/state.svelte';
  import { heroStore } from '../../lib/stores/hero.svelte';
  import type { HeroDraft, PixelGrid } from '../../lib/types/hero';
  import Segmented from '../ui/Segmented.svelte';
  import PixelPainter from './PixelPainter.svelte';

  type Canvas = 'hero' | 'tapestry';

  let {
    canvas,
    onCanvas,
    heroGrid,
    onHeroGrid,
    tapestry,
    onTapestry,
    draft,
  }: {
    canvas: Canvas;
    onCanvas: (c: Canvas) => void;
    heroGrid: PixelGrid16;
    onHeroGrid: (g: PixelGrid16) => void;
    tapestry: PixelGrid;
    onTapestry: (g: PixelGrid) => void;
    draft: HeroDraft;
  } = $props();

  const CANVASES: { value: Canvas; label: string }[] = [
    { value: 'hero', label: 'Hero' },
    { value: 'tapestry', label: 'Tapestry' },
  ];

  const hasCustomArt = $derived(Boolean(salo.heroProfile?.custom_pixel_grid));

  function saveHeroArt() {
    salo.updateHeroAvatarLocal({ custom_pixel_grid: cloneGrid(heroGrid, 16) });
    salo.toast('Hero art saved');
  }

  function useComposedHero() {
    salo.updateHeroAvatarLocal({ custom_pixel_grid: null });
    salo.toast('Showing your composed hero');
  }
</script>

<div class="painter-panel">
  <Segmented
    options={CANVASES}
    value={canvas}
    onChange={(v) => onCanvas(v as Canvas)}
    ariaLabel="Canvas"
  />

  <!-- One painter per canvas, so the tools, colour and undo history never cross over. -->
  {#if canvas === 'hero'}
    <PixelPainter
      grid={heroGrid}
      size={16}
      palette={PAINTER_PALETTE}
      onChange={onHeroGrid}
      presetLabel="Copy hero"
      onPreset={() => onHeroGrid(composeHeroGrid16(draft))}
      onClear={() => onHeroGrid(createEmptyGrid(16))}
    />
    {#if hasCustomArt}
      <button type="button" class="salo-btn-secondary act" onclick={useComposedHero}>
        Use composed hero
      </button>
    {/if}
    <button type="button" class="salo-btn-primary save" onclick={saveHeroArt}>Save hero art</button>
  {:else}
    <PixelPainter
      grid={tapestry}
      size={12}
      palette={TAPESTRY_PALETTE}
      onChange={onTapestry}
      presetLabel="Preset"
      onPreset={() => onTapestry(createDefaultTapestry())}
      onClear={() => onTapestry(createEmptyTapestry())}
    />
    <p class="hint">Shows on the wall of your study.</p>
    <button
      type="button"
      class="salo-btn-primary save"
      onclick={() => heroStore.saveTapestry(cloneGrid(tapestry, 12))}
    >
      Save tapestry
    </button>
  {/if}
</div>

<style>
  .painter-panel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .hint {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
    text-align: center;
  }

  .act {
    align-self: center;
    min-height: 44px;
  }

  .act:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .save {
    width: 100%;
    min-height: 44px;
  }
</style>
