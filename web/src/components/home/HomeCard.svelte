<script lang="ts">
  // One Home card: today's figure for an area, opening that area when tapped; or, while the area
  // has never been used, a one-line explanation with one action. The Water card adds a round +
  // beside (never inside) the card's own button.
  import Icon, { type IconName } from '../ui/Icon.svelte';

  type Tone = 'teal' | 'sage' | 'amber' | 'terra';

  let {
    title,
    icon,
    tone,
    value = '',
    sub = '',
    teach = null,
    quickAdd = null,
    onOpen,
  }: {
    title: string;
    icon: IconName;
    tone: Tone;
    value?: string;
    sub?: string;
    /** The teaching version: shown instead of the figures. */
    teach?: { line: string; action: string; onAction: () => void } | null;
    quickAdd?: { label: string; onClick: () => void } | null;
    onOpen: () => void;
  } = $props();
</script>

{#snippet head()}
  <span class="top">
    <span class="ico {tone}"><Icon name={icon} size={18} /></span>
    <span class="title">{title}</span>
  </span>
{/snippet}

{#snippet figures()}
  {@render head()}
  <span class="value tabular">{value}</span>
  {#if sub}<span class="sub">{sub}</span>{/if}
{/snippet}

{#if teach}
  <div class="salo-card card">
    {@render head()}
    <p class="line">{teach.line}</p>
    <button type="button" class="text-btn" onclick={teach.onAction}>{teach.action}</button>
  </div>
{:else if quickAdd}
  <!-- The round + sits beside the card's own button, never inside it. -->
  <div class="salo-card card has-plus">
    <button type="button" class="open" onclick={onOpen}>{@render figures()}</button>
    <button type="button" class="plus" aria-label={quickAdd.label} onclick={quickAdd.onClick}>
      <Icon name="plus" size={18} />
    </button>
  </div>
{:else}
  <button type="button" class="salo-card card pressable" onclick={onOpen}>{@render figures()}</button>
{/if}

<style>
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--s-1);
    min-width: 0;
    margin-bottom: 0;
    padding: var(--s-3);
  }

  .pressable {
    min-height: 88px;
    width: 100%;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .open {
    display: flex;
    flex-direction: column;
    gap: var(--s-1);
    min-height: 88px;
    margin: calc(var(--s-3) * -1);
    padding: var(--s-3);
    border: none;
    border-radius: var(--r-card);
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .has-plus .open {
    padding-right: calc(var(--s-3) + 44px);
  }

  .top {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    min-width: 0;
  }

  .ico {
    display: inline-flex;
    flex-shrink: 0;
  }

  .ico.teal {
    color: var(--teal-ink);
  }

  .ico.sage {
    color: var(--sage-ink);
  }

  .ico.amber {
    color: var(--amber-ink);
  }

  .ico.terra {
    color: var(--terra-ink);
  }

  .title {
    margin: 0;
    overflow: hidden;
    font-size: var(--t-sm);
    font-weight: 800;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .value {
    font-family: var(--font-display);
    font-size: var(--t-lg);
    font-weight: 700;
    line-height: 1.2;
    color: var(--cream);
  }

  .sub,
  .line {
    margin: 0;
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--muted);
  }

  .line {
    flex: 1;
  }

  .text-btn {
    align-self: flex-start;
    min-height: 44px;
    margin: 0 calc(var(--s-2) * -1) calc(var(--s-2) * -1);
    padding: 0 var(--s-2);
    border: none;
    border-radius: var(--r-control);
    background: transparent;
    color: var(--sage-ink);
    font: inherit;
    font-size: var(--t-sm);
    font-weight: 800;
    cursor: pointer;
  }

  .plus {
    position: absolute;
    top: var(--s-2);
    right: var(--s-2);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border: none;
    border-radius: 50%;
    background: var(--teal-btn);
    color: var(--on-sage);
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .plus:active {
    transform: scale(0.94);
  }

  @media (prefers-reduced-motion: reduce) {
    .plus {
      transition: none;
    }
  }

  /* Keyboard focus, as the bar and the gates show it. */
  .pressable:focus-visible,
  .open:focus-visible,
  .plus:focus-visible,
  .text-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }
</style>
