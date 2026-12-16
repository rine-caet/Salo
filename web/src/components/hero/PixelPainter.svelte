<script lang="ts">
  // The pixel painter (spec §12): the hero's 16×16 sprite or the 12×12 wall tapestry. The grid
  // is the parent's draft; every stroke hands a new grid to `onChange` and never edits in place.
  import { untrack } from 'svelte';
  import { cloneGrid, PAINTER_PALETTE, type PixelGrid16 } from '../../lib/pixelHero';

  let {
    grid,
    size = 16,
    palette = PAINTER_PALETTE,
    onChange,
    presetLabel,
    onPreset,
    onClear,
  }: {
    grid: PixelGrid16;
    size?: 12 | 16;
    palette?: readonly string[];
    onChange: (next: PixelGrid16) => void;
    presetLabel: string;
    onPreset: () => void;
    onClear: () => void;
  } = $props();

  type Tool = 'brush' | 'eraser' | 'fill' | 'eyedropper';

  const TOOLS: { id: Tool; label: string }[] = [
    { id: 'brush', label: 'Brush' },
    { id: 'eraser', label: 'Eraser' },
    { id: 'fill', label: 'Fill' },
    { id: 'eyedropper', label: 'Pick' },
  ];
  const HISTORY_MAX = 20;

  let tool = $state<Tool>('brush');
  // The painter is mounted once per canvas, so the palette's first colour is read once.
  let activeColor = $state(untrack(() => palette[0] ?? PAINTER_PALETTE[0]));
  let mirrorX = $state(false);
  let history = $state.raw<PixelGrid16[]>([]);
  let canvasEl = $state<HTMLElement | null>(null);

  // Always exactly size×size, whatever shape the draft arrives in.
  const cells = $derived(cloneGrid(grid, size));

  let drawing = false;
  let lastPaintedKey = '';

  function pushUndoSnapshot(snapshot: PixelGrid16) {
    history = [...history.slice(-(HISTORY_MAX - 1)), cloneGrid(snapshot, size)];
  }

  function handleUndo() {
    if (history.length === 0) return;
    const prev = history[history.length - 1];
    history = history.slice(0, -1);
    onChange(prev);
  }

  const inside = (x: number, y: number) => x >= 0 && x < size && y >= 0 && y < size;

  function floodFill(startX: number, startY: number, fillValue: string | null) {
    const target = grid[startY]?.[startX] ?? null;
    if (target === fillValue) return;
    pushUndoSnapshot(grid);
    const next = cloneGrid(grid, size);
    const queue: [number, number][] = [[startX, startY]];
    const visited = new Set<string>();

    while (queue.length > 0) {
      const [x, y] = queue.shift()!;
      const k = `${x},${y}`;
      if (visited.has(k)) continue;
      visited.add(k);
      if (!inside(x, y)) continue;
      if ((next[y][x] ?? null) !== target) continue;
      next[y][x] = fillValue;
      queue.push([x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]);
    }
    onChange(next);
  }

  function applyCell(x: number, y: number, isStart: boolean) {
    if (!inside(x, y)) return;

    if (tool === 'eyedropper') {
      const picked = grid[y]?.[x];
      if (picked) {
        activeColor = picked;
        tool = 'brush';
      }
      return;
    }

    if (tool === 'fill') {
      if (isStart) floodFill(x, y, activeColor.toLowerCase());
      return;
    }

    const key = `${x},${y}`;
    if (!isStart && key === lastPaintedKey) return;
    lastPaintedKey = key;

    const value = tool === 'eraser' ? null : activeColor.toLowerCase();
    const mirrorCol = size - 1 - x;
    const currentVal = grid[y]?.[x] ?? null;
    const mirrorVal = grid[y]?.[mirrorCol] ?? null;

    if (currentVal === value && (!mirrorX || mirrorVal === value)) return;

    if (isStart) pushUndoSnapshot(grid);

    const next = cloneGrid(grid, size);
    next[y][x] = value;
    if (mirrorX) next[y][mirrorCol] = value;
    onChange(next);
  }

  function cellFromPointer(clientX: number, clientY: number): [number, number] | null {
    if (!canvasEl) return null;
    const rect = canvasEl.getBoundingClientRect();
    const relX = clientX - rect.left;
    const relY = clientY - rect.top;
    if (relX < 0 || relY < 0 || relX >= rect.width || relY >= rect.height) return null;
    const x = Math.min(size - 1, Math.max(0, Math.floor((relX / rect.width) * size)));
    const y = Math.min(size - 1, Math.max(0, Math.floor((relY / rect.height) * size)));
    return [x, y];
  }

  function pickSwatch(colour: string) {
    activeColor = colour;
    if (tool === 'eraser') tool = 'brush';
  }

  $effect(() => {
    const el = canvasEl;
    if (!el) return;

    const onDown = (e: PointerEvent) => {
      e.preventDefault();
      el.setPointerCapture?.(e.pointerId);
      drawing = true;
      lastPaintedKey = '';
      const coords = cellFromPointer(e.clientX, e.clientY);
      if (coords) applyCell(coords[0], coords[1], true);
    };

    const onMove = (e: PointerEvent) => {
      if (!drawing) return;
      const coords = cellFromPointer(e.clientX, e.clientY);
      if (coords) applyCell(coords[0], coords[1], false);
    };

    const onUp = () => {
      drawing = false;
      lastPaintedKey = '';
    };

    el.addEventListener('pointerdown', onDown);
    el.addEventListener('pointermove', onMove);
    el.addEventListener('pointerup', onUp);
    el.addEventListener('pointercancel', onUp);

    return () => {
      el.removeEventListener('pointerdown', onDown);
      el.removeEventListener('pointermove', onMove);
      el.removeEventListener('pointerup', onUp);
      el.removeEventListener('pointercancel', onUp);
    };
  });
</script>

<div class="painter">
  <div class="tools">
    {#each TOOLS as t (t.id)}
      <button
        type="button"
        class="salo-btn-secondary pill"
        class:on={tool === t.id}
        aria-pressed={tool === t.id}
        onclick={() => (tool = t.id)}
      >
        {t.label}
      </button>
    {/each}
    <button
      type="button"
      class="salo-btn-secondary pill"
      class:on={mirrorX}
      aria-pressed={mirrorX}
      onclick={() => (mirrorX = !mirrorX)}
    >
      Mirror
    </button>
    <button
      type="button"
      class="salo-btn-secondary pill undo"
      disabled={history.length === 0}
      onclick={handleUndo}
    >
      Undo
    </button>
  </div>

  <div
    bind:this={canvasEl}
    class="canvas {size === 12 ? 'grid-cols-12' : 'grid-cols-16'}"
    role="img"
    aria-label="Pixel canvas, {size} by {size}"
  >
    {#each cells as row, y}
      {#each row as colour, x}
        <div class="cell" class:alt={!colour && (x + y) % 2 === 0} style:background={colour}></div>
      {/each}
    {/each}
  </div>

  <div class="swatches" role="group" aria-label="Colours">
    {#each palette as swatch, i}
      <button
        type="button"
        class="swatch"
        aria-label="Colour {i + 1}"
        aria-pressed={tool !== 'eraser' && activeColor.toLowerCase() === swatch}
        onclick={() => pickSwatch(swatch)}
      >
        <span class="chip" style:background={swatch}></span>
      </button>
    {/each}
    <label class="salo-btn-secondary pill hex" title="Custom colour">
      <span class="dot" style:background={activeColor}></span>
      <span>Hex</span>
      <input
        type="color"
        class="sr-only"
        aria-label="Custom colour"
        bind:value={activeColor}
        onchange={() => {
          if (tool === 'eraser') tool = 'brush';
        }}
      />
    </label>
  </div>

  <div class="utility">
    <button
      type="button"
      class="salo-btn-secondary pill"
      onclick={() => {
        pushUndoSnapshot(grid);
        onPreset();
      }}
    >
      {presetLabel}
    </button>
    <button
      type="button"
      class="salo-btn-secondary pill clear"
      onclick={() => {
        pushUndoSnapshot(grid);
        onClear();
      }}
    >
      Clear
    </button>
  </div>
</div>

<style>
  .painter {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .tools,
  .utility {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  /* Ghost pill: 36px tall, 44px hit area; the 8px gaps keep neighbouring hit areas apart. */
  .pill {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    min-width: 44px;
    min-height: 36px;
    padding: 0 12px;
    color: var(--muted);
    white-space: nowrap;
  }

  .pill::after {
    content: '';
    position: absolute;
    inset: -5px -1px;
  }

  .pill:focus-visible,
  .hex:focus-within {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .pill.on {
    background: var(--raised);
    color: var(--cream);
    box-shadow: var(--shadow-card);
  }

  .undo {
    margin-left: auto;
  }

  .clear {
    color: var(--terra-ink);
  }

  .canvas {
    display: grid;
    width: 100%;
    max-width: 288px;
    aspect-ratio: 1;
    margin: 0 auto;
    overflow: hidden;
    border: 1px solid var(--hair-strong);
    border-radius: var(--r-well);
    background: var(--well);
    touch-action: none;
    user-select: none;
    cursor: crosshair;
  }

  .cell {
    min-width: 0;
    border: 0.5px solid var(--hair);
  }

  .cell.alt {
    background: var(--well);
  }

  .swatches {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
  }

  /* A 24px swatch inside a 44×44 button, so the targets meet without overlapping. */
  .swatch {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: none;
    background: transparent;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .swatch:active {
    transform: scale(0.97);
  }

  .swatch:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
    border-radius: var(--r-well);
  }

  .chip {
    width: 24px;
    height: 24px;
    border: 1px solid var(--hair-strong);
    border-radius: 8px;
  }

  .swatch[aria-pressed='true'] .chip {
    outline: 2px solid var(--cream);
    outline-offset: 2px;
  }

  .hex {
    margin-left: 4px;
    cursor: pointer;
  }

  .dot {
    width: 12px;
    height: 12px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
  }
</style>
