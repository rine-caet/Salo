<script lang="ts">
  // The Hero tab's first card (spec §12): level and gold badges, the diorama window, XP and HP,
  // and the Evening recap pillow. Silkscreen (`font-pixel`) is the mockup's, kept on purpose.
  import { pct, recapGlows } from '../../lib/hero';
  import { minuteOfDay } from '../../lib/light';
  import { salo } from '../../lib/state.svelte';
  import type { PixelGrid } from '../../lib/types/hero';
  import Icon from '../ui/Icon.svelte';
  import Diorama from './Diorama.svelte';

  let {
    hero,
    pet,
    tapestry,
    onRecap,
  }: {
    hero: PixelGrid;
    pet: PixelGrid | null;
    tapestry: PixelGrid;
    onRecap: () => void;
  } = $props();

  const profile = $derived(salo.heroProfile);

  // The recap pillow glows from 18:00; checked at every minute boundary.
  let minute = $state(minuteOfDay(new Date()));
  const glows = $derived(recapGlows(minute));

  $effect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const tick = () => {
      minute = minuteOfDay(new Date());
      timer = setTimeout(tick, 60_000 - (Date.now() % 60_000) + 50);
    };
    tick();
    return () => clearTimeout(timer);
  });
</script>

{#if profile}
  <section class="salo-card hero-card" aria-label="Your hero">
    <div class="head">
      <div class="who">
        <h2 class="name">{profile.hero_name}</h2>
        <p class="sub tabular">
          <span class="level">Lv. {profile.level}</span>
          <span aria-hidden="true">·</span>
          <span class="gold">{profile.coins} gold</span>
        </p>
      </div>
      <button
        type="button"
        class="gear"
        aria-label="Settings"
        onclick={() => salo.setTab('settings')}
      >
        <Icon name="gears" size={24} />
      </button>
    </div>

    <Diorama {hero} {pet} {tapestry} mode={salo.preferences.light_mode} />

    <div class="stats">
      <div>
        <div class="font-pixel stat-label">
          <span class="xp">XP</span>
          <span class="tabular">{profile.xp}/{profile.xp_to_next}</span>
        </div>
        <div class="track" aria-hidden="true">
          <div class="fill xp-fill" style:width="{pct(profile.xp, profile.xp_to_next)}%"></div>
        </div>
      </div>
      <div>
        <div class="font-pixel stat-label">
          <span class="hp">HP</span>
          <span class="tabular">{profile.hp}/{profile.max_hp}</span>
        </div>
        <div class="track" aria-hidden="true">
          <div class="fill hp-fill" style:width="{pct(profile.hp, profile.max_hp)}%"></div>
        </div>
      </div>
    </div>

    <button type="button" class="recap" class:glow={glows} onclick={onRecap}>Evening recap</button>
  </section>
{/if}

<style>
  .hero-card {
    display: flex;
    flex-direction: column;
    margin-bottom: 0;
    gap: 10px;
    min-width: 0;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
  }

  .who {
    min-width: 0;
  }

  .name {
    margin: 0;
    overflow-wrap: anywhere;
    font-size: var(--t-lg);
    font-weight: 800;
    line-height: 1.2;
    color: var(--cream);
  }

  .sub {
    display: flex;
    gap: var(--s-1);
    margin: 0;
    font-size: var(--t-sm);
    font-weight: 700;
    color: var(--muted);
  }

  .level,
  .gold {
    color: var(--amber-ink);
    white-space: nowrap;
  }

  .gear {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: 1px solid var(--hair);
    border-radius: var(--r-control);
    background: var(--card);
    color: var(--cream);
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .gear:active {
    transform: scale(0.97);
  }

  .gear:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .stat-label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    margin-bottom: 4px;
    font-size: 9px;
    letter-spacing: 0.03em;
    color: var(--cream);
  }

  .xp {
    color: var(--amber-ink);
  }

  .hp {
    color: var(--terra-ink);
  }

  .track {
    height: 8px;
    overflow: hidden;
    border: 1px solid var(--hair);
    border-radius: 999px;
    background: var(--well);
  }

  .fill {
    height: 100%;
  }

  .xp-fill {
    background: var(--amber);
  }

  .hp-fill {
    background: var(--terra);
  }

  .recap {
    width: 100%;
    min-height: 44px;
    padding: 10px;
    border: none;
    border-radius: 999px;
    background: var(--amber);
    color: var(--espresso);
    font: inherit;
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      box-shadow var(--ease-snappy);
  }

  .recap:active {
    transform: scale(0.97);
  }

  .recap:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .recap.glow {
    box-shadow: 0 0 18px color-mix(in srgb, var(--amber) 45%, transparent);
  }
</style>
