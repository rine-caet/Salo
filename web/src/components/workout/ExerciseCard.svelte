<script lang="ts">
  // The focused exercise (spec 8.2): the Session tab's one card. Weight and reps wait in the
  // steppers, writing nothing, until `Log set` logs them; the rest timer sits at the bottom.
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import type { SessionExerciseDto, WorkoutDayResponse, WorkoutSetDto } from '../../lib/types/workouts';
  import {
    formatLoad,
    loadValue,
    nextFocusIndex,
    nextSetDefaults,
    parseLoadInput,
    primaryAction,
    QUICK_WORKOUT,
    restDuration,
    stepWeightKg,
    WORKOUT_LIMITS,
  } from '../../lib/workout';
  import Icon from '../ui/Icon.svelte';
  import RestTimer from './RestTimer.svelte';
  import SetSheet from './SetSheet.svelte';

  let {
    day,
    exercises,
    index,
    onEdit,
  }: {
    day: WorkoutDayResponse;
    exercises: SessionExerciseDto[];
    index: number;
    onEdit: () => void;
  } = $props();

  type Pending = { weight_kg: number; reps: number };

  const ex = $derived(exercises[index]);
  const done = $derived(day.status === 'done');
  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const unit = $derived(imperial ? 'lb' : 'kg');
  const step = $derived(imperial ? '5' : '2.5');
  const routineName = $derived(day.session?.routine_name ?? day.plan.routine_name ?? QUICK_WORKOUT);
  const filled = $derived(primaryAction(workouts.subTab, day.status, exercises.length) === 'log_set');
  const defaultRest = $derived(salo.preferences.default_rest_sec);

  /**
   * Stepper values waiting to be logged, per date and exercise. A preview exercise keeps its
   * entry when the session starts: both carry the routine exercise's id.
   */
  let pending = $state<Record<string, Pending>>({});
  const key = $derived(`${day.plan.date}|${ex.source_routine_exercise_id ?? ex.id}`);
  const values = $derived<Pending>(pending[key] ?? nextSetDefaults(ex));

  /** The weight being typed; null shows the stepper value. */
  let weightText = $state<string | null>(null);
  let weightInput = $state<HTMLInputElement | null>(null);

  /** The set whose sheet is open, with its 1-based number. */
  let openSet = $state<{ set: WorkoutSetDto; n: number } | null>(null);

  function setValues(next: Pending) {
    pending[key] = next;
  }

  function stepWeight(dir: 1 | -1) {
    weightText = null;
    setValues({ ...values, weight_kg: stepWeightKg(values.weight_kg, dir, imperial) });
  }

  function stepReps(dir: 1 | -1) {
    const L = WORKOUT_LIMITS;
    setValues({ ...values, reps: Math.min(L.setRepsMax, Math.max(L.setRepsMin, values.reps + dir)) });
  }

  /** A valid typed weight becomes the stepper value; anything else reverts. */
  function commitWeight() {
    if (weightText === null) return;
    const kg = parseLoadInput(weightText, imperial);
    if (kg !== null) setValues({ ...values, weight_kg: kg });
    showWeight();
  }

  /**
   * Back to the stepper value. Written to the field as well: when the shown value is unchanged
   * (a revert, or `82.50` typed), Svelte has nothing to re-render.
   */
  function showWeight() {
    weightText = null;
    if (weightInput) weightInput.value = loadValue(values.weight_kg, imperial);
  }

  function onWeightKey(e: KeyboardEvent) {
    if (e.key === 'Enter') weightInput?.blur();
    else if (e.key === 'Escape') {
      showWeight();
      weightInput?.blur();
    }
  }

  function logSet() {
    commitWeight();
    const i = index;
    const logged = ex.sets.length;
    const entry = key;
    const { weight_kg, reps } = values;
    workouts.logSet(i, weight_kg, reps);
    const latest = workouts.day;
    const after = latest ? (latest.session?.exercises ?? latest.preview) : [];
    // Nothing logged (the store refused it): no rest, no move.
    if ((after[i]?.sets.length ?? 0) <= logged) return;
    delete pending[entry];
    const next = nextFocusIndex(after, i);
    workouts.startRest(restDuration(after[i], defaultRest), after[next]?.name ?? null);
    workouts.focus = next;
  }
</script>

<article class="salo-card card" aria-label="Focused exercise">
  <div class="top">
    <div class="titles">
      <p class="routine">{routineName}</p>
      <h2 class="name">{ex.name}</h2>
    </div>
    <div class="side">
      <span class="count tabular">{ex.sets.length}/{ex.target_sets} sets</span>
      <button type="button" class="salo-btn-secondary icon-btn" aria-label="Edit exercise" onclick={onEdit}>
        <Icon name="edit" size={18} />
      </button>
    </div>
  </div>

  {#if !done}
    <div class="well">
      <button
        type="button"
        class="pillow tabular"
        aria-label="Lower weight"
        disabled={values.weight_kg <= 0}
        onclick={() => stepWeight(-1)}
      >
        −{step}
      </button>
      <span class="value">
        <input
          bind:this={weightInput}
          class="weight tabular"
          type="text"
          inputmode="decimal"
          enterkeyhint="done"
          autocomplete="off"
          aria-label="Weight in {unit}"
          size={Math.max(2, (weightText ?? loadValue(values.weight_kg, imperial)).length)}
          value={weightText ?? loadValue(values.weight_kg, imperial)}
          oninput={(e) => (weightText = e.currentTarget.value)}
          onblur={commitWeight}
          onkeydown={onWeightKey}
        />
        <span class="unit">{unit}</span>
      </span>
      <button
        type="button"
        class="pillow tabular"
        aria-label="Raise weight"
        disabled={values.weight_kg >= WORKOUT_LIMITS.weightMaxKg}
        onclick={() => stepWeight(1)}
      >
        +{step}
      </button>
    </div>

    <div class="well">
      <button
        type="button"
        class="pillow tabular"
        aria-label="Fewer reps"
        disabled={values.reps <= WORKOUT_LIMITS.setRepsMin}
        onclick={() => stepReps(-1)}
      >
        −1
      </button>
      <span class="value">
        <span class="num tabular">{values.reps}</span>
        <span class="unit">reps</span>
      </span>
      <button
        type="button"
        class="pillow tabular"
        aria-label="More reps"
        disabled={values.reps >= WORKOUT_LIMITS.setRepsMax}
        onclick={() => stepReps(1)}
      >
        +1
      </button>
    </div>
  {/if}

  {#if ex.sets.length > 0}
    <ul class="chips" aria-label="Logged sets">
      {#each ex.sets as set, i (set.id)}
        <li>
          {#if done}
            <span class="chip tabular">{loadValue(set.weight_kg, imperial)} × {set.reps}</span>
          {:else}
            <button
              type="button"
              class="chip tabular"
              aria-label="Set {i + 1}: {formatLoad(set.weight_kg, imperial)} × {set.reps} reps"
              onclick={() => (openSet = { set, n: i + 1 })}
            >
              {loadValue(set.weight_kg, imperial)} × {set.reps}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if done}
    <p class="muted">Reopen to log more sets</p>
  {:else}
    <button
      type="button"
      class="log {filled ? 'salo-btn-primary' : 'salo-btn-secondary'}"
      onclick={logSet}
    >
      Log set <span class="tabular">{ex.sets.length + 1}</span> ✓
    </button>
    <RestTimer nextName={ex.name} idleSec={restDuration(ex, defaultRest)} />
  {/if}
</article>

<SetSheet
  set={openSet?.set ?? null}
  n={openSet?.n ?? 0}
  onClose={() => (openSet = null)}
/>

<style>
  .card {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    min-width: 0;
  }

  .titles {
    min-width: 0;
  }

  .routine {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--muted);
  }

  .name {
    margin: 2px 0 0;
    overflow-wrap: anywhere;
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 19px;
    line-height: 1.25;
    color: var(--cream);
  }

  .side {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }

  .count {
    font-size: 13px;
    font-weight: 800;
    color: var(--muted);
    white-space: nowrap;
  }

  /* 36px round ghost button, 44px hit area. */
  .icon-btn {
    position: relative;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
  }

  .icon-btn::after {
    content: '';
    position: absolute;
    inset: -5px;
  }

  /* A recessed well holding one value between two pillows. */
  .well {
    display: grid;
    grid-template-columns: 60px minmax(0, 1fr) 60px;
    align-items: center;
    gap: 6px;
    min-height: 56px;
    padding: 5px;
    border: 1px solid var(--hair);
    border-radius: var(--r-well);
    background: var(--well);
  }

  .pillow {
    height: 44px;
    padding: 0;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: var(--raised);
    box-shadow: var(--shadow-card);
    color: var(--cream);
    font: inherit;
    font-size: 14px;
    font-weight: 800;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-snappy);
  }

  .pillow:active:not(:disabled) {
    transform: scale(0.97);
  }

  .pillow:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .pillow:focus-visible,
  .chip:focus-visible,
  .icon-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .value {
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: 4px;
    min-width: 0;
    white-space: nowrap;
  }

  .weight,
  .num {
    font-family: var(--font-sans);
    font-size: 21px;
    font-weight: 800;
    color: var(--cream);
  }

  /*
   * As wide as its text, so the unit sits right beside it (`size` is the fallback), and never
   * under the 44x44 touch target: the well's inner height is 44px.
   */
  .weight {
    field-sizing: content;
    width: auto;
    min-width: 44px;
    max-width: 100%;
    height: 44px;
    padding: 0 2px;
    border: none;
    border-bottom: 1px dashed var(--hair-strong);
    border-radius: 0;
    background: transparent;
    text-align: center;
    outline: none;
  }

  .weight:focus {
    border-bottom: 1px solid var(--sage-ink);
  }

  .unit {
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .chip {
    position: relative;
    display: inline-flex;
    align-items: center;
    min-width: 44px;
    min-height: 36px;
    padding: 0 12px;
    border: none;
    border-radius: 999px;
    background: var(--sage-soft);
    color: var(--sage-ink);
    font: inherit;
    font-size: 13.5px;
    font-weight: 800;
    white-space: nowrap;
  }

  button.chip {
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  button.chip:active {
    transform: scale(0.97);
  }

  /* 36px chip, 44px hit area. */
  button.chip::after {
    content: '';
    position: absolute;
    inset: -4px 0;
  }

  .muted {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
  }

  .log {
    width: 100%;
    min-height: 48px;
    font-size: 15px;
  }
</style>
