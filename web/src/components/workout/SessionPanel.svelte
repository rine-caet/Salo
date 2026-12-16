<script lang="ts">
  // The Session sub-tab (spec 8.2): the focused exercise card, then the day's exercises as rows on
  // the canvas. Side by side from 900px. A rest or empty day offers a Quick workout instead.
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import { formatLoad } from '../../lib/workout';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import ExerciseCard from './ExerciseCard.svelte';
  import SessionExerciseSheet from './SessionExerciseSheet.svelte';

  let { wide = false }: { wide?: boolean } = $props();

  const day = $derived(workouts.day);
  const exercises = $derived(day ? (day.session?.exercises ?? day.preview) : []);
  const focus = $derived(Math.min(Math.max(0, workouts.focus), Math.max(0, exercises.length - 1)));
  const restDay = $derived(day?.status === 'rest' || day?.status === 'none');
  const imperial = $derived(salo.profile?.unit_system === 'imperial');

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

      <section class="list" aria-label="Exercises">
        <SectionHeading title="Exercises" count={exercises.length}>
          {#snippet action()}
            <button type="button" class="salo-btn-secondary pill" onclick={() => (sheet = { index: null })}>
              + Add exercise
            </button>
          {/snippet}
        </SectionHeading>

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
    min-width: 0;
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
    margin-top: 8px;
  }

  .wide .list {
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

  /* 36px pills with a 44px hit area: 4px beyond the 1px border, measured from the padding box. */
  .pill {
    position: relative;
    min-height: 36px;
    padding: 0 14px;
    white-space: nowrap;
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
