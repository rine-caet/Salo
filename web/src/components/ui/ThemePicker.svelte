<!-- The colour scheme picker (Settings › Appearance and the welcome wizard): one radio per theme,
     each showing that theme's own canvas, card, button and amber ink as a tiny room. -->
<script lang="ts">
  import { THEME_LIST, type Theme } from '../../lib/themes';

  let {
    value,
    onChange,
    label,
  }: {
    value: Theme;
    onChange: (t: Theme) => void;
    label: string;
  } = $props();

  const COLS = 3;
  // Roving tabindex: the chosen theme, or the first one when nothing matches.
  const tabbable = $derived(THEME_LIST.some((t) => t.id === value) ? value : THEME_LIST[0].id);

  function onKeydown(e: KeyboardEvent, index: number) {
    const n = THEME_LIST.length;
    let next: number;
    if (e.key === 'ArrowRight') next = (index + 1) % n;
    else if (e.key === 'ArrowLeft') next = (index - 1 + n) % n;
    else if (e.key === 'ArrowDown') next = (index + COLS) % n;
    else if (e.key === 'ArrowUp') next = (index - COLS + n) % n;
    else return;
    e.preventDefault();
    onChange(THEME_LIST[next].id);
    const group = (e.currentTarget as HTMLElement).closest('[role="radiogroup"]');
    group?.querySelectorAll<HTMLElement>('[role="radio"]')[next]?.focus();
  }
</script>

<div class="grid" role="radiogroup" aria-label={label}>
  {#each THEME_LIST as t, i (t.id)}
    <button
      type="button"
      role="radio"
      aria-checked={t.id === value}
      tabindex={t.id === tabbable ? 0 : -1}
      class="tile"
      class:selected={t.id === value}
      onclick={() => onChange(t.id)}
      onkeydown={(e) => onKeydown(e, i)}
    >
      <span
        class="room"
        aria-hidden="true"
        style="--sw-canvas: {t.swatch.canvas}; --sw-card: {t.swatch.card}; --sw-button: {t.swatch.button}; --sw-ink: {t.swatch.ink}"
      >
        <span class="card">
          <span class="ink"></span>
          <span class="btn"></span>
        </span>
      </span>
      <span class="name">{t.label}</span>
    </button>
  {/each}
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--s-2);
    width: 100%;
  }

  .tile {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
    min-width: 0;
    min-height: 44px;
    padding: 6px;
    border: 1px solid var(--hair);
    border-radius: var(--r-control);
    background: var(--well);
    color: color-mix(in srgb, var(--cream) 70%, var(--muted));
    font: inherit;
    font-size: var(--t-xs);
    font-weight: 700;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      border-color var(--ease-cozy),
      color var(--ease-cozy);
  }

  .tile:active {
    transform: scale(0.97);
  }

  .tile:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .tile.selected {
    border-color: transparent;
    color: var(--cream);
    box-shadow: 0 0 0 2px var(--sage-ink);
  }

  /* A tiny room in the theme's own colours; the grey edge shows on light and dark pages alike. */
  .room {
    display: flex;
    align-items: flex-end;
    height: 44px;
    padding: 6px 6px 0;
    border-radius: 8px;
    background: var(--sw-canvas);
    border: 1px solid rgba(128, 128, 128, 0.35);
  }

  .card {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    width: 100%;
    height: 30px;
    padding: 5px 6px;
    border-radius: 6px 6px 0 0;
    background: var(--sw-card);
  }

  .ink {
    width: 55%;
    height: 4px;
    border-radius: 2px;
    background: var(--sw-ink);
  }

  .btn {
    align-self: flex-end;
    width: 40%;
    height: 8px;
    border-radius: 4px;
    background: var(--sw-button);
  }

  .name {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    text-align: center;
  }
</style>
