<script lang="ts">
  import { ApiError } from '../../lib/api';
  import { salo } from '../../lib/state.svelte';
  import type { UnitSystem } from '../../lib/types';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import SettingRow from './SettingRow.svelte';

  const LB_PER_KG = 2.20462;
  const GOAL_MIN_KG = 25;
  const GOAL_MAX_KG = 350;
  const REST_MIN = 15;
  const REST_MAX = 600;
  const REST_STEP = 15;

  const UNITS = [
    { value: 'metric', label: 'Metric' },
    { value: 'imperial', label: 'Imperial' },
  ];

  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const unit = $derived(imperial ? 'lb' : 'kg');
  const goalKg = $derived(salo.preferences.goal_weight_kg);
  const goalShown = $derived(
    goalKg === null ? '' : String(Number((imperial ? goalKg * LB_PER_KG : goalKg).toFixed(1))),
  );
  // The input's bounds in the user's unit, inside 25–350 kg after conversion.
  const goalMin = $derived(imperial ? Math.ceil(GOAL_MIN_KG * LB_PER_KG * 10) / 10 : GOAL_MIN_KG);
  const goalMax = $derived(imperial ? Math.floor(GOAL_MAX_KG * LB_PER_KG * 10) / 10 : GOAL_MAX_KG);
  const rest = $derived(salo.preferences.default_rest_sec);

  async function setUnits(v: string) {
    if (!salo.profile || v === salo.profile.unit_system) return;
    try {
      await salo.saveProfile({ unit_system: v as UnitSystem });
    } catch (err) {
      salo.toast(err instanceof ApiError ? err.message : 'Updating preferences requires server connection');
    }
  }

  function setGoalWeight(el: HTMLInputElement) {
    const raw = el.value.trim();
    // The shown value is rounded; saving it back would move an imperial goal a little.
    if (raw === goalShown) return;
    if (raw === '') {
      if (goalKg !== null) void salo.savePreferences({ goal_weight_kg: null });
      return;
    }
    const v = Number(raw);
    const kg = imperial ? v / LB_PER_KG : v;
    if (!Number.isFinite(v) || kg < GOAL_MIN_KG || kg > GOAL_MAX_KG) {
      salo.toast(`Goal weight must be between ${goalMin} and ${goalMax} ${unit}`);
      el.value = goalShown;
      return;
    }
    void salo.savePreferences({ goal_weight_kg: Math.round(kg * 100) / 100 });
  }

  function stepRest(delta: number) {
    const next = Math.min(REST_MAX, Math.max(REST_MIN, rest + delta));
    if (next !== rest) void salo.savePreferences({ default_rest_sec: next });
  }
</script>

<section>
  <SectionHeading title="Body" />

  <SettingRow label="Units">
    <div class="units">
      <Segmented
        options={UNITS}
        value={salo.profile?.unit_system ?? 'metric'}
        ariaLabel="Units"
        onChange={(v) => void setUnits(v)}
      />
    </div>
  </SettingRow>

  <SettingRow label="Goal weight" hint="Leave blank for no goal" forId="set-goal-weight">
    <input
      id="set-goal-weight"
      class="salo-input num tabular"
      type="number"
      inputmode="decimal"
      min={goalMin}
      max={goalMax}
      step="0.1"
      placeholder="None"
      value={goalShown}
      onchange={(e) => setGoalWeight(e.currentTarget)}
    />
    <span class="unit">{unit}</span>
  </SettingRow>

  <SettingRow label="Default rest timer" hint="Between sets">
    <div class="stepper">
      <button
        type="button"
        class="salo-btn-secondary step"
        aria-label="15 seconds less"
        disabled={rest <= REST_MIN}
        onclick={() => stepRest(-REST_STEP)}
      >
        &minus;15 s
      </button>
      <span class="rest tabular" aria-live="polite">{rest} s</span>
      <button
        type="button"
        class="salo-btn-secondary step"
        aria-label="15 seconds more"
        disabled={rest >= REST_MAX}
        onclick={() => stepRest(REST_STEP)}
      >
        +15 s
      </button>
    </div>
  </SettingRow>
</section>

<style>
  .units {
    width: 192px;
    max-width: 100%;
  }

  .num {
    width: 96px;
    text-align: right;
    /* No spinner arrows: they would sit on top of the right-aligned number. */
    -moz-appearance: textfield;
    appearance: textfield;
  }

  .num::-webkit-outer-spin-button,
  .num::-webkit-inner-spin-button {
    margin: 0;
    -webkit-appearance: none;
  }

  .unit {
    width: 40px;
    font-size: 13px;
    color: var(--muted);
  }

  .stepper {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .step {
    min-width: 44px;
    min-height: 44px;
    padding: 0 10px;
    white-space: nowrap;
  }

  .rest {
    min-width: 52px;
    font-size: 15px;
    font-weight: 800;
    text-align: center;
    white-space: nowrap;
    color: var(--cream);
  }
</style>
