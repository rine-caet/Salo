<script lang="ts">
  // One cardio entry from the Log, with Delete (deferred, with Undo).
  import { workouts } from '../../lib/stores/workouts.svelte';
  import type { ExerciseEntryDto } from '../../lib/types';
  import { formatFriendlyDate } from '../../lib/units';
  import ModalSheet from '../ModalSheet.svelte';

  let {
    entry,
    today,
    onClose,
  }: { entry: ExerciseEntryDto | null; today: string; onClose: () => void } = $props();

  function remove() {
    if (!entry) return;
    workouts.deleteCardio(entry);
    onClose();
  }
</script>

<ModalSheet open={entry !== null} title="Cardio" {onClose}>
  {#if entry}
    <div class="body">
      <dl class="facts">
        <div class="fact">
          <dt>Activity</dt>
          <dd class="text">{entry.activity_name}</dd>
        </div>
        <div class="fact">
          <dt>Date</dt>
          <dd>{formatFriendlyDate(entry.logged_date, today)}</dd>
        </div>
        <div class="fact">
          <dt>Minutes</dt>
          <dd class="tabular">{Math.round(entry.duration_min)}</dd>
        </div>
        <div class="fact">
          <dt>Burned</dt>
          <dd class="tabular">{Math.round(entry.calories_burned).toLocaleString()} kcal</dd>
        </div>
      </dl>
      <button type="button" class="delete" onclick={remove}>Delete</button>
    </div>
  {/if}
</ModalSheet>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .facts {
    margin: 0;
  }

  .fact {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 16px;
    min-height: 44px;
    padding: 10px 0;
  }

  .fact + .fact {
    border-top: 1px solid var(--hair);
  }

  dt {
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 700;
    color: var(--muted);
  }

  dd {
    min-width: 0;
    margin: 0;
    font-size: 15px;
    font-weight: 800;
    color: var(--cream);
    text-align: right;
    white-space: nowrap;
  }

  /* A long activity name wraps instead of hiding its end. */
  dd.text {
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .delete {
    align-self: center;
    min-height: 44px;
    padding: 0 8px;
    border: none;
    background: transparent;
    color: var(--terra-ink);
    font: inherit;
    font-size: 14px;
    font-weight: 800;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .delete:active {
    transform: scale(0.97);
  }

  .delete:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }
</style>
