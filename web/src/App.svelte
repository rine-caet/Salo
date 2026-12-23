<script lang="ts">
  import { onMount, tick } from 'svelte';
  import AddSheet from './components/AddSheet.svelte';
  import AddButton from './components/ui/AddButton.svelte';
  import EditHomeSheet from './components/home/EditHomeSheet.svelte';
  import HomeTab from './components/home/HomeTab.svelte';
  import AuthScreen from './components/AuthScreen.svelte';
  import DietTab from './components/diet/DietTab.svelte';
  import FoodLogger from './components/diet/FoodLogger.svelte';
  import ExerciseModal from './components/ExerciseModal.svelte';
  import HeroTab from './components/hero/HeroTab.svelte';
  import OnboardingWizard from './components/OnboardingWizard.svelte';
  import ServerConnectScreen from './components/ServerConnectScreen.svelte';
  import Welcome from './components/Welcome.svelte';
  import { authModeFor, welcomeVariant, type WelcomeChoice } from './lib/welcome';
  import ServerTooOld from './components/ServerTooOld.svelte';
  import SettingsView from './components/SettingsView.svelte';
  import WorkoutView from './components/workout/WorkoutView.svelte';
  import WorkoutAddSheet, { type WorkoutAddChoice } from './components/workout/WorkoutAddSheet.svelte';
  import WeightTab from './components/weight/WeightTab.svelte';
  import { dietSub } from './lib/stores/dietSub.svelte';
  import PlanTab from './components/plan/PlanTab.svelte';
  import QuestSheet from './components/plan/QuestSheet.svelte';
  import JournalSheet from './components/plan/JournalSheet.svelte';
  import WaterSheet from './components/water/WaterSheet.svelte';
  import SyncBanner from './components/ui/SyncBanner.svelte';
  import SegmentedChoice from './components/ui/SegmentedChoice.svelte';
  import Toast from './components/ui/Toast.svelte';
  import BottomNav from './components/ui/BottomNav.svelte';
  import WindowLight from './components/ui/WindowLight.svelte';
  import { ADD_HINT_KEY, foodLogDate, shouldShowAddHint, type AddKind } from './lib/addKinds';
  import { lightFor, minuteOfDay } from './lib/light';
  import { salo } from './lib/state.svelte';
  import { closeJournal, openJournal, openQuestSheet, planUi } from './lib/stores/planUi.svelte';
  import { workouts } from './lib/stores/workouts.svelte';
  import type { HabitDto, MealSlot, TaskDto } from './lib/types';
  import { todayIsoDate } from './lib/units';

  // Sub-views inside a tab: session-only, not saved.

  let addSheetOpen = $state(false);
  let foodModalOpen = $state(false);
  /** null: by the time of day. */
  let foodModalMeal = $state<MealSlot | null>(null);
  let foodModalDate = $state(todayIsoDate());
  let exerciseModalOpen = $state(false);
  let workoutAddOpen = $state(false);

  let mainEl = $state<HTMLElement | null>(null);
  let pulling = $state(false);
  let startY = 0;
  let pullDistance = $state(0);
  const PULL_THRESHOLD = 54;

  // The theme attribute follows the theme; the browser chrome follows the canvas each minute.
  $effect(() => {
    const mode = salo.preferences.light_mode;
    const theme = salo.preferences.theme;
    document.documentElement.setAttribute('data-theme', theme);
    const meta = document.querySelector('meta[name="theme-color"]');
    let timer: ReturnType<typeof setTimeout> | undefined;
    const paint = () => {
      const canvas = lightFor(mode, minuteOfDay(new Date()), theme)['--canvas'];
      meta?.setAttribute('content', canvas);
      // Android app: paint the status and gesture bar areas the same colour.
      (window as { SaloSystemBars?: { setColor(c: string): void } }).SaloSystemBars?.setColor(canvas);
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
      workoutAddOpen ||
      planUi.sheet !== null
    ) {
      return;
    }
    // Any open sheet or modal (ModalSheet, scanner) owns the touch.
    if (document.querySelector('[aria-modal="true"]')) return;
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

  function openFoodPicker(meal: MealSlot | null, date = todayIsoDate()) {
    foodModalMeal = meal;
    foodModalDate = date;
    foodModalOpen = true;
  }

  /** Where no date shows (Home, the Workout tab), logging is for today. */
  function focusToday() {
    const today = todayIsoDate();
    if (salo.activeDate !== today) void salo.loadDiary(today);
  }

  /** (+) > Food: the day the Food tab shows, else today. */
  function logFoodFromAdd() {
    const today = todayIsoDate();
    const date = foodLogDate({ tab: salo.activeTab, dietSub: dietSub.value, activeDate: salo.activeDate, today });
    if (date === today) focusToday();
    openFoodPicker(null, date);
  }

  let waterOpen = $state(false);

  /** The welcome page's choice; back to the welcome page whenever nobody is signed in. */
  let authChoice = $state<WelcomeChoice | null>(null);
  $effect(() => {
    if (!salo.user) authChoice = null;
  });
  let editHomeOpen = $state(false);
  /** The bar hides while typing; the round (+) hides with it. */
  let barHidden = $state(false);

  /** The water sheet, from Home's Water card and the (+) sheet's Water tile. */
  function openWater() {
    waterOpen = true;
  }

  function logCardio() {
    focusToday();
    exerciseModalOpen = true;
  }

  /** (+) > Workout's choices; the Workout tab opens on today. */
  async function pickWorkout(choice: WorkoutAddChoice) {
    workoutAddOpen = false;
    await tick();
    const today = todayIsoDate();
    if (choice === 'cardio') {
      logCardio();
    } else if (choice === 'change-day') {
      workouts.openOverride(today);
      salo.setTab('workout');
    } else {
      workouts.subTab = 'session';
      if (workouts.date !== today) void workouts.setDate(today);
      salo.setTab('workout');
    }
  }

  /**
   * The (+) sheet's one router: close it, then open the kind's own form. One line per kind. The
   * form opens once the (+) sheet has closed and handed focus back to (+), so closing the form
   * returns focus there too, not to the vanished tile.
   */
  async function openAdd(kind: AddKind) {
    addSheetOpen = false;
    await tick();
    if (kind === 'quest') openQuestSheet({ mode: 'new', kind: 'todo', date: null });
    else if (kind === 'food') logFoodFromAdd();
    else if (kind === 'weight') /* PLAN-4: weight quick log */ { dietSub.openWeight(); salo.setTab('diet'); }
    else if (kind === 'journal') openJournal(todayIsoDate());
    else if (kind === 'water') openWater();
    else workoutAddOpen = true;
  }

  // First run: one toast pointing at (+), once the (empty) diary has loaded.
  $effect(() => {
    if (!salo.ready || !salo.user || !salo.profile || !salo.diary) return;
    let seen = false;
    try {
      seen = localStorage.getItem(ADD_HINT_KEY) === '1';
    } catch {
      seen = true;
    }
    if (!shouldShowAddHint(seen, salo.diary.entries.length)) return;
    try {
      localStorage.setItem(ADD_HINT_KEY, '1');
    } catch {
      /* private mode: skip the hint rather than repeat it */
    }
    salo.toast('Tap + to log food, water, weight, quests or a workout.');
  });
</script>

<div class="salo-shell">
  <div class="light-frame" aria-hidden="true">
    <WindowLight mode={salo.preferences.light_mode} theme={salo.preferences.theme} windowLight={salo.preferences.window_light} />
  </div>

  {#if !salo.ready}
    <div class="grid flex-1 place-items-center text-sm text-[var(--muted)]">
      Loading Salo...
    </div>
  {:else if salo.needsServerSetup && !salo.user && !authChoice}
    <Welcome newServer={false} onChoose={(c) => (authChoice = c)} />
  {:else if salo.needsServerSetup}
    <ServerConnectScreen onBack={salo.user ? undefined : () => (authChoice = null)} />
  {:else if salo.serverTooOld}
    <ServerTooOld />
  {:else if !salo.user && salo.sessionExpired && !authChoice}
    <AuthScreen
      initialMode="login"
      notice="You were signed out on this device, for example after a password change. Sign in again: changes that haven’t synced yet are kept here and sync once you’re back."
      onBack={() => (salo.sessionExpired = false)}
    />
  {:else if !salo.user && !authChoice}
    <Welcome newServer={welcomeVariant(salo.hasUsers) === 'new-server'} onChoose={(c) => (authChoice = c)} />
  {:else if !salo.user && authChoice}
    <AuthScreen initialMode={authModeFor(authChoice, salo.hasUsers)} onBack={() => (authChoice = null)} />
  {:else if !salo.profile}
    <OnboardingWizard />
  {:else}


    <SyncBanner />

    <!-- The only scroller, with pull-to-refresh. -->
    <main
      bind:this={mainEl}
      ontouchstart={onTouchStart}
      ontouchmove={onTouchMove}
      ontouchend={onTouchEnd}
      ontouchcancel={onTouchEnd}
      class="flex-1 overflow-y-auto overscroll-y-contain px-4 pb-[calc(var(--add-btn)+var(--s-4)*2)] pt-3"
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

      {#if salo.activeTab === 'home'}
        <HomeTab
          onOpenWater={openWater}
          onLogFood={() => {
            focusToday();
            openFoodPicker(null);
          }}
          onEditHome={() => (editHomeOpen = true)}
        />
      {:else if salo.activeTab === 'workout'}
        <WorkoutView />
      {:else if salo.activeTab === 'diet'}
        <DietTab onLogFood={openFoodPicker} />
      {:else if salo.activeTab === 'weight'}
        <WeightTab />
      {:else if salo.activeTab === 'plan'}
        <PlanTab
          onSwapWorkout={(d) => {
            workouts.openOverride(d);
            salo.setTab('workout');
          }}
        />
      {:else if salo.activeTab === 'hero'}
        <HeroTab />
      {:else}
        <SettingsView />
      {/if}
    </main>

    <BottomNav
      active={salo.activeTab}
      nutritionOnly={salo.nutritionOnly}
      onSelect={(t) => salo.setTab(t)}
      bind:hidden={barHidden}
    />
    <AddButton open={addSheetOpen} hidden={barHidden} onClick={() => (addSheetOpen = !addSheetOpen)} />

    <EditHomeSheet open={editHomeOpen} onClose={() => (editHomeOpen = false)} />
    <AddSheet open={addSheetOpen} nutritionOnly={salo.nutritionOnly} onClose={() => (addSheetOpen = false)} onOpen={openAdd} />
    <FoodLogger open={foodModalOpen} date={foodModalDate} initialMeal={foodModalMeal} onClose={() => (foodModalOpen = false)} />
    <ExerciseModal open={exerciseModalOpen} onClose={() => (exerciseModalOpen = false)} />
    <WorkoutAddSheet open={workoutAddOpen} onClose={() => (workoutAddOpen = false)} onPick={pickWorkout} />
    <QuestSheet />
    <JournalSheet
      open={planUi.journalDate !== null}
      date={planUi.journalDate ?? todayIsoDate()}
      onClose={closeJournal}
      onDateChange={openJournal}
    />
    <WaterSheet open={waterOpen} onClose={() => (waterOpen = false)} />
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
</style>
