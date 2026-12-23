<script lang="ts">
  import { friendlyError } from '../lib/errors';
  import { api } from '../lib/api';
  import { salo } from '../lib/state.svelte';
  import type { ActivityLevel, GoalType, ProfileDto, Sex, UnitSystem } from '../lib/types';
  import Icon from './ui/Icon.svelte';
  import SectionHeading from './ui/SectionHeading.svelte';
  import SegmentedChoice from './ui/SegmentedChoice.svelte';
  import ThemePicker from './ui/ThemePicker.svelte';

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

  const SEXES = [
    { value: 'male', label: 'Male' },
    { value: 'female', label: 'Female' },
  ];
  const ACTIVITY: { value: ActivityLevel; title: string; desc: string }[] = [
    { value: 'sedentary', title: 'Sedentary', desc: 'Desk work, minimal exercise' },
    { value: 'lightly_active', title: 'Lightly active', desc: 'Light walks or 1–3 workouts/week' },
    { value: 'moderately_active', title: 'Moderately active', desc: '3–5 workouts/week or active routine' },
    { value: 'very_active', title: 'Very active', desc: 'Hard exercise 6–7 days/week' },
    { value: 'extra_active', title: 'Extra active', desc: 'Physical job or intense daily training' },
  ];
  const GOALS = [
    { value: 'lose', label: 'Lose' },
    { value: 'maintain', label: 'Maintain' },
    { value: 'gain', label: 'Gain' },
  ];
  const STEP_TITLES = ['Choose your colours', 'About you', 'Typical daily activity', 'Your goal'];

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
      error = friendlyError(err, 'Couldn’t save your details. Check the numbers on each step and try again.');
    } finally {
      busy = false;
    }
  }
</script>

<div class="entry">
  <div class="inner">
    <header class="head">
      <div class="step-row">
        {#if step > 1}
          <button type="button" class="back" onclick={() => (step -= 1)}>
            <Icon name="chevron-left" size={18} />
            Back
          </button>
        {/if}
        <span class="step tabular">Step {step} of 4</span>
      </div>
      <h1>Personalize your daily goals</h1>
      <p class="sub">Calculated with Mifflin-St Jeor science on your own server.</p>
    </header>

    <div class="salo-card form">
      {#if error}
        <div class="error" role="alert">{error}</div>
      {/if}

      <SectionHeading title={STEP_TITLES[step - 1]} />

      {#if step === 1}
        <ThemePicker value={salo.preferences.theme} label="Colours" onChange={(t) => void salo.savePreferences({ theme: t })} />
        <p class="hint">You can change this any time in Settings.</p>
        <button type="button" class="salo-btn-primary submit" onclick={() => (step = 2)}>Next</button>
      {:else if step === 2}
        <div class="field">
          <span class="salo-label">Sex</span>
          <SegmentedChoice
            options={SEXES}
            value={sex}
            onChange={(v) => (sex = v as Sex)}
            ariaLabel="Sex"
          />
        </div>

        <div class="field">
          <label class="salo-label" for="ob-age">Age (years)</label>
          <input
            id="ob-age"
            type="number"
            min="13"
            max="120"
            class="salo-input tabular"
            bind:value={ageYears}
          />
        </div>

        <div class="pair">
          <div class="field">
            <label class="salo-label" for="ob-h">Height (cm)</label>
            <input
              id="ob-h"
              type="number"
              min="90"
              max="260"
              step="0.5"
              class="salo-input tabular"
              bind:value={heightCm}
            />
          </div>
          <div class="field">
            <label class="salo-label" for="ob-w">Weight (kg)</label>
            <input
              id="ob-w"
              type="number"
              min="25"
              max="350"
              step="0.1"
              class="salo-input tabular"
              bind:value={weightKg}
            />
          </div>
        </div>

        <button type="button" class="salo-btn-primary submit" onclick={() => (step = 3)}>Next</button>
      {:else if step === 3}
        <div class="options">
          {#each ACTIVITY as tier (tier.value)}
            <button
              type="button"
              class="option"
              class:selected={activityLevel === tier.value}
              aria-pressed={activityLevel === tier.value}
              onclick={() => (activityLevel = tier.value)}
            >
              <span class="option-text">
                <span class="option-title">{tier.title}</span>
                <span class="option-desc">{tier.desc}</span>
              </span>
              {#if activityLevel === tier.value}
                <span class="option-check"><Icon name="check" size={18} /></span>
              {/if}
            </button>
          {/each}
        </div>

        <button type="button" class="salo-btn-primary submit" onclick={() => (step = 4)}>Next</button>
      {:else}
        <SegmentedChoice
          options={GOALS}
          value={goalType}
          onChange={(v) => (goalType = v as GoalType)}
          ariaLabel="Goal"
        />

        {#if goalType !== 'maintain'}
          <div class="field">
            <div class="pace-row">
              <label class="salo-label" for="ob-pace">Weekly pace</label>
              <span class="pace tabular">{weeklyRateKg} kg / week</span>
            </div>
            <input
              id="ob-pace"
              type="range"
              min="0.1"
              max="1.0"
              step="0.05"
              class="range"
              bind:value={weeklyRateKg}
            />
          </div>
        {/if}

        <div class="results">
          <div class="result main">
            <span>Recommended daily goal</span>
            <span class="num tabular">{previewTarget.toLocaleString()} kcal</span>
          </div>
          <div class="result">
            <span>BMR</span>
            <span class="num tabular">{previewBmr.toLocaleString()} kcal</span>
          </div>
          <div class="result">
            <span>Maintenance (TDEE)</span>
            <span class="num tabular">{previewTdee.toLocaleString()} kcal</span>
          </div>
        </div>

        <button type="button" class="salo-btn-primary submit" disabled={busy} onclick={saveProfile}>
          {busy ? 'Saving…' : 'Start tracking'}
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  /* Its own scroller: margin auto centres the column and never cuts off its top. */
  .entry {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 24px 16px;
  }

  .inner {
    width: 100%;
    max-width: 400px;
    margin: auto;
  }

  .head {
    margin-bottom: 16px;
  }

  .step-row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
  }

  .step {
    font-size: 13px;
    font-weight: 700;
    color: var(--muted);
  }

  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 44px;
    margin-left: -8px;
    padding: 0 10px 0 4px;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: var(--cream);
    font: inherit;
    font-size: 14px;
    font-weight: 700;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .back:active {
    transform: scale(0.97);
  }

  .back:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 0;
  }

  h1 {
    margin: 4px 0 0;
    font-size: 22px;
    font-weight: 700;
    line-height: 1.3;
    color: var(--cream);
  }

  .sub {
    margin: 6px 0 0;
    font-size: 14px;
    line-height: 1.4;
    color: var(--muted);
  }

  .hint {
    margin: 0;
    font-size: var(--t-sm);
    line-height: 1.4;
    color: var(--muted);
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: 14px;
    margin-bottom: 0;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  /* No spinner arrows, as in Settings: Firefox draws them as light boxes on the dark well. */
  .field input[type='number'] {
    -moz-appearance: textfield;
    appearance: textfield;
  }

  .field input[type='number']::-webkit-outer-spin-button,
  .field input[type='number']::-webkit-inner-spin-button {
    margin: 0;
    -webkit-appearance: none;
  }

  .pair {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 12px;
  }

  /* No fill: terra ink on a soft terra fill drops under 4.5:1 in Sandstone. */
  .error {
    padding: 10px 12px;
    border: 1px solid color-mix(in srgb, var(--terra) 45%, transparent);
    border-radius: var(--r-well);
    color: var(--terra-ink);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  /* Activity tiers: rows on hairlines; the chosen one is a raised cream pill. */
  .options {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .option {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 56px;
    padding: 8px 12px;
    border: 1px solid transparent;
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

  .option:active {
    transform: scale(0.97);
  }

  .option:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .option.selected {
    background: var(--raised);
    border-color: var(--hair-strong);
    box-shadow: var(--shadow-card);
  }

  .option-text {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }

  .option-title {
    font-size: 15px;
    font-weight: 700;
  }

  .option-desc {
    font-size: 13px;
    font-weight: 500;
    line-height: 1.35;
    color: var(--muted);
  }

  .option-check {
    display: grid;
    flex-shrink: 0;
    color: var(--cream);
  }

  .pace-row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
  }

  .pace {
    font-size: 14px;
    font-weight: 800;
    color: var(--cream);
    white-space: nowrap;
  }

  .range {
    width: 100%;
    min-height: 44px;
    margin: 0;
    accent-color: var(--sage);
    cursor: pointer;
  }

  .results {
    display: flex;
    flex-direction: column;
  }

  .result {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 0;
    border-bottom: 1px solid var(--hair);
    font-size: 14px;
    color: var(--muted);
  }

  .result:last-child {
    border-bottom: none;
  }

  .result.main {
    font-weight: 700;
    color: var(--cream);
  }

  .num {
    font-weight: 700;
    color: var(--cream);
    white-space: nowrap;
  }

  .main .num {
    font-size: 20px;
    font-weight: 800;
  }

  .submit {
    width: 100%;
  }
</style>
