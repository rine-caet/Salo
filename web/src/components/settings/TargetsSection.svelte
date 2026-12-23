<script lang="ts">
  import { customMacrosOf, type ProfilePatch } from '../../lib/profileSaver';
  import { salo } from '../../lib/state.svelte';
  import type { CustomMacroTargets, GoalType, MacroPreset } from '../../lib/types';
  import { kgToLb, lbToKg } from '../../lib/units';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import SegmentedChoice from '../ui/SegmentedChoice.svelte';
  import MilestoneRows from '../weight/MilestoneRows.svelte';
  import { save, setNumber } from './profileSave';
  import { GLASS_RANGE, WATER_GOAL_RANGE } from '../../lib/water';
  import SettingRow from './SettingRow.svelte';
  import Switch from './Switch.svelte';

  const PRESETS: { value: MacroPreset; label: string }[] = [
    { value: 'evidence_based', label: 'Evidence-based' },
    { value: 'balanced', label: 'Balanced' },
    { value: 'high_protein', label: 'High protein' },
    { value: 'low_carb', label: 'Low carb' },
    { value: 'custom', label: 'Custom' },
  ];
  const GOALS: { value: GoalType; label: string }[] = [
    // Short, so all three fit beside the row label on a phone.
    { value: 'lose', label: 'Lose' },
    { value: 'maintain', label: 'Maintain' },
    { value: 'gain', label: 'Gain' },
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

  function setGoal(v: string) {
    const goal = v as GoalType;
    if (goal === salo.profile?.goal_type) return;
    // Onboarding's pace, so Lose or Gain is not silently the same as Maintain.
    void save((p) =>
      goal !== 'maintain' && p.weekly_rate_kg === 0 ? { goal_type: goal, weekly_rate_kg: 0.4 } : { goal_type: goal },
    );
  }

  // Goal weight (moved here from Body in 0.3.0).
  const GOAL_MIN_KG = 25;
  const GOAL_MAX_KG = 350;
  const unit = $derived(imperial ? 'lb' : 'kg');
  const goalKg = $derived(salo.preferences.goal_weight_kg);
  const goalShown = $derived(
    goalKg === null ? '' : String(Number((imperial ? kgToLb(goalKg) : goalKg).toFixed(1))),
  );
  // The input's bounds in the user's unit, inside 25–350 kg after conversion.
  const goalMin = $derived(imperial ? Math.ceil(kgToLb(GOAL_MIN_KG) * 10) / 10 : GOAL_MIN_KG);
  const goalMax = $derived(imperial ? Math.floor(kgToLb(GOAL_MAX_KG) * 10) / 10 : GOAL_MAX_KG);

  function setGoalWeight(el: HTMLInputElement) {
    const raw = el.value.trim();
    // The shown value is rounded; saving it back would move an imperial goal a little.
    if (raw === goalShown) return;
    if (raw === '') {
      if (goalKg !== null) void salo.savePreferences({ goal_weight_kg: null });
      return;
    }
    const v = Number(raw);
    const kg = imperial ? lbToKg(v) : v;
    if (!Number.isFinite(v) || kg < GOAL_MIN_KG || kg > GOAL_MAX_KG) {
      salo.toast(`Goal weight must be between ${goalMin} and ${goalMax} ${unit}`);
      el.value = goalShown;
      return;
    }
    void salo.savePreferences({ goal_weight_kg: Math.round(kg * 100) / 100 });
  }

  // Water (0.4.0): the daily goal and the size of one glass, in ml.
  function setWaterMl(el: HTMLInputElement, field: 'water_goal_ml' | 'glass_ml') {
    const range = field === 'water_goal_ml' ? WATER_GOAL_RANGE : GLASS_RANGE;
    const current = salo.preferences[field];
    const raw = el.value.trim();
    // A blank field keeps what is saved, as the profile's number rows do.
    if (raw === '') {
      el.value = String(current);
      return;
    }
    const v = Number(raw);
    if (!Number.isInteger(v) || v < range.min || v > range.max) {
      const what = field === 'water_goal_ml' ? 'Daily water goal' : 'Glass size';
      salo.toast(`${what} must be between ${range.min} and ${range.max} ml`);
      el.value = String(current);
      return;
    }
    if (v !== current) void salo.savePreferences({ [field]: v });
  }

  function toggleNutritionOnly() {
    const next = !salo.nutritionOnly;
    salo.updateHeroSettingsLocal({ nutrition_only_mode: next });
    salo.toast(next ? 'Nutrition-only mode enabled' : 'Plan and Profile are back');
  }

  const rateShown = $derived(
    profile ? Number((imperial ? kgToLb(profile.weekly_rate_kg) : profile.weekly_rate_kg).toFixed(imperial ? 1 : 2)) : 0,
  );
</script>

<section>
  <SectionHeading title="Targets" />

  {#if profile && targets}
<div class="salo-card rows">
    <SettingRow label="Goal">
      <div class="seg">
        <SegmentedChoice options={GOALS} value={profile.goal_type} ariaLabel="Goal" onChange={setGoal} />
      </div>
    </SettingRow>
    {#if profile.goal_type !== 'maintain'}
      <SettingRow label="Weekly rate" forId="set-rate">
        <input
          id="set-rate"
          class="salo-input salo-num num"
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
              (v) => ({ weekly_rate_kg: Math.min(2, Number((imperial ? lbToKg(v) : v).toFixed(3))) }),
              imperial ? 'Weekly rate must be between 0 and 4.4 lb' : 'Weekly rate must be between 0 and 2 kg',
            )}
        />
        <span class="unit">{imperial ? 'lb/wk' : 'kg/wk'}</span>
      </SettingRow>
    {/if}
    <SettingRow label="Goal weight" hint="Leave blank for no goal" forId="set-goal-weight">
      <input
        id="set-goal-weight"
        class="salo-input salo-num num"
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
    <MilestoneRows />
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
    <SettingRow label="Daily water goal" forId="set-water-goal">
      <input
        id="set-water-goal"
        class="salo-input salo-num num"
        type="number"
        inputmode="numeric"
        min={WATER_GOAL_RANGE.min}
        max={WATER_GOAL_RANGE.max}
        step="50"
        value={salo.preferences.water_goal_ml}
        onchange={(e) => setWaterMl(e.currentTarget, 'water_goal_ml')}
      />
      <span class="unit">ml</span>
    </SettingRow>
    <SettingRow label="Glass size" forId="set-glass">
      <input
        id="set-glass"
        class="salo-input salo-num num"
        type="number"
        inputmode="numeric"
        min={GLASS_RANGE.min}
        max={GLASS_RANGE.max}
        step="10"
        value={salo.preferences.glass_ml}
        onchange={(e) => setWaterMl(e.currentTarget, 'glass_ml')}
      />
      <span class="unit">ml</span>
    </SettingRow>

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
            class="salo-input salo-num num"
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

    <SettingRow label="Nutrition-only mode" hint="Hides Plan and Profile">
      <Switch
        on={salo.nutritionOnly}
        label="Nutrition-only mode"
        disabled={!salo.heroProfile}
        onToggle={toggleNutritionOnly}
      />
    </SettingRow>
</div>
  {/if}
</section>

<style>
  .rows {
    padding: 0 var(--s-4);
  }

  .seg {
    width: 264px;
    max-width: 100%;
  }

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

</style>
