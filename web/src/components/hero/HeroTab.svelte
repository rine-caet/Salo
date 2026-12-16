<script lang="ts">
  // The Hero tab (spec §12). Left: the hero card and the weekly boss. Right: Customize, Gear Shop
  // and Painter, whose drafts the diorama follows as they change.
  import { untrack } from 'svelte';
  import { appearancePatch, createDefaultTapestry, draftFromHero, syncStudio } from '../../lib/hero';
  import {
    cloneGrid,
    composeHeroGrid16,
    createEmptyGrid,
    getPetSprite,
    type PixelGrid16,
  } from '../../lib/pixelHero';
  import { salo } from '../../lib/state.svelte';
  import { heroStore } from '../../lib/stores/hero.svelte';
  import type { HeroProfileDto } from '../../lib/types';
  import type { HeroDraft, PixelGrid } from '../../lib/types/hero';
  import Segmented from '../ui/Segmented.svelte';
  import BossCard from './BossCard.svelte';
  import CustomizePanel from './CustomizePanel.svelte';
  import HeroCard from './HeroCard.svelte';
  import PainterPanel from './PainterPanel.svelte';
  import RecapSheet from './RecapSheet.svelte';
  import ShopPanel from './ShopPanel.svelte';

  type Sub = 'customize' | 'shop' | 'painter';
  type Canvas = 'hero' | 'tapestry';

  const BOSS_RELOAD_DELAY_MS = 800;
  const SUBS: { value: Sub; label: string }[] = [
    { value: 'customize', label: 'Customize' },
    { value: 'shop', label: 'Gear Shop' },
    { value: 'painter', label: 'Painter' },
  ];

  let recapOpen = $state(false);

  // Session-only studio state. The drafts start from the saved hero (see `syncDrafts`).
  let sub = $state<Sub>('customize');
  let draft = $state<HeroDraft>(draftFromHero({} as HeroDraft));
  let painterCanvas = $state<Canvas>('hero');
  let painterGrid = $state<PixelGrid16>(createEmptyGrid(16));
  let tapestryDraft = $state<PixelGrid>(createDefaultTapestry());
  // True once the owner has drawn on that canvas and not saved it (see `syncStudio`).
  let painterDirty = false;
  let tapestryDirty = false;

  /** Saved hero art, when it is a usable 16×16 grid (PixelAvatar's rule); normalised. */
  function savedArt(p: HeroProfileDto | null): PixelGrid16 | null {
    const grid = p?.custom_pixel_grid;
    return Array.isArray(grid) && grid.length === 16 ? cloneGrid(grid, 16) : null;
  }

  /** The saved tapestry, normalised to 12×12; never saved (null, or a 0.1.x cache) is the preset. */
  function savedTapestry(p: HeroProfileDto | null): PixelGrid {
    const grid = p?.tapestry;
    return Array.isArray(grid) ? cloneGrid(grid, 12) : createDefaultTapestry();
  }

  // What the diorama shows: the canvas being painted, else the saved hero. Saved art covers the
  // look, as everywhere else in the app (PixelAvatar); Customize says so with its "Art active" chip.
  const savedHeroArt = $derived(savedArt(salo.heroProfile));
  const previewHero = $derived.by((): PixelGrid => {
    if (sub === 'painter' && painterCanvas === 'hero') return painterGrid;
    return savedHeroArt ?? composeHeroGrid16(draft);
  });
  const previewPet = $derived<PixelGrid | null>(getPetSprite(draft.pet));
  const previewTapestry = $derived<PixelGrid>(
    sub === 'painter' && painterCanvas === 'tapestry'
      ? tapestryDraft
      : savedTapestry(salo.heroProfile),
  );

  // Drafts follow the saved hero whenever its `updated_at` moves (a save here, a shop purchase, a
  // sync from another device). `syncStudio` decides what each draft takes: the look only the
  // fields that changed, and each canvas the saved grid until the owner draws on it.
  let seenAt: string | undefined;
  let seenLook: HeroDraft | null = null;

  function syncDrafts(p: HeroProfileDto) {
    const look = draftFromHero(p);
    const next = syncStudio(
      seenLook && {
        draft,
        seenLook,
        painter: painterGrid,
        painterDirty,
        tapestry: tapestryDraft,
        tapestryDirty,
      },
      { look, art: savedArt(p), composed: composeHeroGrid16(look), tapestry: savedTapestry(p) },
    );
    draft = next.draft;
    seenLook = next.seenLook;
    painterGrid = next.painter;
    painterDirty = next.painterDirty;
    tapestryDraft = next.tapestry;
    tapestryDirty = next.tapestryDirty;
  }

  // `.pre`: the first sync runs before the first paint, so the diorama never shows the defaults.
  $effect.pre(() => {
    const p = salo.heroProfile;
    if (!p || p.updated_at === seenAt) return;
    seenAt = p.updated_at;
    untrack(() => syncDrafts(p));
  });

  /**
   * Saves the look, and the name only if it changed. Saved hero art is never touched here;
   * "Use composed hero" clears it.
   */
  function saveAppearance() {
    if (!salo.heroProfile) return;
    salo.updateHeroAvatarLocal(appearancePatch(draft, salo.heroProfile.hero_name));
    salo.toast('Appearance saved');
  }

  // The device's queued recap changes are restored before the tab shows anything that reads them.
  void heroStore.init();

  /** Offline, the store falls back to the cache; a failing cache read stays silent. */
  function reloadBoss() {
    heroStore.loadBoss().catch(() => {});
  }

  // On mount, and again after every pull-to-refresh.
  $effect(() => {
    void salo.refreshVersion;
    untrack(reloadBoss);
  });

  // XP or level moved (a reward made here, synced, or from another device): the boss may have
  // taken damage. It is reloaded once the queue is empty, so the server has counted the damage:
  // when the debounce timer fires with the queue empty, else once the queue empties.
  let seenProgress: string | undefined;
  let bossStale = false;
  let bossTimer: ReturnType<typeof setTimeout> | undefined;

  function scheduleBossReload() {
    clearTimeout(bossTimer);
    bossTimer = setTimeout(() => {
      if (!bossStale || salo.queuedCount !== 0) return;
      bossStale = false;
      reloadBoss();
    }, BOSS_RELOAD_DELAY_MS);
  }

  $effect(() => {
    const p = salo.heroProfile;
    if (!p) return;
    const progress = `${p.level}:${p.xp}`;
    if (seenProgress === undefined) seenProgress = progress;
    if (progress === seenProgress) return;
    seenProgress = progress;
    bossStale = true;
    untrack(scheduleBossReload);
  });
  $effect(() => {
    if (salo.queuedCount === 0 && bossStale) untrack(scheduleBossReload);
  });
  $effect(() => () => clearTimeout(bossTimer));

  // Once the queue drains the server has every queued note and hearth, so the overlay can go.
  // Only `queuedCount` (and the restore finishing) is tracked: `queuedCount` lags `pending`, so
  // reacting to `pending` would drop an edit before its op is queued.
  $effect(() => {
    if (heroStore.ready && salo.queuedCount === 0) untrack(() => heroStore.dropPendingIfSynced());
  });
</script>

{#if !salo.heroProfile || !heroStore.ready}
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
    <div class="flex min-w-0 flex-col gap-3">
      <Segmented
        options={SUBS}
        value={sub}
        onChange={(v) => (sub = v as Sub)}
        ariaLabel="Hero studio"
      />
      <div class="salo-card studio">
        {#if sub === 'customize'}
          <CustomizePanel {draft} onDraft={(d) => (draft = d)} onSave={saveAppearance} />
        {:else if sub === 'shop'}
          <ShopPanel />
        {:else}
          <PainterPanel
            canvas={painterCanvas}
            onCanvas={(c) => (painterCanvas = c)}
            heroGrid={painterGrid}
            onHeroGrid={(g) => {
              painterGrid = g;
              painterDirty = true;
            }}
            tapestry={tapestryDraft}
            onTapestry={(g) => {
              tapestryDraft = g;
              tapestryDirty = true;
            }}
            {draft}
          />
        {/if}
      </div>
    </div>
  </div>
  <RecapSheet open={recapOpen} onClose={() => (recapOpen = false)} />
{/if}

<style>
  .studio {
    min-width: 0;
    margin-bottom: 0;
  }

  .loading {
    margin: 0;
    font-size: 14px;
    color: var(--muted);
  }
</style>
