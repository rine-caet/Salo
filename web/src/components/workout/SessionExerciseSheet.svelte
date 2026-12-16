<script lang="ts">
  // Add an exercise to this day's session, or edit or remove one (spec 8.2). Changes reach the
  // session only, never the routine. On an empty day, adding one starts a Quick workout.
  import { untrack } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import { LB_PER_KG } from '../../lib/units';
  import { clampExercise, loadValue, WORKOUT_LIMITS } from '../../lib/workout';
  import ModalSheet from '../ModalSheet.svelte';

  /** `index` null adds an exercise; a number edits that one. */
  let { open, index, onClose }: { open: boolean; index: number | null; onClose: () => void } =
    $props();

  const uid = $props.id();
  const L = WORKOUT_LIMITS;

  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const unit = $derived(imperial ? 'lb' : 'kg');
  const maxWeight = $derived(Number(loadValue(L.weightMaxKg, imperial)));

  let editing = $state(false);
  let name = $state('');
  let sets = $state<number | null>(null);
  let reps = $state<number | null>(null);
  let weight = $state<number | null>(null);
  let rest = $state<number | null>(null);
  let submitting = $state(false);
  /** The exercise as opened, so untouched or cleared fields keep their stored values. */
  let original = { sets: 3, reps: 8, kg: 0, shown: 0, restSec: 0 };

  function exercisesNow() {
    const day = workouts.day;
    return day ? (day.session?.exercises ?? day.preview) : [];
  }

  // Fill the fields each time the sheet opens.
  $effect(() => {
    if (!open) return;
    const i = index;
    untrack(() => {
      const ex = i === null ? undefined : exercisesNow()[i];
      const defaultRest = salo.preferences.default_rest_sec;
      editing = ex !== undefined;
      name = ex?.name ?? '';
      const kg = ex?.weight_kg ?? 0;
      original = {
        sets: ex?.target_sets ?? 3,
        reps: ex?.target_reps ?? 8,
        kg,
        shown: Number(loadValue(kg, imperial)),
        restSec: ex?.rest_sec ?? defaultRest,
      };
      sets = original.sets;
      reps = original.reps;
      weight = original.shown;
      rest = original.restSec;
      submitting = false;
    });
  });

  const num = (v: number | null | undefined, fallback: number) =>
    typeof v === 'number' && Number.isFinite(v) ? v : fallback;

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (submitting) return;
    const shown = num(weight, original.shown);
    const kg = shown === original.shown ? original.kg : imperial ? shown / LB_PER_KG : shown;
    const valid = clampExercise({
      name,
      target_sets: num(sets, original.sets),
      target_reps: num(reps, original.reps),
      weight_kg: kg,
      rest_sec: num(rest, original.restSec),
    });
    if (!valid) {
      salo.toast('Give the exercise a name');
      return;
    }
    submitting = true;
    if (editing && index !== null) workouts.updateExercise(index, valid);
    else workouts.addExercise(valid);
    onClose();
  }

  function remove() {
    if (!editing || index === null) return;
    workouts.removeExercise(index);
    onClose();
  }
</script>

<ModalSheet {open} title={editing ? 'Edit exercise' : 'Add exercise'} {onClose}>
  <form class="form" onsubmit={save}>
    <div class="field">
      <label class="salo-label" for="{uid}-name">Name</label>
      <input
        id="{uid}-name"
        class="salo-input"
        type="text"
        maxlength={L.nameMax}
        autocomplete="off"
        placeholder="Exercise name"
        bind:value={name}
      />
    </div>
    <div class="grid">
      <div class="field">
        <label class="salo-label" for="{uid}-sets">Sets</label>
        <input
          id="{uid}-sets"
          class="salo-input salo-num"
          type="number"
          inputmode="numeric"
          min={L.setsMin}
          max={L.setsMax}
          step="1"
          bind:value={sets}
        />
      </div>
      <div class="field">
        <label class="salo-label" for="{uid}-reps">Reps</label>
        <input
          id="{uid}-reps"
          class="salo-input salo-num"
          type="number"
          inputmode="numeric"
          min={L.targetRepsMin}
          max={L.targetRepsMax}
          step="1"
          bind:value={reps}
        />
      </div>
      <div class="field">
        <label class="salo-label" for="{uid}-weight">Weight ({unit})</label>
        <input
          id="{uid}-weight"
          class="salo-input salo-num"
          type="number"
          inputmode="decimal"
          min="0"
          max={maxWeight}
          step="any"
          bind:value={weight}
        />
      </div>
      <div class="field">
        <label class="salo-label" for="{uid}-rest">Rest s</label>
        <input
          id="{uid}-rest"
          class="salo-input salo-num"
          type="number"
          inputmode="numeric"
          min="0"
          max={L.restMaxSec}
          step="1"
          bind:value={rest}
        />
      </div>
    </div>
    {#if editing}
      <button type="button" class="remove" onclick={remove}>Remove</button>
    {/if}
    <button type="submit" class="salo-btn-primary save" disabled={submitting}>Save</button>
  </form>
</ModalSheet>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  /* Four narrow fields that still fit one row at 360px. */
  .grid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .field .salo-label {
    white-space: nowrap;
  }


  .grid .salo-input {
    padding: 10px 8px;
  }

  .remove {
    align-self: flex-start;
    min-height: 44px;
    padding: 0 4px;
    border: none;
    background: transparent;
    color: var(--terra-ink);
    font: inherit;
    font-size: 14px;
    font-weight: 800;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .remove:active {
    transform: scale(0.97);
  }

  .remove:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .save {
    width: 100%;
    min-height: 44px;
  }
</style>
