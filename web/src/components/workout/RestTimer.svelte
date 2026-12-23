<script lang="ts">
  // The rest card (spec 8.2): there only while a rest runs between sets. An amber ring that
  // empties, "1:05 of 1:30", -15 and +15, and a muted Skip. The store keeps the end time, so it
  // survives tab switches and reloads.
  import { workouts } from '../../lib/stores/workouts.svelte';
  import { formatClock, restRemainingSec } from '../../lib/workout';

  let now = $state(Date.now());

  const rest = $derived(workouts.rest);
  const remaining = $derived(rest ? restRemainingSec(rest.endAt, now) : 0);
  const total = $derived(rest?.durationSec ?? 0);
  const fraction = $derived(total > 0 ? Math.min(1, remaining / total) : 0);
  const RADIUS = 18;
  const CIRC = 2 * Math.PI * RADIUS;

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

{#if rest && remaining > 0}
  <section class="salo-card rest" aria-label="Rest timer">
    <svg class="dial" width="44" height="44" viewBox="0 0 44 44" aria-hidden="true">
      <circle cx="22" cy="22" r={RADIUS} fill="none" stroke="var(--hair-strong)" stroke-width="4" />
      <circle
        cx="22"
        cy="22"
        r={RADIUS}
        fill="none"
        stroke="var(--amber)"
        stroke-width="4"
        stroke-linecap="round"
        stroke-dasharray={CIRC}
        stroke-dashoffset={CIRC * (1 - fraction)}
        transform="rotate(-90 22 22)"
      />
    </svg>
    <div class="readout">
      <span class="label">Rest</span>
      <span class="clock tabular" role="timer" aria-live="off">
        {formatClock(remaining)} of {formatClock(total)}
      </span>
    </div>
    <div class="controls">
      <button type="button" class="salo-btn-secondary step tabular" aria-label="15 seconds less" onclick={() => workouts.adjustRest(-15)}>
        −15
      </button>
      <button type="button" class="salo-btn-secondary step tabular" aria-label="15 seconds more" onclick={() => workouts.adjustRest(15)}>
        +15
      </button>
      <button type="button" class="skip" onclick={() => workouts.skipRest()}>Skip</button>
    </div>
  </section>
{/if}

<style>
  .rest {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    min-width: 0;
  }

  /* Not "ring": Tailwind's ring utility would draw a square box-shadow around it. */
  .dial {
    flex-shrink: 0;
  }

  .readout {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .label {
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--muted);
  }

  .clock {
    font-size: var(--t-md);
    font-weight: 800;
    color: var(--amber-ink);
    white-space: nowrap;
  }

  .controls {
    display: flex;
    align-items: center;
    gap: var(--s-1);
    flex-shrink: 0;
  }

  .step {
    min-width: 44px;
    min-height: 44px;
    padding: 0 var(--s-2);
    font-size: var(--t-sm);
  }

  .skip {
    min-width: 44px;
    min-height: 44px;
    padding: 0 var(--s-2);
    border: none;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: var(--t-sm);
    font-weight: 700;
    cursor: pointer;
  }

  .step:focus-visible,
  .skip:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
    border-radius: var(--r-control);
  }
</style>
