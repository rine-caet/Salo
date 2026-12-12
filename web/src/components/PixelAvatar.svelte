<script lang="ts">
  import { composeHeroGrid16, getPetSprite, type PixelGrid16 } from '../lib/pixelHero';
  import type { HeroProfileDto } from '../lib/types';

  let {
    profile,
    size = 128,
    showPet = true,
    useCustomGrid = true,
    animate = false,
  }: {
    profile: Pick<
      HeroProfileDto,
      | 'skin_tone'
      | 'hair_style'
      | 'hair_color'
      | 'outfit'
      | 'hat'
      | 'accessory'
      | 'pet'
      | 'custom_pixel_grid'
    >;
    size?: number;
    showPet?: boolean;
    useCustomGrid?: boolean;
    animate?: boolean;
  } = $props();

  const heroGrid: PixelGrid16 = $derived(
    useCustomGrid && profile.custom_pixel_grid && profile.custom_pixel_grid.length === 16
      ? profile.custom_pixel_grid
      : composeHeroGrid16(profile),
  );

  const petGrid = $derived(showPet ? getPetSprite(profile.pet) : null);
  const viewWidth = $derived(petGrid ? 23 : 16);
  const svgWidth = $derived(Math.round((size * viewWidth) / 16));
</script>

<svg
  width={svgWidth}
  height={size}
  viewBox="0 0 {viewWidth} 16"
  shape-rendering="crispEdges"
  class="inline-block select-none {animate ? 'hero-bob' : ''}"
  aria-label="Pixel Hero Avatar"
>
  <!-- Hero 16x16 layer -->
  {#each heroGrid as row, y}
    {#each row as color, x}
      {#if color}
        <rect {x} {y} width="1" height="1" fill={color} />
      {/if}
    {/each}
  {/each}

  <!-- Pet 7x7 layer beside hero -->
  {#if petGrid}
    {#each petGrid as row, py}
      {#each row as color, px}
        {#if color}
          <rect x={16 + px} y={9 + py} width="1" height="1" fill={color} />
        {/if}
      {/each}
    {/each}
  {/if}
</svg>

<style>
  @keyframes pixelBob {
    0%,
    100% {
      transform: translateY(0px);
    }
    50% {
      transform: translateY(-2px);
    }
  }

  .hero-bob {
    animation: pixelBob 1.8s steps(2, end) infinite;
  }
</style>
