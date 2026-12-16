<script lang="ts">
  // The rest timer, a section inside the exercise card (spec 8.2): amber while running, sage
  // "Ready" when finished. The store keeps its end time, so it survives tab switches and reloads.
  import { workouts } from '../../lib/stores/workouts.svelte';
  import { formatClock, restRemainingSec } from '../../lib/workout';

  let { nextName, idleSec }: { nextName: string | null; idleSec: number } = $props();

  const PRESETS = [60, 90, 120, 180];

  let now = $state(Date.now());

  const rest = $derived(workouts.rest);
  const remaining = $derived(rest ? restRemainingSec(rest.endAt, now) : 0);
  const phase = $derived<'idle' | 'running' | 'ready'>(
    !rest ? 'idle' : remaining > 0 ? 'running' : 'ready',
  );

  // Tick once a second, on the second boundaries of the end time, only while running.
  $effect(() => {
    const r = workouts.rest;
    const t = Date.now();
    now = t;
    if (!r || r.endAt <= t) return;
    let interval: ReturnType<typeof setInterval> | undefined;
    const tick = () => {
      now = Date.now();
      if (now >= r.endAt) clearInterval(interval);
    };
    const first = setTimeout(
      () => {
        tick();
        if (Date.now() < r.endAt) interval = setInterval(tick, 1000);
      },
      (r.endAt - t) % 1000 || 1000,
    );
    return () => {
      clearTimeout(first);
      clearInterval(interval);
    };
  });

  // A backgrounded tab's timers are throttled: catch up as soon as it is visible again.
  function onVisibility() {
    if (document.visibilityState === 'visible') now = Date.now();
  }
</script>

<svelte:document onvisibilitychange={onVisibility} />

<section class="rest {phase}" aria-label="Rest timer">
  <div class="top">
    <div class="readout">
      <span class="label" aria-live="polite">{phase === 'ready' ? 'Ready' : 'Rest'}</span>
      <span class="clock tabular" role="timer">
        {formatClock(phase === 'idle' ? idleSec : remaining)}
      </span>
    </div>
    {#if phase !== 'idle'}
      <div class="controls">
        <button type="button" class="salo-btn-secondary pill tabular" onclick={() => workouts.addRest(15)}>
          +15s
        </button>
        <button type="button" class="salo-btn-secondary pill" onclick={() => workouts.skipRest()}>
          Skip
        </button>
      </div>
    {/if}
  </div>
  <div class="presets" role="group" aria-label="Start a rest">
    {#each PRESETS as sec (sec)}
      <button
        type="button"
        class="salo-btn-secondary pill tabular"
        aria-label="Rest {sec} seconds"
        onclick={() => workouts.startRest(sec, nextName)}
      >
        {sec}s
      </button>
    {/each}
  </div>
</section>

<style>
  /* A band across the bottom of the card, under a hairline: a section, not a card of its own. */
  .rest {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 4px -16px -16px;
    padding: 12px 16px 16px;
    border-top: 1px solid var(--hair);
    border-radius: 0 0 calc(var(--r-card) - 1px) calc(var(--r-card) - 1px);
    transition: background-color var(--ease-snappy);
  }

  .rest.running {
    background: var(--amber-soft);
  }

  .rest.ready {
    background: var(--sage-soft);
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 36px;
  }

  .readout {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }

  .label {
    font-size: 13px;
    font-weight: 800;
    color: var(--muted);
  }

  .clock {
    font-size: 22px;
    font-weight: 800;
    line-height: 1;
    color: var(--muted);
  }

  .running .label,
  .running .clock {
    color: var(--amber-ink);
  }

  .ready .label {
    color: var(--sage-ink);
  }

  .controls {
    display: flex;
    gap: 8px;
    flex-shrink: 0;
  }

  .presets {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
  }

  /* 36px pills with a 44px hit area: 4px beyond the 1px border, measured from the padding box. */
  .pill {
    position: relative;
    min-height: 36px;
    padding: 0 12px;
    white-space: nowrap;
  }

  .presets .pill {
    padding: 0 4px;
  }

  .pill::after {
    content: '';
    position: absolute;
    inset: -5px -1px;
  }

  .pill:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }
</style>
