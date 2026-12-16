<script lang="ts">
  import { onMount } from 'svelte';
  import { salo } from '../lib/state.svelte';
  import { formatWeight, kgToLb, lbToKg } from '../lib/units';

  let inputWeight = $state('');

  const weights = $derived(salo.weights);
  const stats = $derived(salo.statsSummary);
  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const latestKg = $derived(
    weights.length > 0
      ? weights[weights.length - 1].weight_kg
      : (salo.profile?.current_weight_kg ?? 70),
  );

  onMount(() => void salo.loadProgressData());

  $effect(() => {
    if (salo.refreshVersion > 0) {
      void salo.loadProgressData();
    }
  });

  function saveWeight() {
    const raw = Number(inputWeight);
    if (!Number.isFinite(raw) || raw < 25) {
      salo.toast('Enter a valid weight');
      return;
    }
    const kg = imperial ? +lbToKg(raw).toFixed(2) : raw;
    inputWeight = '';
    salo.logWeightLocal(kg, salo.activeDate);
    salo.toast(`Saved ${formatWeight(kg, imperial)}`);
  }

  const chartPoints = $derived.by(() => {
    const pts = weights.slice(-14).map((w) => ({
      date: w.logged_date.slice(5),
      val: imperial ? kgToLb(w.weight_kg) : w.weight_kg,
      avg: imperial ? kgToLb(w.moving_avg_7d) : w.moving_avg_7d,
    }));
    if (pts.length === 0) return null;
    const allVals = pts.flatMap((p) => [p.val, p.avg]);
    const minV = Math.min(...allVals) - 0.6;
    const maxV = Math.max(...allVals) + 0.6;
    const W = 310;
    const H = 105;
    const ox = 16;
    const oy = 14;
    const coords = pts.map((p, idx) => {
      const x = ox + (idx / Math.max(1, pts.length - 1)) * (W - ox * 2);
      const y = oy + (1 - (p.val - minV) / Math.max(0.1, maxV - minV)) * (H - oy);
      const ay = oy + (1 - (p.avg - minV) / Math.max(0.1, maxV - minV)) * (H - oy);
      return { ...p, x, y, ay };
    });
    const rawPath = coords
      .map((c, i) => `${i === 0 ? 'M' : 'L'}${c.x.toFixed(1)},${c.y.toFixed(1)}`)
      .join(' ');
    const avgPath = coords
      .map((c, i) => `${i === 0 ? 'M' : 'L'}${c.x.toFixed(1)},${c.ay.toFixed(1)}`)
      .join(' ');
    return { coords, rawPath, avgPath, W, H, ox };
  });
</script>

<div class="salo-card">
  <div class="mb-3 flex items-center justify-between">
    <h2 class="text-base font-bold">Weight Trend</h2>
    <span class="rounded-md bg-[var(--bg-card-2)] px-2 py-0.5 text-xs font-bold">
      {formatWeight(latestKg, imperial)}
    </span>
  </div>

  {#if chartPoints}
    <svg viewBox="0 0 330 135" class="h-[135px] w-full overflow-visible">
      <line
        x1={chartPoints.ox}
        y1={chartPoints.H}
        x2={chartPoints.W - chartPoints.ox}
        y2={chartPoints.H}
        stroke="var(--border)"
        stroke-width="1"
      />
      <path d={chartPoints.rawPath} fill="none" stroke="var(--accent)" stroke-width="2" stroke-opacity="0.45" />
      <path d={chartPoints.avgPath} fill="none" stroke="var(--green)" stroke-width="2.5" stroke-linecap="round" />
      {#each chartPoints.coords as pt}
        <circle cx={pt.x} cy={pt.y} r="4" fill="var(--accent)" stroke="var(--bg-card)" stroke-width="1.5" />
      {/each}
      <text x={chartPoints.coords[0].x} y={chartPoints.H + 18} fill="var(--text-dim)" font-size="10">
        {chartPoints.coords[0].date}
      </text>
      <text
        x={chartPoints.coords[chartPoints.coords.length - 1].x - 28}
        y={chartPoints.H + 18}
        fill="var(--text-dim)"
        font-size="10"
      >
        {chartPoints.coords[chartPoints.coords.length - 1].date}
      </text>
    </svg>
  {:else}
    <div class="py-6 text-center text-xs text-[var(--text-dim)]">
      Log your weight below to start tracking trends.
    </div>
  {/if}
</div>

<div class="salo-card">
  <div class="mb-2.5 text-sm font-bold">Log Weight</div>
  <div class="flex items-center gap-2">
    <input
      type="number"
      step="0.1"
      class="salo-input min-w-0 flex-1"
      bind:value={inputWeight}
      placeholder={imperial ? 'e.g. 162.5' : 'e.g. 73.8'}
    />
    <span class="min-w-6 shrink-0 text-xs font-bold text-[var(--text-muted)]">{imperial ? 'lb' : 'kg'}</span>
    <button type="button" class="salo-btn-primary w-auto shrink-0 px-5" onclick={saveWeight}>Save</button>
  </div>
</div>

{#if stats}
  <div class="salo-card space-y-2 text-sm">
    <div class="font-bold">This Week (7-Day Average)</div>
    <div class="flex justify-between">
      <span class="text-[var(--text-muted)]">Daily Intake</span>
      <strong>{Math.round(stats.avg_kcal).toLocaleString()} kcal</strong>
    </div>
    <div class="flex justify-between">
      <span class="text-[var(--text-muted)]">Protein</span>
      <strong class="text-[var(--green)]">{stats.avg_protein_g.toFixed(1)} g</strong>
    </div>
    <div class="flex justify-between">
      <span class="text-[var(--text-muted)]">Days Logged</span>
      <strong>{stats.days_logged} / 7</strong>
    </div>
  </div>
{/if}
