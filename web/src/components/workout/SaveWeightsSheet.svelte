<script lang="ts">
  // After Mark Done (spec 8.2): offer to save the weights lifted today as the routine's working
  // weights. Open while the store holds a prompt; closing it is "Not now".
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import { formatLoad } from '../../lib/workout';
  import ModalSheet from '../ModalSheet.svelte';

  const prompt = $derived(workouts.weightPrompt);
  const imperial = $derived(salo.profile?.unit_system === 'imperial');

  function notNow() {
    workouts.weightPrompt = null;
  }
</script>

<ModalSheet open={prompt !== null} title="Save new weights?" onClose={notNow}>
  {#if prompt}
    <ul class="rows">
      {#each prompt.changes as change (change.routine_exercise_id)}
        <li class="row">
          <span class="name">{change.name}</span>
          <span class="value tabular">
            {formatLoad(change.old_kg, imperial)} → {formatLoad(change.new_kg, imperial)}
          </span>
        </li>
      {/each}
    </ul>
    <div class="actions">
      <button type="button" class="salo-btn-secondary wide" onclick={notNow}>Not now</button>
      <button type="button" class="salo-btn-primary wide" onclick={() => workouts.saveWeights()}>
        Save these weights to {prompt.routineName}
      </button>
    </div>
  {/if}
</ModalSheet>

<style>
  .rows {
    margin: 0 0 16px;
    padding: 0;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 44px;
    padding: 8px 0;
  }

  .row + .row {
    border-top: 1px solid var(--hair);
  }

  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14.5px;
    font-weight: 700;
    color: var(--cream);
  }

  .value {
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 800;
    color: var(--cream);
    white-space: nowrap;
  }

  .actions {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .wide {
    width: 100%;
    min-height: 44px;
  }
</style>
