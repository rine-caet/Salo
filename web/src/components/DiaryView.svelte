<script lang="ts">
  import { api } from '../lib/api';
  import { salo } from '../lib/state.svelte';
  import type { DiaryEntryDto, ExerciseEntryDto, MealSlot } from '../lib/types';
  import { shiftIsoDate } from '../lib/units';
  import ModalSheet from './ModalSheet.svelte';

  let {
    onAddFood,
    onAddExercise,
  }: {
    onAddFood: (meal: MealSlot) => void;
    onAddExercise: () => void;
  } = $props();

  const MEALS: Array<{ key: MealSlot; label: string; icon: string }> = [
    { key: 'breakfast', label: 'Breakfast', icon: '☀️' },
    { key: 'lunch', label: 'Lunch', icon: '🍲' },
    { key: 'dinner', label: 'Dinner', icon: '🌙' },
    { key: 'snack', label: 'Snacks', icon: '🍎' },
  ];

  let collapsed = $state<Record<string, boolean>>({});
  let nutritionDetailsOpen = $state(false);
  let selectedEntry = $state<DiaryEntryDto | null>(null);
  let editAmount = $state(1);
  let selectedExercise = $state<ExerciseEntryDto | null>(null);

  const summary = $derived(salo.diary?.summary);
  const targets = $derived(salo.diary?.targets);
  const remaining = $derived(Math.round(summary?.remaining_kcal ?? 0));
  const effectiveGoal = $derived(Math.round(summary?.effective_goal_kcal ?? 0));
  const foodKcal = $derived(Math.round(summary?.food_kcal ?? 0));
  const exKcal = $derived(Math.round(summary?.exercise_kcal ?? 0));

  const ringCirc = 307.88;
  const ringOffset = $derived.by(() => {
    const ratio = effectiveGoal > 0 ? Math.min(1, foodKcal / effectiveGoal) : 0;
    return (ringCirc * (1 - ratio)).toFixed(2);
  });

  function pct(val: number, target: number): number {
    return Math.min(100, Math.round((val / Math.max(1, target)) * 100));
  }

  function shortPortion(e: DiaryEntryDto): string {
    const imperial = salo.profile?.unit_system === 'imperial';
    if (imperial && e.portion_label.includes('g)')) {
      return `${(e.gram_weight / 28.3495).toFixed(1)} oz`;
    }
    const clean = e.portion_label.replace(/\s*\([^)]*\)/, '');
    return e.amount === 1 ? clean : `${e.amount} × ${clean}`;
  }

  function openEntry(entry: DiaryEntryDto) {
    selectedEntry = entry;
    editAmount = entry.amount;
  }

  function saveEntryEdit() {
    if (!selectedEntry) return;
    const entry = selectedEntry;
    const nextAmt = Math.max(0.05, editAmount);
    selectedEntry = null;
    salo.patchDiaryEntryLocal(entry, nextAmt);
    salo.toast('Serving updated');
  }

  function removeEntry() {
    if (!selectedEntry) return;
    const entry = selectedEntry;
    selectedEntry = null;
    salo.deleteDiaryEntryLocal(entry);
    salo.toast('Entry removed');
  }

  function removeExercise() {
    if (!selectedExercise) return;
    const ex = selectedExercise;
    selectedExercise = null;
    salo.deleteExerciseEntryLocal(ex);
    salo.toast('Exercise removed');
  }

  async function copyYesterday() {
    const yesterday = shiftIsoDate(salo.activeDate, -1);
    try {
      const res = await api.copyDay(yesterday, salo.activeDate);
      if (res.copied > 0) {
        await salo.loadDiary(salo.activeDate);
        salo.toast(`Copied ${res.copied} items from yesterday`);
      } else {
        salo.toast('Nothing logged yesterday to copy');
      }
    } catch {
      salo.toast('Copying requires server connection');
    }
  }
</script>

<!-- BREATHING CALORIE HERO CARD -->
<button
  type="button"
  onclick={() => (nutritionDetailsOpen = true)}
  class="salo-card relative block w-full text-left transition-colors hover:border-[var(--accent)]/40"
>
  <span class="absolute right-4 top-3.5 text-[11.5px] font-semibold text-[var(--text-dim)]">
    Details &rsaquo;
  </span>

  <div class="mb-4 flex flex-col items-center">
    <div class="relative grid h-[140px] w-[140px] place-items-center">
      <svg class="h-[140px] w-[140px] -rotate-90" viewBox="0 0 120 120">
        <circle cx="60" cy="60" r="49" fill="none" stroke="var(--bg-card-2)" stroke-width="10" />
        <circle
          cx="60"
          cy="60"
          r="49"
          fill="none"
          stroke={remaining < 0 ? 'var(--rose)' : 'var(--accent)'}
          stroke-width="10"
          stroke-linecap="round"
          stroke-dasharray={ringCirc}
          stroke-dashoffset={ringOffset}
          class="transition-all duration-300"
        />
      </svg>
      <div class="absolute text-center leading-tight">
        <div
          class="text-[28px] font-extrabold tracking-tight tabular-nums"
          style="color: {remaining < 0 ? 'var(--rose)' : 'var(--text)'}"
        >
          {Math.abs(remaining).toLocaleString()}
        </div>
        <div class="text-[11px] font-medium text-[var(--text-muted)]">
          {remaining < 0 ? 'kcal over' : 'kcal left'}
        </div>
      </div>
    </div>
    <div class="mt-2 text-xs text-[var(--text-muted)] tabular-nums">
      {foodKcal.toLocaleString()} of {effectiveGoal.toLocaleString()} kcal
    </div>
  </div>

  <div class="grid grid-cols-3 gap-3 border-t border-[var(--border)] pt-3.5">
    <div>
      <div class="mb-1 text-[11.5px] font-semibold text-[var(--text-muted)]">Protein</div>
      <div class="h-1.5 overflow-hidden rounded-full bg-[var(--bg-card-2)]">
        <div
          class="h-full rounded-full bg-[var(--green)] transition-all duration-300"
          style="width: {pct(summary?.protein_g ?? 0, targets?.target_protein ?? 1)}%"
        ></div>
      </div>
      <div class="mt-1 text-[11.5px] font-semibold tabular-nums">
        {Math.round(summary?.protein_g ?? 0)} / {Math.round(targets?.target_protein ?? 0)} g
      </div>
    </div>

    <div>
      <div class="mb-1 text-[11.5px] font-semibold text-[var(--text-muted)]">Carbs</div>
      <div class="h-1.5 overflow-hidden rounded-full bg-[var(--bg-card-2)]">
        <div
          class="h-full rounded-full bg-[var(--accent)] transition-all duration-300"
          style="width: {pct(summary?.carbs_g ?? 0, targets?.target_carbs ?? 1)}%"
        ></div>
      </div>
      <div class="mt-1 text-[11.5px] font-semibold tabular-nums">
        {Math.round(summary?.carbs_g ?? 0)} / {Math.round(targets?.target_carbs ?? 0)} g
      </div>
    </div>

    <div>
      <div class="mb-1 text-[11.5px] font-semibold text-[var(--text-muted)]">Fat</div>
      <div class="h-1.5 overflow-hidden rounded-full bg-[var(--bg-card-2)]">
        <div
          class="h-full rounded-full bg-[var(--amber)] transition-all duration-300"
          style="width: {pct(summary?.fat_g ?? 0, targets?.target_fat ?? 1)}%"
        ></div>
      </div>
      <div class="mt-1 text-[11.5px] font-semibold tabular-nums">
        {Math.round(summary?.fat_g ?? 0)} / {Math.round(targets?.target_fat ?? 0)} g
      </div>
    </div>
  </div>
</button>

{#if (salo.diary?.entries.length ?? 0) === 0 && !salo.loadingDiary}
  <button
    type="button"
    onclick={copyYesterday}
    class="salo-btn-secondary mb-3 w-full text-xs text-[var(--text-muted)]"
  >
    Copy yesterday's meals
  </button>
{/if}

<!-- MEAL SECTIONS -->
{#each MEALS as meal}
  {@const items = salo.diary?.entries.filter((e) => e.meal_slot === meal.key) ?? []}
  {@const mealKcal = Math.round(items.reduce((s, e) => s + e.kcal, 0))}
  <div class="salo-card mb-2.5 overflow-hidden p-0">
    <div
      class="flex cursor-pointer items-center justify-between px-3.5 py-3"
      role="button"
      tabindex="0"
      onclick={() => (collapsed[meal.key] = !collapsed[meal.key])}
      onkeydown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') collapsed[meal.key] = !collapsed[meal.key];
      }}
    >
      <div class="flex items-center gap-2.5">
        <div class="grid h-8 w-8 place-items-center rounded-xl bg-[var(--bg-card-2)] text-sm">
          {meal.icon}
        </div>
        <div class="text-sm font-bold">{meal.label}</div>
      </div>

      <div class="flex items-center gap-2.5">
        {#if mealKcal > 0}
          <span class="text-xs font-semibold text-[var(--text-muted)] tabular-nums">
            {mealKcal}
          </span>
        {/if}
        <button
          type="button"
          onclick={(e) => {
            e.stopPropagation();
            onAddFood(meal.key);
          }}
          class="grid h-7 w-7 place-items-center rounded-full bg-[var(--accent-soft)] text-lg font-semibold leading-none text-[var(--accent)]"
          aria-label="Add to {meal.label}"
        >
          +
        </button>
      </div>
    </div>

    {#if !collapsed[meal.key]}
      <div class="border-t border-[var(--border)] px-3.5 pb-1.5">
        {#if items.length === 0}
          <div class="py-2.5 text-xs text-[var(--text-dim)]">
            Tap + to log {meal.label.toLowerCase()}
          </div>
        {:else}
          {#each items as entry (entry.id)}
            <button
              type="button"
              onclick={() => openEntry(entry)}
              class="flex w-full items-center justify-between gap-3 border-b border-[var(--border)]/50 py-2.5 text-left last:border-b-0"
            >
              <div class="min-w-0 flex-1">
                <div class="truncate text-[13.5px] font-semibold">{entry.food_name}</div>
                <div class="text-xs text-[var(--text-muted)]">{shortPortion(entry)}</div>
              </div>
              <div class="shrink-0 text-[13.5px] font-semibold tabular-nums">
                {Math.round(entry.kcal)}
              </div>
            </button>
          {/each}
        {/if}
      </div>
    {/if}
  </div>
{/each}

<!-- EXERCISE CARD -->
<div class="salo-card mb-2.5 overflow-hidden p-0">
  <div
    class="flex cursor-pointer items-center justify-between px-3.5 py-3"
    role="button"
    tabindex="0"
    onclick={() => (collapsed.exercise = !collapsed.exercise)}
    onkeydown={(e) => {
      if (e.key === 'Enter' || e.key === ' ') collapsed.exercise = !collapsed.exercise;
    }}
  >
    <div class="flex items-center gap-2.5">
      <div class="grid h-8 w-8 place-items-center rounded-xl bg-[var(--bg-card-2)] text-sm">
        🏃
      </div>
      <div class="text-sm font-bold">Exercise</div>
    </div>

    <div class="flex items-center gap-2.5">
      {#if exKcal > 0}
        <span class="text-xs font-semibold text-[var(--amber)] tabular-nums">-{exKcal}</span>
      {/if}
      <button
        type="button"
        onclick={(e) => {
          e.stopPropagation();
          onAddExercise();
        }}
        class="grid h-7 w-7 place-items-center rounded-full bg-[var(--accent-soft)] text-lg font-semibold leading-none text-[var(--accent)]"
        aria-label="Add Exercise"
      >
        +
      </button>
    </div>
  </div>

  {#if !collapsed.exercise}
    <div class="border-t border-[var(--border)] px-3.5 pb-1.5">
      {#if (salo.diary?.exercises.length ?? 0) === 0}
        <div class="py-2.5 text-xs text-[var(--text-dim)]">Tap + to log a workout</div>
      {:else}
        {#each salo.diary?.exercises ?? [] as ex (ex.id)}
          <button
            type="button"
            onclick={() => (selectedExercise = ex)}
            class="flex w-full items-center justify-between gap-3 border-b border-[var(--border)]/50 py-2.5 text-left last:border-b-0"
          >
            <div class="min-w-0 flex-1">
              <div class="truncate text-[13.5px] font-semibold">{ex.activity_name}</div>
              <div class="text-xs text-[var(--text-muted)]">{Math.round(ex.duration_min)} min</div>
            </div>
            <div class="shrink-0 text-[13.5px] font-semibold text-[var(--amber)] tabular-nums">
              -{Math.round(ex.calories_burned)}
            </div>
          </button>
        {/each}
      {/if}
    </div>
  {/if}
</div>

<!-- DAILY NUTRITION DETAILS MODAL -->
<ModalSheet
  open={nutritionDetailsOpen}
  title="Today's Nutrition"
  onClose={() => (nutritionDetailsOpen = false)}
>
  {#if summary && targets}
    <div class="salo-card space-y-2 text-sm">
      <div class="font-bold">Energy Balance</div>
      <div class="flex justify-between">
        <span class="text-[var(--text-muted)]">Daily Target</span>
        <strong>{Math.round(targets.target_kcal).toLocaleString()} kcal</strong>
      </div>
      <div class="flex justify-between">
        <span class="text-[var(--text-muted)]">Food Eaten</span>
        <strong>{foodKcal.toLocaleString()} kcal</strong>
      </div>
      <div class="flex justify-between">
        <span class="text-[var(--text-muted)]">Exercise Burned</span>
        <strong class="text-[var(--amber)]">-{exKcal.toLocaleString()} kcal</strong>
      </div>
      <div class="flex justify-between border-t border-[var(--border)] pt-2">
        <span class="text-[var(--text-muted)]">Net Calories</span>
        <strong>{(foodKcal - exKcal).toLocaleString()} kcal</strong>
      </div>
    </div>

    <div class="salo-card space-y-3">
      <div class="text-sm font-bold">Macros &amp; Nutrients</div>
      {#each [
        { label: 'Protein', val: summary.protein_g, target: targets.target_protein, unit: 'g', color: 'var(--green)' },
        { label: 'Carbs', val: summary.carbs_g, target: targets.target_carbs, unit: 'g', color: 'var(--accent)' },
        { label: 'Fat', val: summary.fat_g, target: targets.target_fat, unit: 'g', color: 'var(--amber)' },
        { label: 'Fiber', val: summary.fiber_g, target: targets.target_fiber, unit: 'g', color: 'var(--teal)' },
        { label: 'Sugar', val: summary.sugar_g, target: targets.target_sugar, unit: 'g', color: 'var(--purple)' },
        { label: 'Sodium', val: summary.sodium_mg, target: targets.target_sodium_mg, unit: 'mg', color: 'var(--rose)' },
      ] as row}
        <div>
          <div class="mb-1 flex justify-between text-xs">
            <span class="font-semibold">{row.label}</span>
            <span class="text-[var(--text-muted)] tabular-nums">
              {Math.round(row.val)} / {Math.round(row.target)} {row.unit} ({pct(row.val, row.target)}%)
            </span>
          </div>
          <div class="h-1.5 overflow-hidden rounded-full bg-[var(--bg-card-2)]">
            <div
              class="h-full rounded-full"
              style="width: {pct(row.val, row.target)}%; background: {row.color};"
            ></div>
          </div>
        </div>
      {/each}
    </div>
  {/if}
</ModalSheet>

<!-- LOGGED FOOD ENTRY DETAIL MODAL -->
<ModalSheet
  open={selectedEntry !== null}
  title={selectedEntry?.food_name ?? 'Food Details'}
  onClose={() => (selectedEntry = null)}
>
  {#if selectedEntry}
    <div class="space-y-3">
      <div class="salo-card space-y-2 text-sm">
        <div class="flex items-center justify-between text-xs text-[var(--text-muted)]">
          <span>{selectedEntry.portion_label}</span>
          <span class="rounded-md bg-[var(--bg-card-2)] px-2 py-0.5 font-semibold uppercase">
            {selectedEntry.food_source}
          </span>
        </div>
        <div class="flex justify-between">
          <span class="text-[var(--text-muted)]">Calories</span>
          <strong>{Math.round(selectedEntry.kcal)} kcal</strong>
        </div>
        <div class="flex justify-between">
          <span class="text-[var(--text-muted)]">Protein</span>
          <strong>{selectedEntry.protein_g.toFixed(1)} g</strong>
        </div>
        <div class="flex justify-between">
          <span class="text-[var(--text-muted)]">Carbs</span>
          <strong>{selectedEntry.carbs_g.toFixed(1)} g</strong>
        </div>
        <div class="flex justify-between">
          <span class="text-[var(--text-muted)]">Fat</span>
          <strong>{selectedEntry.fat_g.toFixed(1)} g</strong>
        </div>
        <div class="flex justify-between text-xs text-[var(--text-muted)]">
          <span>Fiber · Sugar · Sodium</span>
          <span>
            {selectedEntry.fiber_g.toFixed(1)}g · {selectedEntry.sugar_g.toFixed(1)}g · {Math.round(selectedEntry.sodium_mg)}mg
          </span>
        </div>
      </div>

      <div class="salo-card">
        <label class="mb-1.5 block text-xs text-[var(--text-dim)]" for="edit-amt">
          Adjust Servings / Amount
        </label>
        <div class="flex gap-2">
          <input
            id="edit-amt"
            type="number"
            step="0.25"
            min="0.05"
            class="salo-input min-w-0 flex-1"
            bind:value={editAmount}
          />
          <button type="button" class="salo-btn-primary w-auto shrink-0 px-5" onclick={saveEntryEdit}>
            Update
          </button>
        </div>
      </div>

      <button type="button" class="salo-btn-danger" onclick={removeEntry}>
        Remove from Diary
      </button>
    </div>
  {/if}
</ModalSheet>

<!-- LOGGED EXERCISE DETAIL MODAL -->
<ModalSheet
  open={selectedExercise !== null}
  title={selectedExercise?.activity_name ?? 'Exercise'}
  onClose={() => (selectedExercise = null)}
>
  {#if selectedExercise}
    <div class="space-y-3">
      <div class="salo-card space-y-2 text-sm">
        <div class="flex justify-between">
          <span class="text-[var(--text-muted)]">Duration</span>
          <strong>{Math.round(selectedExercise.duration_min)} min</strong>
        </div>
        <div class="flex justify-between">
          <span class="text-[var(--text-muted)]">Calories Burned</span>
          <strong class="text-[var(--amber)]">-{Math.round(selectedExercise.calories_burned)} kcal</strong>
        </div>
        <div class="flex justify-between">
          <span class="text-[var(--text-muted)]">Method</span>
          <strong>{selectedExercise.met_value ? `MET ${selectedExercise.met_value}` : 'Manual'}</strong>
        </div>
      </div>
      <button type="button" class="salo-btn-danger" onclick={removeExercise}>
        Remove Exercise
      </button>
    </div>
  {/if}
</ModalSheet>
