<!-- Underlined tabs for switching between views of one screen. -->
<script lang="ts">
  let {
    options,
    value,
    onChange,
    ariaLabel,
  }: {
    options: { value: string; label: string }[];
    value: string;
    onChange: (v: string) => void;
    ariaLabel: string;
  } = $props();

  function onKeydown(e: KeyboardEvent, index: number) {
    let next: number;
    if (e.key === 'ArrowRight') next = (index + 1) % options.length;
    else if (e.key === 'ArrowLeft') next = (index - 1 + options.length) % options.length;
    else return;
    e.preventDefault();
    onChange(options[next].value);
    const bar = (e.currentTarget as HTMLElement).closest('[role="tablist"]');
    bar?.querySelectorAll<HTMLElement>('[role="tab"]')[next]?.focus();
  }
</script>

<div class="tabs" role="tablist" aria-label={ariaLabel}>
  {#each options as o, i (o.value)}
    <button
      type="button"
      role="tab"
      aria-selected={o.value === value}
      tabindex={o.value === value ? 0 : -1}
      class="tab"
      class:on={o.value === value}
      onclick={() => onChange(o.value)}
      onkeydown={(e) => onKeydown(e, i)}
    >
      {o.label}
    </button>
  {/each}
</div>

<style>
  .tabs {
    display: flex;
    gap: var(--s-5);
    margin-bottom: var(--s-3);
    border-bottom: 1px solid var(--hair-strong);
    overflow-x: auto;
    scrollbar-width: none;
  }

  .tab {
    position: relative;
    min-height: 44px;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: var(--t-sm);
    font-weight: 700;
    white-space: nowrap;
    cursor: pointer;
    transition: color var(--ease-cozy);
  }

  .tab.on {
    color: var(--cream);
  }

  .tab.on::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 2px;
    border-radius: 2px;
    background: var(--amber-ink);
  }

  .tab:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
    border-radius: 4px;
  }
</style>
