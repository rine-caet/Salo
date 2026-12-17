<script lang="ts">
  // The trend: raw weigh-ins in sage, the 7-day average in a fainter sage ink, the goal as a
  // dashed teal line and milestone flags at the right edge. Moving over it (or the arrow keys)
  // snaps to the nearest day and reads it out above the plot.
  import type { WeightPoint } from '../../lib/types/weight';
  import { formatWeight } from '../../lib/units';
  import { chartModel, dayLabel } from '../../lib/weight';

  let {
    points,
    avg,
    goalKg,
    flags,
    imperial,
    today,
  }: {
    points: WeightPoint[];
    avg: number[];
    goalKg: number | null;
    flags: { kg: number; reached: boolean; label: string }[];
    imperial: boolean;
    today: string;
  } = $props();

  const H = 156;
  const PAD = 16;
  /** Room at the right edge for the flags. */
  const FLAG_GUTTER = 16;
  /** Above this many days the line carries the story; only the latest and the selected dot show. */
  const MAX_DOTS = 60;

  let width = $state(0);
  let selectedDate = $state<string | null>(null);

  const w = $derived(Math.max(160, Math.round(width)));
  /** Room at the right edge for the direct end labels. */
  const LABEL_GUTTER = 40;
  const plotW = $derived((flags.length > 0 ? w - FLAG_GUTTER : w) - LABEL_GUTTER);
  const model = $derived(chartModel(points, avg, goalKg, flags, plotW, H, PAD));
  const selIndex = $derived(model.dots.findIndex((d) => d.point.date === selectedDate));
  const sel = $derived(selIndex >= 0 ? model.dots[selIndex] : null);
  const last = $derived(model.dots.length > 0 ? model.dots[model.dots.length - 1] : null);
  const readout = $derived(sel ? `${dayLabel(sel.point.date, today)} · ${formatWeight(sel.point.kg, imperial)}` : '');
  const flagX = $derived(plotW + FLAG_GUTTER / 2 - 3);
  const unitDigits = (kg: number) => formatWeight(kg, imperial).replace(/\s*(kg|lb)$/, '');

  /** The labels at the right end of the lines, nudged apart so they never overlap. */
  const endLabels = $derived.by(() => {
    const items: { text: string; y: number; cls: string }[] = [];
    if (last) items.push({ text: unitDigits(last.point.kg), y: last.y, cls: 'raw' });
    if (model.avgY !== null && model.dots.length > 1) items.push({ text: 'avg', y: model.avgY, cls: 'avg' });
    if (model.goalY !== null) items.push({ text: 'goal', y: model.goalY, cls: 'goal' });
    items.sort((a, b) => a.y - b.y);
    for (let i = 1; i < items.length; i += 1) items[i].y = Math.max(items[i].y, items[i - 1].y + 14);
    return items;
  });

  function nearest(x: number): number {
    let best = 0;
    for (let i = 1; i < model.dots.length; i += 1) {
      if (Math.abs(model.dots[i].x - x) < Math.abs(model.dots[best].x - x)) best = i;
    }
    return best;
  }

  function pick(e: PointerEvent) {
    if (model.dots.length === 0) return;
    const box = (e.currentTarget as SVGSVGElement).getBoundingClientRect();
    selectedDate = model.dots[nearest(e.clientX - box.left)].point.date;
  }

  function leave(e: PointerEvent) {
    // A finger lifting keeps its reading; a mouse leaving clears it.
    if (e.pointerType === 'mouse') selectedDate = null;
  }

  function onKeydown(e: KeyboardEvent) {
    const n = model.dots.length;
    if (n === 0) return;
    const at = selIndex >= 0 ? selIndex : n - 1;
    let next: number;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowDown') next = Math.max(0, selIndex >= 0 ? at - 1 : at);
    else if (e.key === 'ArrowRight' || e.key === 'ArrowUp') next = Math.min(n - 1, selIndex >= 0 ? at + 1 : at);
    else if (e.key === 'Home') next = 0;
    else if (e.key === 'End') next = n - 1;
    else if (e.key === 'Escape') {
      selectedDate = null;
      return;
    } else return;
    e.preventDefault();
    selectedDate = model.dots[next].point.date;
  }
</script>

<div class="chart">
  <p class="readout tabular">{readout}</p>
  <div class="plot" bind:clientWidth={width}>
    {#if width > 0}
      <svg
        width={w}
        height={H}
        viewBox="0 0 {w} {H}"
        role="slider"
        tabindex="0"
        aria-label="Weight trend"
        aria-valuemin={0}
        aria-valuemax={Math.max(0, model.dots.length - 1)}
        aria-valuenow={selIndex >= 0 ? selIndex : Math.max(0, model.dots.length - 1)}
        aria-valuetext={readout ||
          (last ? `${dayLabel(last.point.date, today)} · ${formatWeight(last.point.kg, imperial)}` : '')}
        onpointerdown={pick}
        onpointermove={pick}
        onpointerleave={leave}
        onkeydown={onKeydown}
      >
        {#if model.goalY !== null}
          <line
            class="goal"
            x1={PAD / 2}
            y1={model.goalY}
            x2={plotW - PAD / 2}
            y2={model.goalY}
          />
        {/if}

        {#if model.avgPath && model.dots.length > 1}
          <path class="avg" d={model.avgPath} />
        {/if}
        {#if model.dots.length > 1}
          <path class="raw" d={model.path} />
        {/if}

        {#if sel}
          <line class="cursor" x1={sel.x} y1={PAD / 2} x2={sel.x} y2={H - PAD / 2} />
        {/if}

        {#each model.dots as d, i (d.point.date)}
          {@const isLast = i === model.dots.length - 1}
          {#if isLast || model.dots.length <= MAX_DOTS || d === sel}
            <circle
              class="dot"
              class:now={isLast && d.point.date === today}
              cx={d.x}
              cy={d.y}
              r={isLast ? 5 : 3.5}
            />
          {/if}
        {/each}

        {#if sel}
          <circle class="ring" cx={sel.x} cy={sel.y} r="8" />
        {/if}

        <text class="ylab" x="0" y="10">{unitDigits(model.hiKg)}</text>
        <text class="ylab" x="0" y={H - 2}>{unitDigits(model.loKg)}</text>

        {#each endLabels as l (l.cls)}
          <text class="endlab {l.cls}" x={plotW + (flags.length > 0 ? FLAG_GUTTER : 0) + 6} y={l.y + 4}>{l.text}</text>
        {/each}

        {#each model.flags as f, i (i)}
          <g class="flag" class:reached={f.reached}>
            <title>{f.label}</title>
            <line x1={flagX} y1={f.y} x2={flagX} y2={f.y - 13} />
            <path d="M{flagX} {f.y - 13} l8 3.5 l-8 3.5 Z" />
            <circle cx={flagX} cy={f.y} r="1.75" />
          </g>
        {/each}
      </svg>
    {/if}
  </div>
  {#if model.dots.length > 0}
    <div class="axis" class:single={model.dots.length === 1}>
      <span>{dayLabel(model.dots[0].point.date, today)}</span>
      {#if model.dots.length > 1 && last}
        <span>{dayLabel(last.point.date, today)}</span>
      {/if}
    </div>
  {/if}
</div>

<style>
  .chart {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .readout {
    min-height: 20px;
    margin: 0;
    font-size: var(--t-sm);
    font-weight: 700;
    color: var(--cream);
    text-align: center;
  }

  .plot {
    width: 100%;
    min-width: 0;
    height: 156px;
  }

  svg {
    display: block;
    overflow: visible;
    border-radius: var(--r-well);
    touch-action: pan-y;
    cursor: crosshair;
  }

  svg:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .goal:not(text) {
    stroke: var(--teal-ink);
    stroke-width: 1.5;
    stroke-dasharray: 5 5;
  }

  .avg:not(text) {
    fill: none;
    stroke: var(--sage-ink);
    stroke-width: 2;
    stroke-opacity: 0.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .raw:not(text) {
    fill: none;
    stroke: var(--sage);
    stroke-width: 2.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .cursor {
    stroke: var(--hair-strong);
    stroke-width: 1;
  }

  .dot {
    fill: var(--sage);
    stroke: var(--card);
    stroke-width: 1.5;
  }

  .dot.now {
    fill: var(--amber);
  }

  .ring {
    fill: none;
    stroke: var(--cream);
    stroke-width: 1.5;
  }

  .ylab {
    font-size: var(--t-xs);
    font-weight: 600;
    fill: var(--muted);
  }

  .endlab {
    font-size: var(--t-xs);
    font-weight: 800;
    fill: var(--muted);
  }

  .endlab.raw {
    fill: var(--sage-ink);
  }

  .endlab.goal {
    fill: var(--teal-ink);
  }

  .flag line {
    stroke: var(--muted);
    stroke-width: 1.5;
    stroke-linecap: round;
  }

  .flag path,
  .flag circle {
    fill: var(--muted);
  }

  .flag.reached line {
    stroke: var(--sage);
  }

  .flag.reached path,
  .flag.reached circle {
    fill: var(--sage);
  }

  .axis {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
  }

  .axis.single {
    justify-content: center;
  }
</style>
