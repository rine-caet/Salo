<script lang="ts">
  // The Weekly Boss card (spec §12): name, HP bar, reward line and the badges won so far.
  import { pct } from '../../lib/hero';
  import { heroStore } from '../../lib/stores/hero.svelte';
  import Icon from '../ui/Icon.svelte';

  const boss = $derived(heroStore.boss);
  const defeated = $derived(Boolean(boss?.defeated_at));
  const hpPct = $derived(boss && !defeated ? pct(boss.hp_remaining, boss.max_hp) : 0);
</script>

<section class="salo-card boss-card" class:flash={heroStore.bossFlash} aria-label="Weekly boss">
  {#if boss}
    <div class="row">
      <span class="label">Weekly boss</span>
      {#if defeated}
        <span class="defeated"><Icon name="check" size={14} />Defeated</span>
      {:else}
        <span class="hp tabular">{boss.hp_remaining} / {boss.max_hp} HP</span>
      {/if}
    </div>
    <div class="name font-display">{boss.name}</div>
    <div class="track" aria-hidden="true">
      <div class="fill" style:width="{hpPct}%"></div>
    </div>
    <div class="reward tabular">Reward: {boss.reward_coins} gold · {boss.badge_name}</div>
    {#if boss.badges.length > 0}
      <!-- Focusable so the row scrolls by keyboard too. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <ul class="badges flex flex-nowrap overflow-x-auto" aria-label="Badges" tabindex="0">
        {#each boss.badges as badge (`${badge.badge_key}:${badge.week_start}`)}
          <li class="font-pixel badge" title="{badge.badge_name} · week of {badge.week_start}">
            {badge.badge_name}
          </li>
        {/each}
      </ul>
    {/if}
  {:else if heroStore.bossSettled}
    <p class="offline">The weekly boss appears once you're online.</p>
  {:else}
    <p class="offline">Loading…</p>
  {/if}
</section>

<style>
  .boss-card {
    display: flex;
    flex-direction: column;
    margin-bottom: 0;
    gap: 6px;
    min-width: 0;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 11px;
    font-weight: 800;
  }

  .label {
    text-transform: uppercase;
    color: var(--terra-ink);
    white-space: nowrap;
  }

  .hp {
    color: var(--cream);
    white-space: nowrap;
  }

  .defeated {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--sage-ink);
    white-space: nowrap;
  }

  .name {
    min-width: 0;
    overflow: hidden;
    font-size: 15px;
    font-weight: 700;
    letter-spacing: -0.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--cream);
  }

  .track {
    height: 10px;
    overflow: hidden;
    border: 1px solid var(--hair);
    border-radius: 999px;
    background: var(--well);
  }

  .fill {
    height: 100%;
    background: var(--terra);
    transition: width var(--ease-cozy);
  }

  .reward {
    font-size: 11px;
    color: var(--muted);
  }

  .badges {
    gap: 6px;
    border-radius: 999px;
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
    scrollbar-width: thin;
  }

  .badge {
    flex-shrink: 0;
    padding: 4px 8px;
    border-radius: 999px;
    background: var(--amber-soft);
    color: var(--amber-ink);
    font-size: 9px;
    letter-spacing: 0.03em;
    white-space: nowrap;
  }

  .badges:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .offline {
    margin: 0;
    font-size: 14px;
    color: var(--muted);
  }

  .flash {
    animation: boss-hit 380ms ease;
  }

  @keyframes boss-hit {
    0% {
      filter: brightness(1);
    }
    35% {
      filter: brightness(1.6);
      box-shadow: 0 0 18px color-mix(in srgb, var(--amber) 65%, transparent);
    }
    100% {
      filter: brightness(1);
    }
  }
</style>
