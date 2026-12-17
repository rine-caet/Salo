<script lang="ts">
  import { ApiError } from '../../lib/api';
  import type { ActivityLevel, Sex } from '../../lib/types';
  import { formatWeight } from '../../lib/units';
  import { save, setNumber, setSelect } from './profileSave';
  import { salo } from '../../lib/state.svelte';
  import type { UnitSystem } from '../../lib/types';
    import SectionHeading from '../ui/SectionHeading.svelte';
  import SegmentedChoice from '../ui/SegmentedChoice.svelte';
  import SettingRow from './SettingRow.svelte';

  const REST_MIN = 15;
  const REST_MAX = 600;
  const REST_STEP = 15;

  const UNITS = [
    { value: 'metric', label: 'Metric' },
    { value: 'imperial', label: 'Imperial' },
  ];

  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const SEXES = [
    { value: 'male', label: 'Male' },
    { value: 'female', label: 'Female' },
  ];
  const ACTIVITY: { value: ActivityLevel; label: string }[] = [
    { value: 'sedentary', label: 'Sedentary' },
    { value: 'lightly_active', label: 'Lightly active' },
    { value: 'moderately_active', label: 'Moderately active' },
    { value: 'very_active', label: 'Very active' },
    { value: 'extra_active', label: 'Extra active' },
  ];

  function setSex(v: string) {
    if (!salo.profile || v === salo.profile.sex) return;
    void save({ sex: v as Sex });
  }
  const profile = $derived(salo.profile);
  const rest = $derived(salo.preferences.default_rest_sec);

  async function setUnits(v: string) {
    if (!salo.profile || v === salo.profile.unit_system) return;
    try {
      await salo.saveProfile({ unit_system: v as UnitSystem });
    } catch (err) {
      salo.toast(err instanceof ApiError ? err.message : 'Updating preferences requires server connection');
    }
  }

  function stepRest(delta: number) {
    const next = Math.min(REST_MAX, Math.max(REST_MIN, rest + delta));
    if (next !== rest) void salo.savePreferences({ default_rest_sec: next });
  }
</script>

<section>
  <SectionHeading title="Body" />

<div class="salo-card rows">
  {#if profile}
    <SettingRow label="Sex">
      <div class="units">
        <SegmentedChoice options={SEXES} value={profile.sex} ariaLabel="Sex" onChange={setSex} />
      </div>
    </SettingRow>
    <SettingRow label="Age" forId="set-age">
      <input
        id="set-age"
        class="salo-input salo-num num"
        type="number"
        inputmode="numeric"
        min="13"
        max="120"
        step="1"
        value={profile.age_years}
        onchange={(e) =>
          void setNumber(e.currentTarget, () => profile.age_years, 13, 120, (v) => ({ age_years: Math.round(v) }), 'Age must be between 13 and 120')}
      />
      <span class="unit">yrs</span>
    </SettingRow>
    <SettingRow label="Height" forId="set-height">
      <input
        id="set-height"
        class="salo-input salo-num num"
        type="number"
        inputmode="decimal"
        min="90"
        max="260"
        step="0.5"
        value={profile.height_cm}
        onchange={(e) =>
          void setNumber(e.currentTarget, () => profile.height_cm, 90, 260, (v) => ({ height_cm: v }), 'Height must be between 90 and 260 cm')}
      />
      <span class="unit">cm</span>
    </SettingRow>
    <SettingRow label="Weight" hint="From your latest weigh-in">
      <span class="value tabular">{formatWeight(profile.current_weight_kg, imperial)}</span>
    </SettingRow>
  <SettingRow label="Units">
    <div class="units">
      <SegmentedChoice
        options={UNITS}
        value={salo.profile?.unit_system ?? 'metric'}
        ariaLabel="Units"
        onChange={(v) => void setUnits(v)}
      />
    </div>
  </SettingRow>


  <SettingRow label="Activity" forId="set-activity">
      <select
        id="set-activity"
        class="salo-select pick"
        value={profile.activity_level}
        onchange={(e) =>
          setSelect(e.currentTarget, (p) => p.activity_level, { activity_level: e.currentTarget.value as ActivityLevel })}
      >
        {#each ACTIVITY as a (a.value)}
          <option value={a.value}>{a.label}</option>
        {/each}
      </select>
    </SettingRow>
  {/if}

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
</div>
</section>

<style>
  .rows {
    padding: 0 var(--s-4);
  }

  .value {
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
    white-space: nowrap;
  }

  .pick {
    width: 208px;
    max-width: 100%;
  }

  .units {
    width: 192px;
    max-width: 100%;
  }

  .num {
    width: 96px;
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
