<script lang="ts">
  import { onMount } from 'svelte';
  import AddSheet from './components/AddSheet.svelte';
  import AuthScreen from './components/AuthScreen.svelte';
  import DiaryView from './components/DiaryView.svelte';
  import ExerciseModal from './components/ExerciseModal.svelte';
  import FoodPickerModal from './components/FoodPickerModal.svelte';
  import HeroStudioView from './components/HeroStudioView.svelte';
  import OnboardingWizard from './components/OnboardingWizard.svelte';
  import ProfileView from './components/ProfileView.svelte';
  import ProgressView from './components/ProgressView.svelte';
  import RecipesView from './components/RecipesView.svelte';
  import ServerConnectScreen from './components/ServerConnectScreen.svelte';
  import WorkoutInterim from './components/WorkoutInterim.svelte';
  import PlanTab from './components/plan/PlanTab.svelte';
  import QuestSheet from './components/plan/QuestSheet.svelte';
  import DateSwitcher from './components/ui/DateSwitcher.svelte';
  import Icon from './components/ui/Icon.svelte';
  import Segmented from './components/ui/Segmented.svelte';
  import Toast from './components/ui/Toast.svelte';
  import TopNav from './components/ui/TopNav.svelte';
  import WindowLight from './components/ui/WindowLight.svelte';
  import type { AddKind } from './lib/addKinds';
  import { lightFor, minuteOfDay } from './lib/light';
  import { salo } from './lib/state.svelte';
  import { openQuestSheet, planUi } from './lib/stores/planUi.svelte';
  import type { HabitDto, MealSlot, TaskDto } from './lib/types';
  import { todayIsoDate } from './lib/units';

  // Sub-views inside a tab: session-only, not saved.
  type DietView = 'diary' | 'recipes';
  const DIET_VIEWS = [
    { value: 'diary', label: 'Diary' },
    { value: 'recipes', label: 'Recipes' },
  ];
  let dietView = $state<DietView>('diary');

  let addSheetOpen = $state(false);
  let foodModalOpen = $state(false);
  let foodModalMeal = $state<MealSlot>('lunch');
  let exerciseModalOpen = $state(false);

  let mainEl = $state<HTMLElement | null>(null);
  let pulling = $state(false);
  let startY = 0;
  let pullDistance = $state(0);
  const PULL_THRESHOLD = 54;

  // The theme attribute follows the light mode; the browser chrome follows the canvas each minute.
  $effect(() => {
    const mode = salo.preferences.light_mode;
    document.documentElement.setAttribute('data-theme', mode === 'sandstone' ? 'sandstone' : 'night');
    const meta = document.querySelector('meta[name="theme-color"]');
    let timer: ReturnType<typeof setTimeout> | undefined;
    const paint = () => {
      meta?.setAttribute('content', lightFor(mode, minuteOfDay(new Date()))['--canvas']);
      timer = setTimeout(paint, 60_000 - (Date.now() % 60_000) + 50);
    };
    paint();
    return () => clearTimeout(timer);
  });

  function onTouchStart(e: TouchEvent) {
    if (
      !mainEl ||
      mainEl.scrollTop > 0 ||
      salo.refreshing ||
      addSheetOpen ||
      foodModalOpen ||
      exerciseModalOpen ||
      planUi.sheet !== null
    ) {
      return;
    }
    startY = e.touches[0].clientY;
    pulling = true;
  }

  function onTouchMove(e: TouchEvent) {
    if (!pulling || !mainEl) return;
    const dy = e.touches[0].clientY - startY;
    if (dy > 0 && mainEl.scrollTop <= 0) {
      pullDistance = Math.min(84, dy * 0.45);
      if (dy > 8) e.preventDefault();
    } else {
      pullDistance = 0;
    }
  }

  function onTouchEnd() {
    if (!pulling) return;
    pulling = false;
    if (pullDistance >= PULL_THRESHOLD) {
      void salo.refreshAll();
    }
    pullDistance = 0;
  }

  onMount(() => {
    void salo.init();
  });

  function openFoodPicker(meal: MealSlot) {
    foodModalMeal = meal;
    foodModalOpen = true;
  }

  /** The (+) sheet and the Workout tab show no date, so they log for today. */
  function focusToday() {
    const today = todayIsoDate();
    if (salo.activeDate !== today) void salo.loadDiary(today);
  }

  function logCardio() {
    focusToday();
    exerciseModalOpen = true;
  }

  /** The (+) sheet's one router: close it, then open the kind's own form. One line per kind. */
  function openAdd(kind: AddKind) {
    addSheetOpen = false;
    if (kind === 'quest') openQuestSheet({ mode: 'new', kind: 'todo', date: null });
    else if (kind === 'food') /* PLAN-4: food logger */ { focusToday(); openFoodPicker('lunch'); }
    else if (kind === 'weight') /* PLAN-4: weight quick log */ salo.setTab('weight');
    else /* PLAN-5: workout actions */ logCardio();
  }
</script>

<div class="salo-shell">
  <div class="light-frame" aria-hidden="true">
    <WindowLight mode={salo.preferences.light_mode} windowLight={salo.preferences.window_light} />
  </div>

  {#if !salo.ready}
    <div class="grid flex-1 place-items-center text-sm text-[var(--muted)]">
      Loading Salo...
    </div>
  {:else if salo.needsServerSetup}
    <ServerConnectScreen />
  {:else if !salo.user}
    <AuthScreen />
  {:else if !salo.profile}
    <OnboardingWizard />
  {:else}
    <TopNav
      active={salo.activeTab}
      nutritionOnly={salo.nutritionOnly}
      onSelect={(t) => salo.setTab(t)}
      onAdd={() => (addSheetOpen = true)}
    />

    {#if !salo.online || salo.queuedCount > 0}
      <button type="button" class="sync-banner" onclick={() => salo.syncNow()}>
        <span class="sync-icon"><Icon name="sync" size={16} /></span>
        <span class="sync-status">
          {salo.syncing ? 'Syncing…' : salo.online ? 'Not synced' : 'Offline'}{#if salo.queuedCount > 0}
            · {salo.queuedCount} change{salo.queuedCount === 1 ? '' : 's'} waiting{/if}
        </span>
        {#if !salo.syncing}<span class="sync-action">Sync now</span>{/if}
      </button>
    {/if}

    <!-- The only scroller, with pull-to-refresh. -->
    <main
      bind:this={mainEl}
      ontouchstart={onTouchStart}
      ontouchmove={onTouchMove}
      ontouchend={onTouchEnd}
      ontouchcancel={onTouchEnd}
      class="flex-1 overflow-y-auto overscroll-y-contain px-4 pb-8 pt-3"
    >
      {#if pullDistance > 4 || salo.refreshing}
        <div
          class="flex items-center justify-center gap-2 overflow-hidden text-xs font-semibold text-[var(--muted)] transition-all duration-150"
          style="height: {salo.refreshing ? 42 : Math.round(pullDistance)}px;"
        >
          {#if salo.refreshing}
            <span class="inline-block h-3.5 w-3.5 animate-spin rounded-full border-2 border-[var(--sage-ink)] border-t-transparent"></span>
            <span>Refreshing...</span>
          {:else if pullDistance >= PULL_THRESHOLD}
            <span class="text-[var(--sage-ink)]">Release to refresh</span>
          {:else}
            <span>Pull to refresh</span>
          {/if}
        </div>
      {/if}

      {#if salo.activeTab === 'workout'}
        <WorkoutInterim onLogCardio={logCardio} />
      {:else if salo.activeTab === 'diet'}
        <div class="tab-head">
          <div class="date-row">
            <DateSwitcher
              date={salo.activeDate}
              today={todayIsoDate()}
              onChange={(iso) => void salo.loadDiary(iso)}
            />
          </div>
          <Segmented
            options={DIET_VIEWS}
            value={dietView}
            onChange={(v) => (dietView = v as DietView)}
            ariaLabel="Diet view"
          />
        </div>
        {#if dietView === 'diary'}
          <DiaryView onAddFood={openFoodPicker} onAddExercise={() => (exerciseModalOpen = true)} />
        {:else}
          <RecipesView />
        {/if}
      {:else if salo.activeTab === 'weight'}
        <ProgressView />
      {:else if salo.activeTab === 'plan'}
        <PlanTab onSwapWorkout={(d) => salo.setTab('workout') /* PLAN-5: open the day-override sheet for d */} />
      {:else if salo.activeTab === 'hero'}
        <HeroStudioView />
      {:else}
        <ProfileView />
      {/if}
    </main>

    <AddSheet open={addSheetOpen} nutritionOnly={salo.nutritionOnly} onClose={() => (addSheetOpen = false)} onOpen={openAdd} />
    <FoodPickerModal
      open={foodModalOpen}
      initialMeal={foodModalMeal}
      onClose={() => (foodModalOpen = false)}
    />
    <ExerciseModal open={exerciseModalOpen} onClose={() => (exerciseModalOpen = false)} />
    <QuestSheet />
  {/if}

  <Toast />
</div>

<style>
  /* Holds the window light inside the shell frame: `contain: paint` makes it the containing
     block of the light's fixed layer and clips it, so nothing spills past the rounded frame on
     desktop. z-index -1 inside the shell's stacking context keeps it behind all content while
     sheets (z 50) and the toast (z 60) still stack above the top nav (z 20). */
  .light-frame {
    position: absolute;
    inset: 0;
    z-index: -1;
    overflow: hidden;
    contain: paint;
    border-radius: inherit;
    pointer-events: none;
  }

  .sync-banner {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    margin: 8px 16px 0;
    padding: 0 14px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: var(--raised);
    color: var(--cream);
    font: inherit;
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .sync-banner:active {
    transform: scale(0.97);
  }

  .sync-banner:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .sync-icon {
    flex-shrink: 0;
    color: var(--muted);
  }

  .sync-status {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: left;
  }

  .sync-action {
    flex-shrink: 0;
    font-weight: 800;
    color: var(--sage-ink);
  }

  .tab-head {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 12px;
  }

  .date-row {
    display: flex;
    justify-content: center;
  }
</style>
