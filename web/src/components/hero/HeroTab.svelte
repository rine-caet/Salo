<script lang="ts">
  // The Hero tab (spec §12). Left: the hero card and the weekly boss. Right: Customize, Shop and
  // Painter, which are still the old studio until Plan 7 Task 5 replaces them.
  import { untrack } from 'svelte';
  import { createDefaultTapestry } from '../../lib/hero';
  import { composeHeroGrid16, getPetSprite } from '../../lib/pixelHero';
  import { salo } from '../../lib/state.svelte';
  import { heroStore } from '../../lib/stores/hero.svelte';
  import type { PixelGrid } from '../../lib/types/hero';
  import HeroStudioView from '../HeroStudioView.svelte';
  import BossCard from './BossCard.svelte';
  import HeroCard from './HeroCard.svelte';
  import RecapSheet from './RecapSheet.svelte';

  const BOSS_RELOAD_DELAY_MS = 800;

  let recapOpen = $state(false);

  // What the diorama shows. Task 5 feeds these from the Customize and Painter drafts.
  const previewHero = $derived.by((): PixelGrid => {
    const p = salo.heroProfile;
    if (!p) return [];
    return p.custom_pixel_grid && p.custom_pixel_grid.length === 16
      ? p.custom_pixel_grid
      : composeHeroGrid16(p);
  });
  const previewPet = $derived<PixelGrid | null>(getPetSprite(salo.heroProfile?.pet ?? null));
  const previewTapestry = $derived<PixelGrid>(
    salo.heroProfile?.tapestry ?? createDefaultTapestry(),
  );

  /** Offline, the store falls back to the cache; a failing cache read stays silent. */
  function reloadBoss() {
    heroStore.loadBoss().catch(() => {});
  }

  // On mount, and again after every pull-to-refresh.
  $effect(() => {
    void salo.refreshVersion;
    untrack(reloadBoss);
  });

  // XP or level moved (a reward synced, or arrived from another device): reload the boss once
  // the queue is empty, so the server has already counted the damage. Debounced.
  let seenProgress: string | undefined;
  let bossTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const p = salo.heroProfile;
    const idle = salo.queuedCount === 0;
    if (!p) return;
    const progress = `${p.level}:${p.xp}`;
    if (seenProgress === undefined) {
      seenProgress = progress;
      return;
    }
    if (progress === seenProgress || !idle) return;
    seenProgress = progress;
    clearTimeout(bossTimer);
    bossTimer = setTimeout(reloadBoss, BOSS_RELOAD_DELAY_MS);
  });
  $effect(() => () => clearTimeout(bossTimer));

  // Once the queue drains the server has every queued note and hearth, so the overlay can go.
  // Only `queuedCount` is tracked: it lags `pending`, so reacting to `pending` would drop an
  // edit before its op is queued.
  $effect(() => {
    if (salo.queuedCount === 0) untrack(() => heroStore.dropPendingIfSynced());
  });
</script>

{#if !salo.heroProfile}
  <p class="loading">Loading your hero…</p>
{:else}
  <div class="grid gap-4 min-[900px]:grid-cols-2 min-[900px]:items-start">
    <div class="flex min-w-0 flex-col gap-3">
      <HeroCard
        hero={previewHero}
        pet={previewPet}
        tapestry={previewTapestry}
        onRecap={() => (recapOpen = true)}
      />
      <BossCard />
    </div>
    <div class="min-w-0">
      <HeroStudioView />
    </div>
  </div>
  <RecapSheet open={recapOpen} onClose={() => (recapOpen = false)} />
{/if}

<style>
  .loading {
    margin: 0;
    font-size: 14px;
    color: var(--muted);
  }
</style>
