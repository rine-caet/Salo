<script lang="ts">
  import { ApiError } from '../../lib/api';
  import { customMacrosOf, type ProfilePatch } from '../../lib/profileSaver';
  import { salo } from '../../lib/state.svelte';
  import type {
    ActivityLevel,
    CustomMacroTargets,
    GoalType,
    MacroPreset,
    ProfileDto,
    Sex,
  } from '../../lib/types';
  import { formatWeight } from '../../lib/units';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import SettingRow from './SettingRow.svelte';
  import Switch from './Switch.svelte';

  const LB_PER_KG = 2.20462;

  const PRESETS: { value: MacroPreset; label: string }[] = [
    { value: 'evidence_based', label: 'Evidence-based' },
    { value: 'balanced', label: 'Balanced' },
    { value: 'high_protein', label: 'High protein' },
    { value: 'low_carb', label: 'Low carb' },
    { value: 'custom', label: 'Custom' },
  ];
  const ACTIVITY: { value: ActivityLevel; label: string }[] = [
    { value: 'sedentary', label: 'Sedentary' },
    { value: 'lightly_active', label: 'Lightly active' },
    { value: 'moderately_active', label: 'Moderately active' },
    { value: 'very_active', label: 'Very active' },
    { value: 'extra_active', label: 'Extra active' },
  ];
  const GOALS: { value: GoalType; label: string }[] = [
    { value: 'lose', label: 'Lose weight' },
    { value: 'maintain', label: 'Maintain' },
    { value: 'gain', label: 'Gain weight' },
  ];
  type MacroField = 'kcal' | 'protein_g' | 'carbs_g' | 'fat_g';
  const MACRO_FIELDS: { field: MacroField; label: string; unit: string; max: number; hint?: string }[] = [
    { field: 'kcal', label: 'Calories', unit: 'kcal', max: 10000, hint: 'Optional; blank uses the calculated target' },
    { field: 'protein_g', label: 'Protein', unit: 'g', max: 1000 },
    { field: 'carbs_g', label: 'Carbs', unit: 'g', max: 1000 },
    { field: 'fat_g', label: 'Fat', unit: 'g', max: 1000 },
  ];

  const profile = $derived(salo.profile);
  const targets = $derived(salo.targets);
  const imperial = $derived(profile?.unit_system === 'imperial');

  const kcal = (v: number) => Math.round(v).toLocaleString();
  const signedKcal = (v: number) => {
    const r = Math.round(v);
    return `${r > 0 ? '+' : r < 0 ? '−' : ''}${Math.abs(r).toLocaleString()}`;
  };

  /**
   * Profile changes go to the server as before; the diary picks up the new targets. A change
   * that depends on the profile passes a function, so it reads the profile when its save runs:
   * a save still queued behind another then builds on that one's result.
   */
  async function save(patch: ProfilePatch, offlineMsg = 'Updating your targets requires server connection') {
    try {
      await salo.saveProfile(patch);
      void salo.loadDiary(salo.activeDate);
      return true;
    } catch (err) {
      salo.toast(err instanceof ApiError ? err.message : offlineMsg);
      return false;
    }
  }

  /** The custom macros as stored now (or seeded from the targets). */
  function customBase(): CustomMacroTargets {
    return salo.profile
      ? customMacrosOf(salo.profile, salo.targets)
      : { protein_g: 0, carbs_g: 0, fat_g: 0, kcal: null };
  }

  function setPreset(el: HTMLSelectElement) {
    const preset = el.value as MacroPreset;
    // Custom starts from today's grams, so switching to it changes nothing until edited.
    void save((p) =>
      preset === 'custom' && !p.custom_macros
        ? { macro_preset: preset, custom_macros: customMacrosOf(p, salo.targets) }
        : { macro_preset: preset },
    ).then((ok) => {
      if (!ok && salo.profile) el.value = salo.profile.macro_preset;
    });
  }

  async function setMacro(field: MacroField, el: HTMLInputElement) {
    const base = customBase();
    // Snaps back to what is stored when it runs, which an earlier queued save may have changed.
    const restore = () => {
      const now = customBase()[field];
      el.value = now == null ? '' : String(now);
    };
    const raw = el.value.trim();
    let value: number | null = null;
    if (raw === '') {
      if (field !== 'kcal') return restore();
    } else {
      value = Number(raw);
      const max = field === 'kcal' ? 10000 : 1000;
      if (!Number.isFinite(value) || value < 0 || value > max) {
        salo.toast(field === 'kcal' ? 'Calories must be between 0 and 10,000' : 'Grams must be between 0 and 1,000');
        return restore();
      }
    }
    if (value === (base[field] ?? null)) return;
    // Only this field changes; the others come from the profile when the save runs.
    if (!(await save((p) => ({ custom_macros: { ...customMacrosOf(p, salo.targets), [field]: value } })))) restore();
  }

  function toggleExerciseBudget() {
    // Flips the value as saved by then, so a double tap ends where it started.
    void save(
      (p) => ({ include_exercise_in_budget: !p.include_exercise_in_budget }),
      'Updating goal rules requires server connection',
    );
  }

  /** A biometric number: checked against its range, then saved; a bad entry snaps back. */
  async function setNumber(
    el: HTMLInputElement,
    shown: () => number,
    min: number,
    max: number,
    toPatch: (v: number) => Partial<ProfileDto>,
    rangeMsg: string,
  ) {
    const restore = () => (el.value = String(shown()));
    const raw = el.value.trim();
    if (raw === '') return restore();
    const v = Number(raw);
    if (!Number.isFinite(v) || v < min || v > max) {
      salo.toast(rangeMsg);
      return restore();
    }
    if (v === shown()) return;
    if (!(await save(toPatch(v)))) restore();
  }

  /** A select: saved, or put back to the stored value when the save fails. */
  function setSelect(el: HTMLSelectElement, stored: (p: ProfileDto) => string, patch: ProfilePatch) {
    void save(patch).then((ok) => {
      if (!ok && salo.profile) el.value = stored(salo.profile);
    });
  }

  function setGoal(el: HTMLSelectElement) {
    const goal = el.value as GoalType;
    // Onboarding's pace, so Lose or Gain is not silently the same as Maintain.
    setSelect(el, (p) => p.goal_type, (p) =>
      goal !== 'maintain' && p.weekly_rate_kg === 0 ? { goal_type: goal, weekly_rate_kg: 0.4 } : { goal_type: goal },
    );
  }

  const rateShown = $derived(
    profile ? Number((imperial ? profile.weekly_rate_kg * LB_PER_KG : profile.weekly_rate_kg).toFixed(imperial ? 1 : 2)) : 0,
  );
</script>

<section>
  <SectionHeading title="Targets" />

  {#if profile && targets}
    <SettingRow label="BMR" hint="Mifflin-St Jeor">
      <span class="value tabular">{kcal(targets.bmr_kcal)} kcal</span>
    </SettingRow>
    <SettingRow label="Maintenance" hint="TDEE">
      <span class="value tabular">{kcal(targets.tdee_kcal)} kcal</span>
    </SettingRow>
    <SettingRow label="Goal adjustment">
      <span class="value tabular">{signedKcal(targets.daily_adjustment_kcal)} kcal/day</span>
    </SettingRow>
    <SettingRow label="Daily target">
      <span class="value strong tabular">{kcal(targets.target_kcal)} kcal</span>
    </SettingRow>
    {#if targets.safety_warning}
      <p class="warning">{targets.safety_warning}</p>
    {/if}

    <SettingRow label="Macro split" forId="set-preset">
      <select id="set-preset" class="salo-select pick" value={profile.macro_preset} onchange={(e) => setPreset(e.currentTarget)}>
        {#each PRESETS as p (p.value)}
          <option value={p.value}>{p.label}</option>
        {/each}
      </select>
    </SettingRow>
    {#if profile.macro_preset === 'custom'}
      {@const custom = customBase()}
      {#each MACRO_FIELDS as m (m.field)}
        <SettingRow label={m.label} hint={m.hint} forId="set-custom-{m.field}">
          <input
            id="set-custom-{m.field}"
            class="salo-input num tabular"
            type="number"
            inputmode="decimal"
            min="0"
            max={m.max}
            placeholder={m.field === 'kcal' ? 'Auto' : undefined}
            value={custom[m.field] ?? ''}
            onchange={(e) => void setMacro(m.field, e.currentTarget)}
          />
          <span class="unit">{m.unit}</span>
        </SettingRow>
      {/each}
    {/if}

    <SettingRow label="Add exercise to budget" hint="Raises the day's calorie target when you work out">
      <Switch
        on={profile.include_exercise_in_budget}
        label="Add exercise to budget"
        onToggle={toggleExerciseBudget}
      />
    </SettingRow>

    <h3 class="sub">About you</h3>
    <SettingRow label="Sex" forId="set-sex">
      <select
        id="set-sex"
        class="salo-select pick"
        value={profile.sex}
        onchange={(e) => setSelect(e.currentTarget, (p) => p.sex, { sex: e.currentTarget.value as Sex })}
      >
        <option value="male">Male</option>
        <option value="female">Female</option>
      </select>
    </SettingRow>
    <SettingRow label="Age" forId="set-age">
      <input
        id="set-age"
        class="salo-input num tabular"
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
        class="salo-input num tabular"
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
    <SettingRow label="Goal" forId="set-goal">
      <select id="set-goal" class="salo-select pick" value={profile.goal_type} onchange={(e) => setGoal(e.currentTarget)}>
        {#each GOALS as g (g.value)}
          <option value={g.value}>{g.label}</option>
        {/each}
      </select>
    </SettingRow>
    {#if profile.goal_type !== 'maintain'}
      <SettingRow label="Weekly rate" forId="set-rate">
        <input
          id="set-rate"
          class="salo-input num tabular"
          type="number"
          inputmode="decimal"
          min="0"
          max={imperial ? 4.4 : 2}
          step={imperial ? 0.1 : 0.05}
          value={rateShown}
          onchange={(e) =>
            void setNumber(
              e.currentTarget,
              () => rateShown,
              0,
              imperial ? 4.4 : 2,
              (v) => ({ weekly_rate_kg: Math.min(2, Number((imperial ? v / LB_PER_KG : v).toFixed(3))) }),
              imperial ? 'Weekly rate must be between 0 and 4.4 lb' : 'Weekly rate must be between 0 and 2 kg',
            )}
        />
        <span class="unit">{imperial ? 'lb/wk' : 'kg/wk'}</span>
      </SettingRow>
    {/if}
  {/if}
</section>

<style>
  .value {
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
    text-align: right;
    white-space: nowrap;
  }

  .strong {
    font-size: 16px;
    font-weight: 800;
  }

  .warning {
    margin: 0 0 8px;
    font-size: 13px;
    line-height: 1.4;
    color: var(--terra-ink);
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

  .pick {
    width: 208px;
    max-width: 100%;
  }

  .unit {
    width: 40px;
    font-size: 13px;
    color: var(--muted);
  }

  .sub {
    margin: 20px 0 0;
    padding-bottom: 4px;
    font-size: 14px;
    font-weight: 700;
    color: var(--muted);
  }
</style>
