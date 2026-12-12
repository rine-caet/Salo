<script lang="ts">
  import { onMount } from 'svelte';
  import AuthScreen from './components/AuthScreen.svelte';
  import CalendarView from './components/CalendarView.svelte';
  import DiaryView from './components/DiaryView.svelte';
  import ExerciseModal from './components/ExerciseModal.svelte';
  import FoodPickerModal from './components/FoodPickerModal.svelte';
  import HeroStudioView from './components/HeroStudioView.svelte';
  import OnboardingWizard from './components/OnboardingWizard.svelte';
  import ProfileView from './components/ProfileView.svelte';
  import ProgressView from './components/ProgressView.svelte';
  import QuestEditorModal from './components/QuestEditorModal.svelte';
  import RecipesView from './components/RecipesView.svelte';
  import ServerConnectScreen from './components/ServerConnectScreen.svelte';
  import TasksView from './components/TasksView.svelte';
  import { salo } from './lib/state.svelte';
  import type { HabitDto, MealSlot, TaskDto } from './lib/types';
  import { formatFriendlyDate, shiftIsoDate } from './lib/units';

  let activeTab = $state<'diary' | 'recipes' | 'progress' | 'profile'>('diary');
  let questTab = $state<'tasks' | 'calendar' | 'hero' | 'profile'>('tasks');
  let foodModalOpen = $state(false);
  let foodModalMeal = $state<MealSlot>('lunch');
  let exerciseModalOpen = $state(false);
  let questModalOpen = $state(false);
  let questModalDate = $state<string | null>(null);
  let questModalKind = $state<'todo' | 'daily' | 'habit'>('todo');
  let editingHabit = $state<HabitDto | null>(null);
  let editingTask = $state<TaskDto | null>(null);
  let calendarZoomDate = $state<string | null>(null);

  let mainEl = $state<HTMLElement | null>(null);
  let pulling = $state(false);
  let startY = 0;
  let pullDistance = $state(0);
  const PULL_THRESHOLD = 54;

  function onTouchStart(e: TouchEvent) {
    if (
      !mainEl ||
      mainEl.scrollTop > 0 ||
      salo.refreshing ||
      foodModalOpen ||
      exerciseModalOpen ||
      questModalOpen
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

  function openAddQuest(presetDate?: string | null, presetKind: 'todo' | 'daily' | 'habit' = 'todo') {
    editingHabit = null;
    editingTask = null;
    questModalDate =
      presetDate !== undefined
        ? presetDate
        : questTab === 'calendar'
          ? calendarZoomDate
          : null;
    questModalKind = presetKind;
    questModalOpen = true;
  }

  function openEditHabit(habit: HabitDto) {
    editingHabit = habit;
    editingTask = null;
    questModalDate = null;
    questModalOpen = true;
  }

  function openEditTask(task: TaskDto) {
    editingHabit = null;
    editingTask = task;
    questModalDate = task.due_date;
    questModalOpen = true;
  }
</script>

<div class="salo-shell">
  {#if !salo.ready}
    <div class="grid flex-1 place-items-center text-sm text-[var(--text-muted)]">
      Loading Salo...
    </div>
  {:else if salo.needsServerSetup}
    <ServerConnectScreen />
  {:else if !salo.user}
    <AuthScreen />
  {:else if !salo.profile}
    <OnboardingWizard />
  {:else}
    <!-- CALM HEADER -->
    <header class="flex shrink-0 items-center justify-between gap-2 px-4 pb-2 pt-3">
      <div
        class="grid h-7 w-7 shrink-0 place-items-center rounded-lg text-sm font-extrabold text-white"
        style="background: linear-gradient(135deg, var(--accent), var(--green));"
      >
        S
      </div>

      {#if !salo.heroProfile?.nutrition_only_mode}
        <div
          class="inline-flex rounded-full border border-[var(--border)] bg-[var(--bg-card)] p-0.5"
          role="tablist"
          aria-label="App Mode"
        >
          <button
            type="button"
            onclick={() => salo.setAppMode('nutrition')}
            class="rounded-full px-3 py-1 text-xs font-bold transition {salo.appMode === 'nutrition'
              ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
              : 'text-[var(--text-muted)]'}"
          >
            Nutrition
          </button>
          <button
            type="button"
            onclick={() => salo.setAppMode('quests')}
            class="rounded-full px-3 py-1 text-xs font-bold transition {salo.appMode === 'quests'
              ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
              : 'text-[var(--text-muted)]'}"
          >
            Quests
          </button>
        </div>
      {:else}
        <span class="text-sm font-bold tracking-tight">Salo</span>
      {/if}

      <button
        type="button"
        onclick={() => salo.syncNow()}
        class="grid h-7 w-7 shrink-0 place-items-center rounded-full border border-[var(--border)] bg-[var(--bg-card)]"
        title={salo.syncing
          ? 'Syncing...'
          : salo.online && salo.queuedCount === 0
            ? 'Synced'
            : 'Pending offline changes — tap to sync'}
        aria-label="Sync status"
      >
        <span
          class="h-2.5 w-2.5 rounded-full {salo.syncing ? 'animate-pulse' : ''}"
          style="background: {salo.syncing
            ? 'var(--accent)'
            : salo.online && salo.queuedCount === 0
              ? 'var(--green)'
              : 'var(--amber)'}; box-shadow: 0 0 8px {salo.syncing
            ? 'var(--accent)'
            : salo.online && salo.queuedCount === 0
              ? 'var(--green)'
              : 'var(--amber)'};"
        ></span>
      </button>
    </header>

    {#if salo.appMode === 'nutrition' && activeTab === 'diary'}
      <div class="flex shrink-0 justify-center px-4 pb-2">
        <div class="flex items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--bg-card)] px-1.5 py-0.5">
          <button
            type="button"
            class="grid h-6 w-6 place-items-center rounded-full text-base text-[var(--text-muted)] hover:bg-[var(--bg-card-2)]"
            onclick={() => salo.loadDiary(shiftIsoDate(salo.activeDate, -1))}
            aria-label="Previous day"
          >
            &lsaquo;
          </button>
          <div class="px-2 text-[13px] font-semibold whitespace-nowrap">
            {formatFriendlyDate(salo.activeDate)}
          </div>
          <button
            type="button"
            class="grid h-6 w-6 place-items-center rounded-full text-base text-[var(--text-muted)] hover:bg-[var(--bg-card-2)]"
            onclick={() => salo.loadDiary(shiftIsoDate(salo.activeDate, 1))}
            aria-label="Next day"
          >
            &rsaquo;
          </button>
        </div>
      </div>
    {/if}

    {#if !salo.online || salo.queuedCount > 0}
      <button
        type="button"
        onclick={() => salo.syncNow()}
        class="mx-4 mb-2 flex items-center justify-between rounded-xl border border-amber-500/35 bg-[var(--amber-soft)] px-3 py-1.5 text-xs font-semibold text-[var(--amber)]"
      >
        <span>
          {salo.online ? 'Pending sync' : 'Offline'} · {salo.queuedCount} change{salo.queuedCount === 1 ? '' : 's'} waiting
        </span>
        <span>Tap to sync</span>
      </button>
    {/if}

    <!-- MAIN CONTENT (WITH PULL-TO-REFRESH) -->
    <main
      bind:this={mainEl}
      ontouchstart={onTouchStart}
      ontouchmove={onTouchMove}
      ontouchend={onTouchEnd}
      ontouchcancel={onTouchEnd}
      class="flex-1 overflow-y-auto overscroll-y-contain px-4 pb-24 pt-1"
    >
      {#if pullDistance > 4 || salo.refreshing}
        <div
          class="flex items-center justify-center gap-2 overflow-hidden text-xs font-semibold text-[var(--text-muted)] transition-all duration-150"
          style="height: {salo.refreshing ? 42 : Math.round(pullDistance)}px;"
        >
          {#if salo.refreshing}
            <span class="inline-block h-3.5 w-3.5 animate-spin rounded-full border-2 border-[var(--accent)] border-t-transparent"></span>
            <span>Refreshing...</span>
          {:else if pullDistance >= PULL_THRESHOLD}
            <span class="text-[var(--accent)]">Release to refresh</span>
          {:else}
            <span>Pull to refresh</span>
          {/if}
        </div>
      {/if}

      {#if salo.appMode === 'nutrition'}
        {#if activeTab === 'diary'}
          <DiaryView
            onAddFood={openFoodPicker}
            onAddExercise={() => (exerciseModalOpen = true)}
          />
        {:else if activeTab === 'recipes'}
          <RecipesView />
        {:else if activeTab === 'progress'}
          <ProgressView />
        {:else}
          <ProfileView />
        {/if}
      {:else}
        {#if questTab === 'tasks'}
          <TasksView
            onAddQuest={(k) => openAddQuest(null, k)}
            onEditHabit={openEditHabit}
            onEditTask={openEditTask}
          />
        {:else if questTab === 'calendar'}
          <CalendarView
            onAddForDate={(d) => openAddQuest(d, 'todo')}
            onEditTask={openEditTask}
            onDateContextChange={(d) => (calendarZoomDate = d)}
          />
        {:else if questTab === 'hero'}
          <HeroStudioView />
        {:else}
          <ProfileView />
        {/if}
      {/if}
    </main>

    <!-- BOTTOM NAVIGATION -->
    <nav class="absolute bottom-0 left-0 right-0 z-20 grid h-16 grid-cols-[1fr_1fr_56px_1fr_1fr] items-center border-t border-[var(--border)] bg-[var(--bg-card)] px-1.5 pb-1">
      {#if salo.appMode === 'nutrition'}
        <button
          type="button"
          onclick={() => (activeTab = 'diary')}
          class="flex flex-col items-center gap-0.5 py-1.5 text-[10.5px] font-semibold {activeTab === 'diary'
            ? 'text-[var(--accent)]'
            : 'text-[var(--text-dim)]'}"
        >
          <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <rect x="4" y="4" width="16" height="16" rx="3" />
            <path d="M8 9h8M8 13h8M8 17h5" />
          </svg>
          <span>Diary</span>
        </button>

        <button
          type="button"
          onclick={() => (activeTab = 'recipes')}
          class="flex flex-col items-center gap-0.5 py-1.5 text-[10.5px] font-semibold {activeTab === 'recipes'
            ? 'text-[var(--accent)]'
            : 'text-[var(--text-dim)]'}"
        >
          <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M4 11h16M6 11v6a4 4 0 0 0 4 4h4a4 4 0 0 0 4-4v-6" />
            <path d="M9 6c0-1.5 1-2.5 1-3M14 6c0-1.5 1-2.5 1-3" />
          </svg>
          <span>Recipes</span>
        </button>

        <button
          type="button"
          onclick={() => openFoodPicker('lunch')}
          class="mx-auto grid h-11 w-11 place-items-center rounded-2xl text-2xl font-medium text-white shadow-lg"
          style="background: linear-gradient(135deg, var(--accent), #0ea5e9);"
          aria-label="Quick Add Food"
        >
          +
        </button>

        <button
          type="button"
          onclick={() => (activeTab = 'progress')}
          class="flex flex-col items-center gap-0.5 py-1.5 text-[10.5px] font-semibold {activeTab === 'progress'
            ? 'text-[var(--accent)]'
            : 'text-[var(--text-dim)]'}"
        >
          <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M3 17l6-6 4 4 8-8" />
            <path d="M17 7h4v4" />
          </svg>
          <span>Progress</span>
        </button>

        <button
          type="button"
          onclick={() => (activeTab = 'profile')}
          class="flex flex-col items-center gap-0.5 py-1.5 text-[10.5px] font-semibold {activeTab === 'profile'
            ? 'text-[var(--accent)]'
            : 'text-[var(--text-dim)]'}"
        >
          <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <circle cx="12" cy="8" r="4" />
            <path d="M5 20a7 7 0 0 1 14 0" />
          </svg>
          <span>Profile</span>
        </button>
      {:else}
        <button
          type="button"
          onclick={() => (questTab = 'tasks')}
          class="flex flex-col items-center gap-0.5 py-1.5 text-[10.5px] font-semibold {questTab === 'tasks'
            ? 'text-[var(--accent)]'
            : 'text-[var(--text-dim)]'}"
        >
          <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M9 11l3 3L22 4" />
            <path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11" />
          </svg>
          <span>Quests</span>
        </button>

        <button
          type="button"
          onclick={() => (questTab = 'calendar')}
          class="flex flex-col items-center gap-0.5 py-1.5 text-[10.5px] font-semibold {questTab === 'calendar'
            ? 'text-[var(--accent)]'
            : 'text-[var(--text-dim)]'}"
        >
          <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <rect x="3" y="4" width="18" height="18" rx="3" />
            <path d="M16 2v4M8 2v4M3 10h18" />
          </svg>
          <span>Calendar</span>
        </button>

        <button
          type="button"
          onclick={() => openAddQuest()}
          class="mx-auto grid h-11 w-11 place-items-center rounded-2xl text-2xl font-medium text-white shadow-lg"
          style="background: linear-gradient(135deg, var(--accent), #0ea5e9);"
          aria-label="Add Quest"
        >
          +
        </button>

        <button
          type="button"
          onclick={() => (questTab = 'hero')}
          class="flex flex-col items-center gap-0.5 py-1.5 text-[10.5px] font-semibold {questTab === 'hero'
            ? 'text-[var(--accent)]'
            : 'text-[var(--text-dim)]'}"
        >
          <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M14.5 17.5L3 6V3h3l11.5 11.5" />
            <path d="M13 19l6-6M16 16l4 4M19 21l2-2" />
          </svg>
          <span>Hero</span>
        </button>

        <button
          type="button"
          onclick={() => (questTab = 'profile')}
          class="flex flex-col items-center gap-0.5 py-1.5 text-[10.5px] font-semibold {questTab === 'profile'
            ? 'text-[var(--accent)]'
            : 'text-[var(--text-dim)]'}"
        >
          <svg class="h-5 w-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
            <circle cx="12" cy="8" r="4" />
            <path d="M5 20a7 7 0 0 1 14 0" />
          </svg>
          <span>Profile</span>
        </button>
      {/if}
    </nav>

    <FoodPickerModal
      open={foodModalOpen}
      initialMeal={foodModalMeal}
      onClose={() => (foodModalOpen = false)}
    />
    <ExerciseModal open={exerciseModalOpen} onClose={() => (exerciseModalOpen = false)} />
    <QuestEditorModal
      open={questModalOpen}
      initialDate={questModalDate}
      initialKind={questModalKind}
      editHabit={editingHabit}
      editTask={editingTask}
      onClose={() => {
        questModalOpen = false;
        editingHabit = null;
        editingTask = null;
      }}
    />
  {/if}

  {#if salo.toastMsg}
    <div
      class="pointer-events-none absolute bottom-20 left-1/2 z-50 -translate-x-1/2 whitespace-nowrap rounded-full bg-[var(--text)] px-3.5 py-2 text-xs font-bold text-[var(--bg-app)] shadow-lg"
    >
      {salo.toastMsg}
    </div>
  {/if}
</div>
