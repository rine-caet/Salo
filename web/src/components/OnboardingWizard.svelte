<script lang="ts">
  import { api } from '../lib/api';
  import { salo } from '../lib/state.svelte';
  import type { ActivityLevel, GoalType, ProfileDto, Sex, UnitSystem } from '../lib/types';

  let step = $state(1);
  let unitSystem = $state<UnitSystem>('metric');
  let sex = $state<Sex>('male');
  let ageYears = $state(26);
  let heightCm = $state(172);
  let weightKg = $state(74);
  let activityLevel = $state<ActivityLevel>('moderately_active');
  let goalType = $state<GoalType>('lose');
  let weeklyRateKg = $state(0.4);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const previewBmr = $derived(
    Math.round(10 * weightKg + 6.25 * heightCm - 5 * ageYears + (sex === 'male' ? 5 : -161)),
  );
  const multMap: Record<ActivityLevel, number> = {
    sedentary: 1.2,
    lightly_active: 1.375,
    moderately_active: 1.55,
    very_active: 1.725,
    extra_active: 1.9,
  };
  const previewTdee = $derived(Math.round(previewBmr * multMap[activityLevel]));
  const previewTarget = $derived.by(() => {
    const delta =
      goalType === 'maintain' ? 0 : (goalType === 'lose' ? -1 : 1) * weeklyRateKg * 1100;
    const floor = sex === 'male' ? 1500 : 1200;
    return Math.max(floor, Math.round(previewTdee + delta));
  });

  async function saveProfile() {
    busy = true;
    error = null;
    const payload: ProfileDto = {
      sex,
      age_years: ageYears,
      height_cm: heightCm,
      current_weight_kg: weightKg,
      activity_level: activityLevel,
      goal_type: goalType,
      weekly_rate_kg: goalType === 'maintain' ? 0 : weeklyRateKg,
      macro_preset: 'evidence_based',
      custom_macros: null,
      include_exercise_in_budget: false,
      unit_system: unitSystem,
    };
    try {
      const res = await api.putProfile(payload);
      salo.profile = res.profile;
      salo.targets = res.targets;
      await salo.loadAfterAuth();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Failed to save profile';
    } finally {
      busy = false;
    }
  }
</script>

<div class="flex flex-1 flex-col justify-center px-5 py-6">
  <div class="mb-5">
    <div class="text-xs font-bold uppercase tracking-wider text-[var(--accent)]">
      Step {step} of 3
    </div>
    <h1 class="mt-1 text-xl font-extrabold">Personalize your daily goals</h1>
    <p class="mt-1 text-xs text-[var(--text-muted)]">
      Calculated with Mifflin-St Jeor science on your own server.
    </p>
  </div>

  {#if error}
    <div class="salo-card border-rose-500/30 bg-[var(--rose-soft)] text-xs text-[var(--rose)]">
      {error}
    </div>
  {/if}

  {#if step === 1}
    <div class="salo-card space-y-3">
      <div class="flex gap-2">
        <button
          type="button"
          onclick={() => (sex = 'male')}
          class="flex-1 rounded-xl border py-2.5 text-sm font-semibold {sex === 'male'
            ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
            : 'border-[var(--border)] bg-[var(--bg-card-2)]'}"
        >
          Male
        </button>
        <button
          type="button"
          onclick={() => (sex = 'female')}
          class="flex-1 rounded-xl border py-2.5 text-sm font-semibold {sex === 'female'
            ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
            : 'border-[var(--border)] bg-[var(--bg-card-2)]'}"
        >
          Female
        </button>
      </div>

      <div>
        <label class="mb-1 block text-xs text-[var(--text-muted)]" for="ob-age">Age (years)</label>
        <input id="ob-age" type="number" min="13" max="120" class="salo-input" bind:value={ageYears} />
      </div>

      <div class="grid grid-cols-2 gap-3">
        <div>
          <label class="mb-1 block text-xs text-[var(--text-muted)]" for="ob-h">Height (cm)</label>
          <input id="ob-h" type="number" min="90" max="260" step="0.5" class="salo-input" bind:value={heightCm} />
        </div>
        <div>
          <label class="mb-1 block text-xs text-[var(--text-muted)]" for="ob-w">Weight (kg)</label>
          <input id="ob-w" type="number" min="25" max="350" step="0.1" class="salo-input" bind:value={weightKg} />
        </div>
      </div>

      <button type="button" class="salo-btn-primary w-full" onclick={() => (step = 2)}>Next</button>
    </div>
  {:else if step === 2}
    <div class="salo-card space-y-2.5">
      <div class="text-xs font-semibold text-[var(--text-muted)]">Typical daily activity</div>
      {#each [
        { val: 'sedentary', title: 'Sedentary', desc: 'Desk work, minimal exercise' },
        { val: 'lightly_active', title: 'Lightly Active', desc: 'Light walks or 1–3 workouts/week' },
        { val: 'moderately_active', title: 'Moderately Active', desc: '3–5 workouts/week or active routine' },
        { val: 'very_active', title: 'Very Active', desc: 'Hard exercise 6–7 days/week' },
        { val: 'extra_active', title: 'Extra Active', desc: 'Physical job or intense daily training' },
      ] as tier}
        <button
          type="button"
          onclick={() => (activityLevel = tier.val as ActivityLevel)}
          class="w-full rounded-xl border p-3 text-left {activityLevel === tier.val
            ? 'border-[var(--accent)] bg-[var(--accent-soft)]'
            : 'border-[var(--border)] bg-[var(--bg-card-2)]'}"
        >
          <div class="text-sm font-bold">{tier.title}</div>
          <div class="text-xs text-[var(--text-muted)]">{tier.desc}</div>
        </button>
      {/each}

      <div class="flex gap-2 pt-1">
        <button type="button" class="salo-btn-secondary flex-1" onclick={() => (step = 1)}>Back</button>
        <button type="button" class="salo-btn-primary flex-2" onclick={() => (step = 3)}>Next</button>
      </div>
    </div>
  {:else}
    <div class="salo-card space-y-3">
      <div class="grid grid-cols-3 gap-2">
        {#each [
          { val: 'lose', label: 'Lose' },
          { val: 'maintain', label: 'Maintain' },
          { val: 'gain', label: 'Gain' },
        ] as g}
          <button
            type="button"
            onclick={() => (goalType = g.val as GoalType)}
            class="rounded-xl border py-2.5 text-sm font-semibold {goalType === g.val
              ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
              : 'border-[var(--border)] bg-[var(--bg-card-2)]'}"
          >
            {g.label}
          </button>
        {/each}
      </div>

      {#if goalType !== 'maintain'}
        <div>
          <div class="mb-1 flex justify-between text-xs text-[var(--text-muted)]">
            <span>Weekly pace</span>
            <strong class="text-[var(--text)]">{weeklyRateKg} kg / week</strong>
          </div>
          <input
            type="range"
            min="0.1"
            max="1.0"
            step="0.05"
            class="w-full accent-[var(--accent)]"
            bind:value={weeklyRateKg}
          />
        </div>
      {/if}

      <div class="rounded-xl bg-[var(--bg-card-2)] p-3 text-center">
        <div class="text-xs text-[var(--text-muted)]">Recommended Daily Goal</div>
        <div class="mt-0.5 text-2xl font-extrabold text-[var(--accent)]">
          {previewTarget.toLocaleString()} kcal
        </div>
        <div class="mt-1 text-[11px] text-[var(--text-dim)]">
          BMR {previewBmr} · TDEE {previewTdee}
        </div>
      </div>

      <div class="flex gap-2">
        <button type="button" class="salo-btn-secondary flex-1" onclick={() => (step = 2)}>Back</button>
        <button type="button" class="salo-btn-primary flex-2" disabled={busy} onclick={saveProfile}>
          {busy ? 'Saving...' : 'Start Tracking'}
        </button>
      </div>
    </div>
  {/if}
</div>
