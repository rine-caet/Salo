<script lang="ts">
  // Log cardio. Reached from the (+) sheet (for the Diet tab's date, today when opened there) and
  // from the Workout Log (for the Workout date). Either way it is an `upsert_exercise` through
  // `salo`, so cardio keeps feeding the calorie budget.
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import { salo } from '../lib/state.svelte';
  import type { ExerciseEntryDto, MetActivity } from '../lib/types';
  import ModalSheet from './ModalSheet.svelte';
  import Icon from './ui/Icon.svelte';

  let {
    open,
    onClose,
    date,
    onLogged,
  }: {
    open: boolean;
    onClose: () => void;
    /** The day to log on; `salo.activeDate` when left out. Read when saving. */
    date?: string;
    onLogged?: (e: ExerciseEntryDto) => void;
  } = $props();

  const uid = $props.id();

  const FALLBACK_ACTIVITIES: MetActivity[] = [
    { id: 'walk_brisk', name: 'Brisk Walking (5.5 km/h)', category: 'Cardio', met: 4.3 },
    { id: 'run_moderate', name: 'Running (8 km/h)', category: 'Cardio', met: 8.3 },
    { id: 'cycling_moderate', name: 'Cycling (Moderate)', category: 'Cardio', met: 6.8 },
    { id: 'strength_vigorous', name: 'Weightlifting (Vigorous)', category: 'Strength', met: 5.0 },
    { id: 'swimming_laps', name: 'Swimming Laps', category: 'Cardio', met: 5.8 },
  ];

  let activities = $state<MetActivity[]>(FALLBACK_ACTIVITIES);
  let selectedIdx = $state(0);
  let durationMin = $state<number | null>(30);
  let showAdv = $state(false);
  let manualKcal = $state<number | null>(null);
  let submitting = $state(false);

  $effect(() => {
    if (open) submitting = false;
  });

  onMount(async () => {
    try {
      activities = await api.listActivities();
    } catch {
      // keep fallback list offline
    }
  });

  const selectedAct = $derived(activities[selectedIdx] ?? activities[0]);
  const weightKg = $derived(salo.profile?.current_weight_kg ?? 70);
  /** Minutes as saved: 1 to 1440 (an empty field counts as 1). */
  const minutes = $derived(
    typeof durationMin === 'number' && Number.isFinite(durationMin)
      ? Math.min(1440, Math.max(1, durationMin))
      : 1,
  );
  /** A typed burn, when it is a number of 0 or more; otherwise the MET estimate is used. */
  const manual = $derived(
    typeof manualKcal === 'number' && Number.isFinite(manualKcal) && manualKcal >= 0
      ? Math.round(manualKcal)
      : null,
  );
  const estKcal = $derived(
    manual ?? Math.round((selectedAct?.met ?? 4) * weightKg * (minutes / 60)),
  );

  function saveExercise(e: SubmitEvent) {
    e.preventDefault();
    if (submitting || !selectedAct) return;
    submitting = true;
    const clientUuid = crypto.randomUUID();
    const loggedDate = date ?? salo.activeDate;
    const payload = {
      client_uuid: clientUuid,
      logged_date: loggedDate,
      activity_name: selectedAct.name,
      met_value: manual !== null ? null : selectedAct.met,
      duration_min: minutes,
      calories_burned: manual,
    };
    const entry: ExerciseEntryDto = {
      id: clientUuid,
      client_uuid: clientUuid,
      logged_date: loggedDate,
      activity_name: selectedAct.name,
      met_value: payload.met_value,
      duration_min: payload.duration_min,
      calories_burned: estKcal,
    };

    salo.logExerciseOptimistic(entry, payload);
    onLogged?.(entry);
    manualKcal = null;
    salo.toast(`Logged ${selectedAct.name}`);
    onClose();
  }
</script>

<ModalSheet {open} title="Log cardio" {onClose}>
  <form class="form" onsubmit={saveExercise}>
    <div class="field">
      <label class="salo-label" for="{uid}-act">Activity</label>
      <select id="{uid}-act" class="salo-select" bind:value={selectedIdx}>
        {#each activities as act, idx}
          <option value={idx}>{act.name}</option>
        {/each}
      </select>
    </div>

    <div class="field">
      <label class="salo-label" for="{uid}-dur">Minutes</label>
      <input
        id="{uid}-dur"
        type="number"
        inputmode="numeric"
        min="1"
        max="1440"
        class="salo-input tabular"
        bind:value={durationMin}
      />
    </div>

    <div class="estimate">
      <span class="estimate-label">Estimated burn</span>
      <strong class="estimate-value tabular">&minus;{estKcal} kcal</strong>
    </div>

    <button
      type="button"
      class="advanced"
      aria-expanded={showAdv}
      aria-controls="{uid}-manual-field"
      onclick={() => (showAdv = !showAdv)}
    >
      Enter calories yourself
      <span class="chevron" class:open={showAdv}><Icon name="chevron-down" size={16} /></span>
    </button>

    {#if showAdv}
      <div class="field" id="{uid}-manual-field">
        <label class="salo-label" for="{uid}-manual">Calories burned</label>
        <input
          id="{uid}-manual"
          type="number"
          inputmode="numeric"
          min="0"
          class="salo-input tabular"
          bind:value={manualKcal}
          placeholder="Optional"
        />
      </div>
    {/if}

    <button type="submit" disabled={submitting} class="salo-btn-primary save">Save</button>
  </form>
</ModalSheet>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .salo-input,
  .salo-select {
    min-height: 44px;
  }

  .estimate {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border-radius: var(--r-well);
    border: 1px solid var(--hair);
    background: var(--well);
  }

  .estimate-label {
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
  }

  .estimate-value {
    font-size: 16px;
    font-weight: 800;
    color: var(--cream);
    white-space: nowrap;
  }

  .advanced {
    display: inline-flex;
    align-items: center;
    align-self: flex-start;
    gap: 6px;
    min-height: 44px;
    padding: 0 4px;
    border: none;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 13.5px;
    font-weight: 700;
    cursor: pointer;
  }

  .advanced:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .chevron {
    display: inline-grid;
    transition: transform var(--ease-snappy);
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .save {
    width: 100%;
    min-height: 44px;
  }
</style>
