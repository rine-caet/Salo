<!-- A choice between a few values (theme, units, meal…). Views use TabBar; filters use Chips. -->
<script lang="ts">
  let {
    options,
    value,
    onChange,
    ariaLabel,
    perRow,
  }: {
    options: { value: string; label: string }[];
    value: string;
    onChange: (v: string) => void;
    ariaLabel: string;
    /** Wraps the options into pill rows of this many, still one radio group (e.g. 3 + 3). */
    perRow?: number;
  } = $props();

  // Roving tabindex: the selected radio, or the first one when nothing matches.
  const tabbable = $derived(options.some((o) => o.value === value) ? value : options[0]?.value);

  const rows = $derived.by(() => {
    const n = perRow && perRow > 0 ? perRow : options.length;
    const out: { value: string; label: string }[][] = [];
    for (let i = 0; i < options.length; i += n) out.push(options.slice(i, i + n));
    return out;
  });

  function onKeydown(e: KeyboardEvent, index: number) {
    let next: number;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') next = (index + 1) % options.length;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') next = (index - 1 + options.length) % options.length;
    else return;
    e.preventDefault();
    onChange(options[next].value);
    const group = (e.currentTarget as HTMLElement).closest('[role="radiogroup"]');
    group?.querySelectorAll<HTMLElement>('[role="radio"]')[next]?.focus();
  }
</script>

{#snippet seg(o: { value: string; label: string }, i: number)}
  <button
    type="button"
    role="radio"
    aria-checked={o.value === value}
    tabindex={o.value === tabbable ? 0 : -1}
    class="seg"
    class:selected={o.value === value}
    onclick={() => onChange(o.value)}
    onkeydown={(e) => onKeydown(e, i)}
  >
    <span class="text">{o.label}</span>
  </button>
{/snippet}

{#if rows.length <= 1}
  <div class="track" role="radiogroup" aria-label={ariaLabel}>
    {#each options as o, i (o.value)}
      {@render seg(o, i)}
    {/each}
  </div>
{:else}
  <div class="rows" role="radiogroup" aria-label={ariaLabel}>
    {#each rows as row, r (r)}
      <div class="track">
        {#each row as o, j (o.value)}
          {@render seg(o, r * (perRow ?? 0) + j)}
        {/each}
      </div>
    {/each}
  </div>
{/if}

<style>
  .rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
  }

  .track {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: minmax(0, 1fr);
    gap: 2px;
    width: 100%;
    padding: 3px;
    border-radius: var(--r-control);
    background: var(--well);
    border: 1px solid var(--hair);
  }

  .seg {
    position: relative;
    min-width: 0;
    min-height: 36px;
    padding: 0 8px;
    border: 1px solid transparent;
    border-radius: 9px;
    background: transparent;
    /* Unselected labels: cream mixed toward muted, readable on the well in every theme. */
    color: color-mix(in srgb, var(--cream) 70%, var(--muted));
    font: inherit;
    font-size: var(--t-sm);
    font-weight: 700;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy),
      color var(--ease-cozy);
  }

  .text {
    display: block;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  /* 36px pill, 44px hit area (the 1px button border + 4px beyond it). */
  .seg::after {
    content: '';
    position: absolute;
    inset: -5px -1px;
  }

  .seg:active {
    transform: scale(0.97);
  }

  .seg:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .seg.selected {
    background: var(--raised);
    border-color: var(--hair-strong);
    color: var(--cream);
    box-shadow: var(--tray-edge);
  }
</style>
