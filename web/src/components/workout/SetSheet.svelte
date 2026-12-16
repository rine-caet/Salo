<script lang="ts">
  // One logged set (spec 8.2: tapping a chip offers Edit or Undo).
  import { untrack } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import type { WorkoutSetDto } from '../../lib/types/workouts';
  import { LB_PER_KG, loadValue, WORKOUT_LIMITS } from '../../lib/workout';
  import ModalSheet from '../ModalSheet.svelte';

  let { set, n, onClose }: { set: WorkoutSetDto | null; n: number; onClose: () => void } = $props();

  const uid = $props.id();
  const L = WORKOUT_LIMITS;

  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const unit = $derived(imperial ? 'lb' : 'kg');
  const maxWeight = $derived(Number(loadValue(L.weightMaxKg, imperial)));

  let weight = $state<number | null>(null);
  let reps = $state<number | null>(null);
  let shownWeight = 0;
  let submitting = $state(false);

  // Fill the fields each time a set opens.
  $effect(() => {
    const s = set;
    if (!s) return;
    untrack(() => {
      shownWeight = Number(loadValue(s.weight_kg, imperial));
      weight = shownWeight;
      reps = s.reps;
      submitting = false;
    });
  });

  const validWeight = $derived(typeof weight === 'number' && weight >= 0 && weight <= maxWeight);
  const validReps = $derived(
    typeof reps === 'number' && Number.isInteger(reps) && reps >= L.setRepsMin && reps <= L.setRepsMax,
  );

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (!set || submitting || !validWeight || !validReps) return;
    submitting = true;
    // An untouched field keeps the stored kg, so a rounded display never rewrites it.
    const kg = weight === shownWeight ? set.weight_kg : imperial ? weight! / LB_PER_KG : weight!;
    workouts.updateSet(set.id, { weight_kg: Math.min(kg, L.weightMaxKg), reps: reps! });
    onClose();
  }

  /** The store shows `Set removed` with Undo, and queues the delete once that closes. */
  function undoSet() {
    if (!set) return;
    workouts.deleteSet(set.id);
    onClose();
  }
</script>

<ModalSheet open={set !== null} title="Set {n}" {onClose}>
  <form class="form" onsubmit={save}>
    <div class="grid">
      <div class="field">
        <label class="salo-label" for="{uid}-weight">Weight ({unit})</label>
        <input
          id="{uid}-weight"
          class="salo-input tabular"
          type="number"
          inputmode="decimal"
          min="0"
          max={maxWeight}
          step="any"
          bind:value={weight}
        />
      </div>
      <div class="field">
        <label class="salo-label" for="{uid}-reps">Reps</label>
        <input
          id="{uid}-reps"
          class="salo-input tabular"
          type="number"
          inputmode="numeric"
          min={L.setRepsMin}
          max={L.setRepsMax}
          step="1"
          bind:value={reps}
        />
      </div>
    </div>
    <button type="button" class="salo-btn-secondary wide" onclick={undoSet}>Undo set</button>
    <button
      type="submit"
      class="salo-btn-primary wide"
      disabled={submitting || !validWeight || !validReps}
    >
      Save
    </button>
  </form>
</ModalSheet>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .salo-input {
    min-height: 44px;
  }

  .wide {
    width: 100%;
    min-height: 44px;
  }
</style>
