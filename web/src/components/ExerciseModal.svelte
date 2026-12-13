<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../lib/api';
  import { salo } from '../lib/state.svelte';
  import type { MetActivity } from '../lib/types';
  import ModalSheet from './ModalSheet.svelte';

  let { open, onClose }: { open: boolean; onClose: () => void } = $props();

  const FALLBACK_ACTIVITIES: MetActivity[] = [
    { id: 'walk_brisk', name: 'Brisk Walking (5.5 km/h)', category: 'Cardio', met: 4.3 },
    { id: 'run_moderate', name: 'Running (8 km/h)', category: 'Cardio', met: 8.3 },
    { id: 'cycling_moderate', name: 'Cycling (Moderate)', category: 'Cardio', met: 6.8 },
    { id: 'strength_vigorous', name: 'Weightlifting (Vigorous)', category: 'Strength', met: 5.0 },
    { id: 'swimming_laps', name: 'Swimming Laps', category: 'Cardio', met: 5.8 },
  ];

  let activities = $state<MetActivity[]>(FALLBACK_ACTIVITIES);
  let selectedIdx = $state(0);
  let durationMin = $state(30);
  let showAdv = $state(false);
  let manualKcal = $state('');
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
  const estKcal = $derived.by(() => {
    const manual = Number(manualKcal);
    if (manualKcal.trim() !== '' && Number.isFinite(manual) && manual >= 0) {
      return Math.round(manual);
    }
    return Math.round((selectedAct?.met ?? 4) * weightKg * (Math.max(1, durationMin) / 60));
  });

  function saveExercise() {
    if (submitting || !selectedAct) return;
    submitting = true;
    const manualNum = manualKcal.trim() !== '' ? Number(manualKcal) : null;
    const clientUuid = crypto.randomUUID();
    const payload = {
      client_uuid: clientUuid,
      logged_date: salo.activeDate,
      activity_name: selectedAct.name,
      met_value: manualNum !== null ? null : selectedAct.met,
      duration_min: Math.max(1, durationMin),
      calories_burned: manualNum,
    };

    salo.logExerciseOptimistic(
      {
        id: clientUuid,
        client_uuid: clientUuid,
        logged_date: salo.activeDate,
        activity_name: selectedAct.name,
        met_value: payload.met_value,
        duration_min: payload.duration_min,
        calories_burned: estKcal,
      },
      payload,
    );
    manualKcal = '';
    salo.toast(`Logged ${selectedAct.name}`);
    onClose();
  }
</script>

<ModalSheet {open} title="Log Exercise" {onClose}>
  <div class="space-y-3">
    <div>
      <label class="mb-1 block text-xs text-[var(--text-dim)]" for="ex-act">Activity</label>
      <select id="ex-act" class="salo-select" bind:value={selectedIdx}>
        {#each activities as act, idx}
          <option value={idx}>{act.name}</option>
        {/each}
      </select>
    </div>

    <div>
      <label class="mb-1 block text-xs text-[var(--text-dim)]" for="ex-dur">Minutes</label>
      <input id="ex-dur" type="number" min="1" max="1440" class="salo-input" bind:value={durationMin} />
    </div>

    <div class="flex items-center justify-between rounded-2xl bg-[var(--bg-card-2)] px-4 py-3">
      <span class="text-xs text-[var(--text-muted)]">Estimated Burn</span>
      <strong class="text-base text-[var(--amber)]">-{estKcal} kcal</strong>
    </div>

    <button
      type="button"
      class="salo-btn-secondary w-full text-xs"
      onclick={() => (showAdv = !showAdv)}
    >
      Advanced: Enter manual calories {showAdv ? '▴' : '▾'}
    </button>

    {#if showAdv}
      <input
        type="number"
        min="0"
        class="salo-input"
        bind:value={manualKcal}
        placeholder="Custom calories burned (optional)"
      />
    {/if}

    <button
      type="button"
      disabled={submitting}
      class="salo-btn-primary w-full disabled:opacity-50"
      onclick={saveExercise}
    >
      {submitting ? 'Saving...' : 'Save Exercise'}
    </button>
  </div>
</ModalSheet>
