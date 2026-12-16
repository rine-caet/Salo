<script lang="ts">
  import { DIORAMA_H, DIORAMA_W, dioramaBackground, drawDiorama } from '../../lib/heroDiorama';
  import { minuteOfDay, skyFor, type LightMode } from '../../lib/light';
  import type { PixelGrid } from '../../lib/types/hero';

  let {
    hero,
    pet,
    tapestry,
    mode,
  }: {
    hero: PixelGrid;
    pet: PixelGrid | null;
    tapestry: PixelGrid;
    mode: LightMode;
  } = $props();

  const BOB_MS = 950;

  let canvas = $state<HTMLCanvasElement>();
  let minute = $state(minuteOfDay(new Date()));
  let bob = $state(0);
  let reduceMotion = $state(false);

  const sky = $derived(skyFor(mode, minute));

  // The sky follows the clock: refresh at every minute boundary.
  $effect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const tick = () => {
      minute = minuteOfDay(new Date());
    };
    const schedule = () => {
      timer = setTimeout(() => {
        tick();
        schedule();
      }, 60_000 - (Date.now() % 60_000) + 50);
    };
    // Timers are throttled while the tab is hidden; catch up when it comes back.
    const onVisible = () => {
      if (!document.hidden) tick();
    };

    tick();
    schedule();
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', onVisible);
    };
  });

  $effect(() => {
    if (typeof matchMedia !== 'function') return;
    const query = matchMedia('(prefers-reduced-motion: reduce)');
    const sync = () => {
      reduceMotion = query.matches;
    };
    sync();
    query.addEventListener('change', sync);
    return () => query.removeEventListener('change', sync);
  });

  // Idle bob. Under reduced motion there is no timer and the hero stays put; while the page is
  // hidden the timer stops too, so a backgrounded app does not redraw every 950ms.
  let hidden = $state(typeof document !== 'undefined' && document.hidden);
  $effect(() => {
    const sync = () => {
      hidden = document.hidden;
    };
    document.addEventListener('visibilitychange', sync);
    return () => document.removeEventListener('visibilitychange', sync);
  });

  $effect(() => {
    if (reduceMotion) {
      bob = 0;
      return;
    }
    if (hidden) return;
    const timer = setInterval(() => {
      bob = bob === 0 ? -2 : 0;
    }, BOB_MS);
    return () => clearInterval(timer);
  });

  $effect(() => {
    const ctx = canvas?.getContext('2d');
    if (ctx) drawDiorama(ctx, { hero, pet, tapestry, bob });
  });
</script>

<div class="study-window" style:background={dioramaBackground(sky)}>
  <!-- A canvas that only shows a picture is an image, not a control. -->
  <!-- svelte-ignore a11y_no_interactive_element_to_noninteractive_role -->
  <canvas
    bind:this={canvas}
    width={DIORAMA_W}
    height={DIORAMA_H}
    role="img"
    aria-label="Your hero in the study window"
  ></canvas>
</div>

<style>
  /* At most the scene's 1:1 width (300px canvas plus the 1px border each side), so the sill,
     lip and fairy lights always reach both edges of the window. */
  .study-window {
    position: relative;
    display: flex;
    width: 100%;
    max-width: 302px;
    margin-inline: auto;
    align-items: center;
    justify-content: center;
    height: 158px;
    overflow: hidden;
    border: 1px solid var(--hair-strong);
    border-radius: 20px;
    box-shadow: inset 0 0 28px color-mix(in srgb, var(--amber) 22%, transparent);
  }

  canvas {
    display: block;
    min-width: 0;
    max-width: 100%;
    height: auto;
    image-rendering: pixelated;
  }
</style>
