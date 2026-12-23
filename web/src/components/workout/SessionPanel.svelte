<script lang="ts">
  // The Session sub-tab (spec 8.2): the focused exercise card, then the day's exercises as rows on
  // the canvas. Side by side from 900px. A rest or empty day offers a Quick workout instead.
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import { completionAction, formatLoad, QUICK_WORKOUT } from '../../lib/workout';
  import ExerciseCard from './ExerciseCard.svelte';
  import RestTimer from './RestTimer.svelte';
  import SessionExerciseSheet from './SessionExerciseSheet.svelte';

  let { wide = false }: { wide?: boolean } = $props();

  const day = $derived(workouts.day);
  const exercises = $derived(day ? (day.session?.exercises ?? day.preview) : []);
  const focus = $derived(Math.min(Math.max(0, workouts.focus), Math.max(0, exercises.length - 1)));
  const restDay = $derived(day?.status === 'rest' || day?.status === 'none');
  const imperial = $derived(salo.profile?.unit_system === 'imperial');

  const routineName = $derived(day?.session?.routine_name ?? day?.plan.routine_name ?? QUICK_WORKOUT);
  const doneCount = $derived(exercises.filter((e) => e.sets.length >= e.target_sets).length);
  const completion = $derived(day ? completionAction(day.status) : null);
  /** Whole minutes since the session started (to its end when finished); null before it starts. */
  const minutes = $derived.by(() => {
    const s = day?.session;
    if (!s?.started_at) return null;
    const end = s.completed_at ? Date.parse(s.completed_at) : Date.now();
    const m = Math.round((end - Date.parse(s.started_at)) / 60000);
    return Number.isFinite(m) && m >= 0 ? m : null;
  });

  /** The exercise sheet: closed, adding (`index` null) or editing one. */
  let sheet = $state<{ index: number | null } | null>(null);
</script>

{#if day}
  {#if restDay}
    <div class="rest-day">
      <p class="muted">Rest day. Recover, or set a routine for this day.</p>
      <button type="button" class="salo-btn-secondary pill" onclick={() => (sheet = { index: null })}>
        + Add exercise
      </button>
    </div>
  {:else}
    <div class="layout" class:wide>
      {#if exercises[focus]}
        <ExerciseCard {day} {exercises} index={focus} onEdit={() => (sheet = { index: focus })} />
      {/if}

      <RestTimer />

      <section class="salo-card list" aria-label="Workout">
        <header class="head">
          <div class="titles">
            <h3 class="wname">{routineName}</h3>
            <p class="wmeta tabular">
              <!-- One string: a space at the end of an {#if} block is dropped. -->
              {[minutes !== null ? `${minutes} min` : null, `${doneCount} of ${exercises.length} done`]
                .filter(Boolean)
                .join(' · ')}
            </p>
          </div>
          {#if completion === 'mark_done'}
            <button type="button" class="text-link" onclick={() => workouts.markDone()}>Finish</button>
          {:else if completion === 'reopen'}
            <button type="button" class="text-link" onclick={() => workouts.reopen()}>Reopen</button>
          {/if}
        </header>

        {#if exercises.length === 0}
          <p class="muted">No exercises yet.</p>
        {:else}
          <ul class="rows">
            {#each exercises as ex, i (ex.id)}
              {@const complete = ex.sets.length >= ex.target_sets}
              <li>
                <button
                  type="button"
                  class="row"
                  aria-current={i === focus ? 'true' : undefined}
                  onclick={() => (workouts.focus = i)}
                >
                  <span class="text">
                    <span class="name">{ex.name}</span>
                    <span class="meta tabular">
                      {ex.target_sets} sets · {formatLoad(ex.weight_kg, imperial)} × {ex.target_reps}
                    </span>
                  </span>
                  <span
                    class="progress tabular"
                    class:focused={i === focus}
                    class:complete={complete && i !== focus}
                  >
                    {ex.sets.length}/{ex.target_sets}{complete ? ' ✓' : ''}
                  </span>
                </button>
              </li>
            {/each}
          </ul>
          <button type="button" class="text-link add" onclick={() => (sheet = { index: null })}>
            + Add exercise
          </button>
        {/if}
      </section>
    </div>
  {/if}
{/if}

<SessionExerciseSheet
  open={sheet !== null}
  index={sheet?.index ?? null}
  onClose={() => (sheet = null)}
/>

<style>
  .muted {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--muted);
  }

  .rest-day {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
  }

  .layout {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    min-width: 0;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
    margin-bottom: var(--s-1);
  }

  .titles {
    min-width: 0;
  }

  .wname {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--t-md);
    font-weight: 800;
    color: var(--cream);
  }

  .wmeta {
    margin: 0;
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--muted);
  }

  .text-link {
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

  .text-link:focus-visible {
    outline: 2px solid var(--sage-ink);
    border-radius: var(--r-control);
  }

  .add {
    align-self: flex-start;
  }

  /* Desktop: the card on the left, the list on the right. */
  .layout.wide {
    display: grid;
    grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
    gap: 24px;
    align-items: start;
  }

  .list {
    min-width: 0;
    margin-top: 0;
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows li + li {
    border-top: 1px solid var(--hair);
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: 56px;
    padding: 10px 4px;
    border: none;
    border-radius: var(--r-well);
    background: transparent;
    color: var(--cream);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy);
  }

  .row:active {
    transform: scale(0.97);
  }

  .row:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14.5px;
    font-weight: 700;
  }

  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .progress {
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 800;
    color: var(--muted);
    white-space: nowrap;
  }

  .progress.focused {
    color: var(--amber-ink);
  }

  .progress.complete {
    color: var(--sage-ink);
  }
</style>
