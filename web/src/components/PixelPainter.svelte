<script lang="ts">
  import { cloneGrid16, PAINTER_PALETTE, type PixelGrid16 } from '../lib/pixelHero';

  let {
    grid,
    onChange,
    onCopyFromHero,
    onClear,
  }: {
    grid: PixelGrid16;
    onChange: (next: PixelGrid16) => void;
    onCopyFromHero: () => void;
    onClear: () => void;
  } = $props();

  type Tool = 'brush' | 'eraser' | 'fill' | 'eyedropper';

  let tool = $state<Tool>('brush');
  let activeColor = $state('#7d2b2b');
  let mirrorX = $state(false);
  let history = $state<PixelGrid16[]>([]);
  let canvasEl = $state<HTMLElement | null>(null);

  let drawing = false;
  let lastPaintedKey = '';

  function pushUndoSnapshot(snapshot: PixelGrid16) {
    history = [...history.slice(-19), cloneGrid16(snapshot)];
  }

  function handleUndo() {
    if (history.length === 0) return;
    const prev = history[history.length - 1];
    history = history.slice(0, -1);
    onChange(prev);
  }

  function floodFill(startX: number, startY: number, fillValue: string | null) {
    const target = grid[startY]?.[startX] ?? null;
    if (target === fillValue) return;
    pushUndoSnapshot(grid);
    const next = cloneGrid16(grid);
    const queue: [number, number][] = [[startX, startY]];
    const visited = new Set<string>();

    while (queue.length > 0) {
      const [x, y] = queue.shift()!;
      const k = `${x},${y}`;
      if (visited.has(k)) continue;
      visited.add(k);
      if (x < 0 || x >= 16 || y < 0 || y >= 16) continue;
      if ((next[y][x] ?? null) !== target) continue;
      next[y][x] = fillValue;
      queue.push([x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]);
    }
    onChange(next);
  }

  function applyCell(x: number, y: number, isStart: boolean) {
    if (x < 0 || x >= 16 || y < 0 || y >= 16) return;

    if (tool === 'eyedropper') {
      const picked = grid[y]?.[x];
      if (picked) {
        activeColor = picked;
        tool = 'brush';
      }
      return;
    }

    if (tool === 'fill') {
      if (isStart) {
        floodFill(x, y, activeColor.toLowerCase());
      }
      return;
    }

    const key = `${x},${y}`;
    if (!isStart && key === lastPaintedKey) return;
    lastPaintedKey = key;

    const value = tool === 'eraser' ? null : activeColor.toLowerCase();
    const mirrorCol = 15 - x;
    const currentVal = grid[y]?.[x] ?? null;
    const mirrorVal = grid[y]?.[mirrorCol] ?? null;

    if (currentVal === value && (!mirrorX || mirrorVal === value)) {
      return;
    }

    if (isStart) {
      pushUndoSnapshot(grid);
    }

    const next = cloneGrid16(grid);
    next[y][x] = value;
    if (mirrorX) {
      next[y][mirrorCol] = value;
    }
    onChange(next);
  }

  function cellFromPointer(clientX: number, clientY: number): [number, number] | null {
    if (!canvasEl) return null;
    const rect = canvasEl.getBoundingClientRect();
    const relX = clientX - rect.left;
    const relY = clientY - rect.top;
    if (relX < 0 || relY < 0 || relX >= rect.width || relY >= rect.height) return null;
    const x = Math.min(15, Math.max(0, Math.floor((relX / rect.width) * 16)));
    const y = Math.min(15, Math.max(0, Math.floor((relY / rect.height) * 16)));
    return [x, y];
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

<div class="space-y-3">
  <!-- Tool bar -->
  <div class="flex flex-wrap items-center gap-1.5">
    {#each [
      ['brush', 'Brush'],
      ['eraser', 'Eraser'],
      ['fill', 'Fill'],
      ['eyedropper', 'Pick'],
    ] as [toolId, toolLabel]}
      <button
        type="button"
        onclick={() => (tool = toolId as Tool)}
        class="rounded-xl border px-2.5 py-1.5 text-xs font-bold transition {tool === toolId
          ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
          : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
      >
        {toolLabel}
      </button>
    {/each}

    <button
      type="button"
      onclick={() => (mirrorX = !mirrorX)}
      class="rounded-xl border px-2.5 py-1.5 text-xs font-bold transition {mirrorX
        ? 'border-[var(--purple)] bg-[var(--purple-soft)] text-[var(--purple)]'
        : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
    >
      Mirror X
    </button>

    <button
      type="button"
      disabled={history.length === 0}
      onclick={handleUndo}
      class="ml-auto rounded-xl border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1.5 text-xs font-bold text-[var(--text-muted)] disabled:opacity-40"
    >
      Undo
    </button>
  </div>

  <!-- 16x16 Interactive Canvas -->
  <div class="flex justify-center">
    <div
      bind:this={canvasEl}
      class="grid aspect-square w-full max-w-[288px] touch-none select-none grid-cols-16 overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg-input)] shadow-inner"
    >
      {#each grid as row, y}
        {#each row as color, x}
          <div
            class="border-[0.5px] border-[var(--border)]/35"
            style="background: {color ??
              ((x + y) % 2 === 0 ? 'var(--accent-soft)' : 'transparent')};"
          ></div>
        {/each}
      {/each}
    </div>
  </div>

  <!-- Color Palette -->
  <div class="flex flex-wrap items-center gap-1.5">
    {#each PAINTER_PALETTE as swatch}
      <button
        type="button"
        aria-label={`Color ${swatch}`}
        onclick={() => {
          activeColor = swatch;
          if (tool === 'eraser') tool = 'brush';
        }}
        class="h-6 w-6 rounded-lg border-2 transition"
        style="background: {swatch}; border-color: {activeColor.toLowerCase() === swatch &&
        tool !== 'eraser'
          ? '#ffffff'
          : 'var(--border)'};"
      ></button>
    {/each}

    <label
      class="ml-1 flex h-6 cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-[var(--bg-input)] px-2 text-[11px] font-semibold text-[var(--text-muted)]"
      title="Custom hex color"
    >
      <span class="h-3 w-3 rounded-full border border-white/30" style="background: {activeColor};"></span>
      <span>Hex</span>
      <input
        type="color"
        bind:value={activeColor}
        onchange={() => {
          if (tool === 'eraser') tool = 'brush';
        }}
        class="sr-only"
      />
    </label>
  </div>

  <!-- Utility Actions -->
  <div class="flex flex-wrap gap-2">
    <button
      type="button"
      onclick={() => {
        pushUndoSnapshot(grid);
        onCopyFromHero();
      }}
      class="salo-btn-secondary flex-1 py-2 text-xs"
    >
      Copy Modular Hero
    </button>
    <button
      type="button"
      onclick={() => {
        pushUndoSnapshot(grid);
        onClear();
      }}
      class="salo-btn-secondary py-2 px-3 text-xs text-[var(--rose)]"
    >
      Clear
    </button>
  </div>
</div>
