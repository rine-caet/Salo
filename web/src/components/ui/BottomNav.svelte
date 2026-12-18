<script lang="ts">
  import { navTabs, type TabId } from '../../lib/appearance';
  import { isTextEntry, navHidden } from '../../lib/navLayout';
  import Icon, { type IconName } from './Icon.svelte';

  let {
    active,
    nutritionOnly,
    onSelect,
    onAdd,
  }: {
    active: TabId;
    nutritionOnly: boolean;
    onSelect: (t: TabId) => void;
    onAdd: () => void;
  } = $props();

  const LABELS: Partial<Record<TabId, string>> = {
    home: 'Home',
    workout: 'Train',
    diet: 'Food',
    plan: 'Plan',
    hero: 'Profile',
    settings: 'Settings',
  };
  const ICONS: Partial<Record<TabId, IconName>> = {
    home: 'home',
    workout: 'workout',
    diet: 'diet',
    plan: 'plan',
    hero: 'profile',
    settings: 'gears',
  };

  // Train, Food, (+), then Plan and Profile (or Settings in nutrition-only mode).
  const cells = $derived.by(() => {
    const tabs = navTabs(nutritionOnly);
    return [...tabs.slice(0, 2), 'add' as const, ...tabs.slice(2)];
  });

  // Hidden while the on-screen keyboard is open, so it never covers a field. Browsers shrink the
  // visual viewport; the Android WebView resizes the whole page, so a focused text field counts too.
  let keyboard = $state(false);
  let typing = $state(false);
  const hidden = $derived(keyboard || typing);
  $effect(() => {
    const vv = window.visualViewport;
    const update = () => {
      if (vv) keyboard = navHidden(vv.height, window.innerHeight);
    };
    const onFocus = () => (typing = isTextEntry(document.activeElement as HTMLElement | null));
    update();
    vv?.addEventListener('resize', update);
    document.addEventListener('focusin', onFocus);
    document.addEventListener('focusout', () => setTimeout(onFocus, 0));
    return () => {
      vv?.removeEventListener('resize', update);
      document.removeEventListener('focusin', onFocus);
    };
  });
</script>

<nav class="plank" class:hidden aria-label="Primary" style="--cols: {cells.length}">
  {#each cells as cell (cell)}
    {#if cell === 'add'}
      <button type="button" class="add" aria-label="Add" title="Add" onclick={onAdd}>
        <Icon name="plus" size={26} />
      </button>
    {:else}
      <button
        type="button"
        class="cell"
        class:on={active === cell}
        aria-current={active === cell ? 'page' : undefined}
        onclick={() => onSelect(cell)}
      >
        <Icon name={ICONS[cell] ?? 'plan'} size={22} active={active === cell} />
        <span class="label">{LABELS[cell]}</span>
        <span class="dot" aria-hidden="true"></span>
      </button>
    {/if}
  {/each}
</nav>

<style>
  /* A solid wooden plank with a faint grain; the active slot glows like a lantern. */
  .plank {
    position: relative;
    z-index: 20;
    flex-shrink: 0;
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    align-items: center;
    gap: var(--s-1);
    min-height: var(--nav-h);
    padding: var(--s-2) var(--s-2) var(--s-1);
    border-top: 1px solid var(--hair-strong);
    background:
      repeating-linear-gradient(
        90deg,
        rgba(255, 240, 220, 0.018) 0 2px,
        transparent 2px 9px,
        rgba(0, 0, 0, 0.05) 9px 10px,
        transparent 10px 23px
      ),
      color-mix(in srgb, var(--raised) 85%, var(--canvas));
    box-shadow: inset 0 1px 0 rgba(255, 240, 220, 0.06);
  }

  /* Wide screens: the bar stays at the bottom, phone-width and centred. */
  @media (min-width: 900px) {
    .plank {
      width: min(100%, 480px);
      margin: 0 auto;
      border: 1px solid var(--hair-strong);
      border-bottom: none;
      border-radius: var(--r-card) var(--r-card) 0 0;
    }
  }

  .plank.hidden {
    display: none;
  }

  .cell {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    min-width: 44px;
    min-height: 48px;
    padding: 0;
    border: none;
    border-radius: var(--r-control);
    background: transparent;
    color: var(--muted);
    font: inherit;
    cursor: pointer;
    transition: color var(--ease-cozy);
  }

  .label {
    font-size: var(--t-xs);
    font-weight: 700;
    line-height: 1.2;
  }

  .dot {
    width: 4px;
    height: 4px;
    border-radius: 50%;
    background: transparent;
  }

  .cell.on {
    color: var(--amber-ink);
    background: radial-gradient(ellipse 60% 70% at 50% 45%, var(--amber-soft), transparent 75%);
  }

  .cell.on .dot {
    background: var(--amber-ink);
  }

  .cell:focus-visible,
  .add:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .add {
    justify-self: center;
    display: grid;
    place-items: center;
    width: 64px;
    height: 48px;
    padding: 0;
    border: none;
    border-radius: 14px;
    background: var(--sage-btn);
    box-shadow: inset 0 1px 0 color-mix(in srgb, var(--sage-btn) 70%, white);
    color: var(--on-sage);
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .add:active,
  .cell:active {
    transform: scale(0.97);
  }
</style>
