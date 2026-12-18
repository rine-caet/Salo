<script lang="ts">
  // Home (spec 6.2): a greeting, the one next thing to do, the evening recap after 18:00, this
  // week, and a card per area in the person's own order. An area never used yet teaches instead
  // of showing zeros; once the app has seen data for it, `home_used` remembers that for good.
  import { untrack } from 'svelte';
  import { localDay, dayLabel } from '../../lib/calendar';
  import { currentDay } from '../../lib/currentDay.svelte';
  import { kcalLeftLabel } from '../../lib/diet';
  import { isHearthClaimed } from '../../lib/hero';
  import {
    availableCards,
    cardLabel,
    cardTeaches,
    greeting,
    HOME_CARD_META,
    isDayOne,
    mergeLayout,
    newlySeen,
    questsToday,
    recapState,
    upNext,
    type HomeCardId,
  } from '../../lib/home';
  import { minuteOfDay } from '../../lib/light';
  import { diet } from '../../lib/stores/diet.svelte';
  import { dietSub } from '../../lib/stores/dietSub.svelte';
  import { heroStore } from '../../lib/stores/hero.svelte';
  import { journalStore } from '../../lib/stores/journal.svelte';
  import { openJournal, openQuestSheet, planUi } from '../../lib/stores/planUi.svelte';
  import { quests } from '../../lib/stores/quests.svelte';
  import { water } from '../../lib/stores/water.svelte';
  import { weightStore } from '../../lib/stores/weight.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import { salo } from '../../lib/state.svelte';
  import type { PlanMonthDay } from '../../lib/types/quests';
  import type { WorkoutDayResponse } from '../../lib/types/workouts';
  import { formatWeight } from '../../lib/units';
  import { litres, waterProgressText } from '../../lib/water';
  import { changeOverDays, kgToDisplay } from '../../lib/weight';
  import RecapSheet from '../hero/RecapSheet.svelte';
  import HomeCard from './HomeCard.svelte';
  import WeekStrip from './WeekStrip.svelte';

  let {
    onOpenWater,
    onLogFood,
    onEditHome,
  }: {
    onOpenWater: () => void;
    onLogFood: () => void;
    onEditHome: () => void;
  } = $props();

  const today = $derived(currentDay.value);
  const fmt = (n: number) => Math.round(n).toLocaleString('en-US');

  // The clock, for the greeting and the 18:00 recap.
  let minute = $state(minuteOfDay(new Date()));
  $effect(() => {
    const t = setInterval(() => (minute = minuteOfDay(new Date())), 60_000);
    return () => clearInterval(t);
  });

  // --- Loading: each area's own store, as its tab loads it -----------------------------------
  const userId = $derived(salo.user?.id ?? null);
  $effect(() => {
    const id = userId;
    const day = today;
    if (id === null) return;
    untrack(() => {
      if (salo.activeDate !== day) void salo.loadDiary(day);
      void water.load(day);
      void weightStore.load();
      void journalStore.init().then(() => journalStore.load(day)).catch(() => {});
      if (!salo.nutritionOnly) {
        if (workouts.loadedUser !== id) void workouts.init();
        void heroStore.init().then(() => heroStore.loadRecap(day)).catch(() => {});
        heroStore.loadBoss().catch(() => {});
      }
    });
  });

  // Today's workout, without moving Train off the day it shows.
  let fetchedDay = $state<WorkoutDayResponse | null>(null);
  $effect(() => {
    const day = today;
    void salo.syncVersion;
    if (salo.nutritionOnly || userId === null) return;
    let live = true;
    untrack(() => workouts.dayFor(day))
      .then((d) => {
        if (live) fetchedDay = d;
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  });
  const workoutDay = $derived(
    workouts.date === today && workouts.day ? workouts.day : fetchedDay?.plan.date === today ? fetchedDay : null,
  );

  // --- Figures ---------------------------------------------------------------------------------
  const prefs = $derived(salo.preferences);
  const used = $derived(prefs.home_used ?? []);
  const dayOne = $derived(isDayOne(used));
  const imperial = $derived(salo.profile?.unit_system === 'imperial');

  const waterMl = $derived(water.totalFor(today));
  const todayQuests = $derived(questsToday(localDay(today, salo.tasks, salo.dailyCompletions)));
  const summary = $derived(salo.activeDate === today ? diet.summary : null);
  const eaten = $derived(summary?.food_kcal ?? 0);
  const target = $derived(summary?.effective_goal_kcal ?? 0);
  const latestKg = $derived(weightStore.latestKg);
  const weekChange = $derived(changeOverDays(weightStore.points, today, 7));
  const boss = $derived(heroStore.boss);
  const journalWritten = $derived(journalStore.hasEntry(today) === true);
  const recapClaimed = $derived(isHearthClaimed(heroStore.recaps[today], heroStore.pending[today]));
  const recap = $derived(salo.nutritionOnly ? 'hidden' : recapState(minute, recapClaimed));

  const layout = $derived(mergeLayout(prefs.home_layout ?? null, availableCards(salo.nutritionOnly)));
  const shown = $derived(layout.filter((c) => c.shown).map((c) => c.id));

  const next = $derived(
    upNext({
      dayOne,
      nutritionOnly: salo.nutritionOnly,
      workout:
        workoutDay && (workoutDay.status === 'scheduled' || workoutDay.status === 'in_progress')
          ? {
              routineName: workoutDay.plan.routine_name ?? 'Workout',
              exerciseCount: (workoutDay.session?.exercises ?? workoutDay.preview).length,
            }
          : null,
      questsDue: todayQuests.open,
      waterShown: shown.includes('water'),
      waterMl,
      waterGoalMl: prefs.water_goal_ml,
    }),
  );

  // --- Seen areas ------------------------------------------------------------------------------
  let monthDays = $state<readonly PlanMonthDay[]>([]);
  $effect(() => {
    const md = monthDays;
    const fresh = newlySeen(untrack(() => used), {
      food: (salo.activeDate === today && (salo.diary?.entries.length ?? 0) > 0) || md.some((d) => d.food_entries > 0),
      water: waterMl > 0 || md.some((d) => d.water_ml > 0),
      quests: salo.tasks.length > 0 || salo.habits.length > 0,
      training: workouts.routines.length > 0,
      weight: weightStore.points.length > 0,
      boss: (salo.heroProfile?.level ?? 1) > 1 || (salo.heroProfile?.xp ?? 0) > 0,
      journal: journalWritten || md.some((d) => d.has_journal),
    });
    if (fresh.length === 0) return;
    untrack(() => salo.savePreferences({ home_used: [...new Set([...used, ...fresh])] }));
  });

  // --- Actions ---------------------------------------------------------------------------------
  function addGlass() {
    const day = today;
    const id = water.add(prefs.glass_ml, day);
    salo.toast('Added a glass', { undo: () => water.remove(id, day) });
  }

  function openTrain() {
    void workouts.setDate(today);
    workouts.subTab = 'session';
    salo.setTab('workout');
  }

  function openRoutines() {
    workouts.subTab = 'routines';
    salo.setTab('workout');
  }

  function markQuestDone(id: string) {
    const day = localDay(today, salo.tasks, salo.dailyCompletions);
    const task = [...day.dailies, ...day.todos].find((t) => t.id === id);
    if (!task) return;
    const date = today;
    quests.toggleTask(task, date);
    salo.toast(`${task.title} done`, { undo: () => quests.toggleTask(task, date) });
  }

  function openWeight() {
    dietSub.openWeight();
    salo.setTab('diet');
  }

  function openQuests() {
    planUi.sub = 'quests';
    salo.setTab('plan');
  }

  function openDay(date: string) {
    if (salo.nutritionOnly) {
      void salo.loadDiary(date);
      dietSub.value = 'food';
      salo.setTab('diet');
      return;
    }
    planUi.selected = date;
    planUi.viewYear = Number(date.slice(0, 4));
    planUi.viewMonth = Number(date.slice(5, 7));
    planUi.zoom = 'day';
    planUi.sub = 'calendar';
    salo.setTab('plan');
  }

  function openCalendar() {
    planUi.zoom = 'month';
    planUi.sub = 'calendar';
    salo.setTab('plan');
  }

  let recapOpen = $state(false);

  // --- Cards -----------------------------------------------------------------------------------
  type CardView = {
    title: string;
    icon: 'water' | 'diet' | 'plan' | 'weight' | 'hero' | 'journal' | 'workout';
    tone: 'teal' | 'sage' | 'amber' | 'terra';
    value: string;
    sub: string;
    onOpen: () => void;
    teach: { line: string; action: string; onAction: () => void };
  };

  function weekChangeText(kg: number | null): string {
    if (kg === null) return 'No change to show yet';
    const v = kgToDisplay(Math.abs(kg), imperial).toFixed(1);
    const unit = imperial ? 'lb' : 'kg';
    if (Number(v) === 0) return 'Steady this week';
    return `${kg < 0 ? '−' : '+'}${v} ${unit} this week`;
  }

  const cards = $derived.by((): Record<HomeCardId, CardView> => ({
    water: {
      title: HOME_CARD_META.water.label,
      icon: HOME_CARD_META.water.icon,
      tone: 'teal',
      value: `${litres(waterMl)} / ${litres(prefs.water_goal_ml)} L`,
      sub: waterProgressText(waterMl, prefs.water_goal_ml, prefs.glass_ml),
      onOpen: onOpenWater,
      teach: { line: 'Count glasses towards a daily goal.', action: 'Add a glass', onAction: addGlass },
    },
    food: {
      title: HOME_CARD_META.food.label,
      icon: HOME_CARD_META.food.icon,
      tone: 'sage',
      value: summary ? kcalLeftLabel(eaten, target) : '—',
      sub: summary ? `${fmt(eaten)} of ${fmt(target)} kcal eaten` : '',
      onOpen: () => {
        dietSub.value = 'food';
        salo.setTab('diet');
      },
      teach: { line: 'Log meals and see what is left today.', action: 'Log a meal', onAction: onLogFood },
    },
    quests: {
      title: HOME_CARD_META.quests.label,
      icon: HOME_CARD_META.quests.icon,
      tone: 'amber',
      value: todayQuests.due === 0 ? 'Nothing due' : `${todayQuests.done} of ${todayQuests.due} done`,
      sub: todayQuests.open[0] ? `${todayQuests.open[0].title} is next` : '',
      onOpen: openQuests,
      teach: {
        line: 'Habits, dailies and to-dos.',
        action: 'Add a quest',
        onAction: () => openQuestSheet({ mode: 'new', kind: 'todo', date: null }),
      },
    },
    weight: {
      title: HOME_CARD_META.weight.label,
      icon: HOME_CARD_META.weight.icon,
      tone: 'sage',
      value: latestKg === null ? '—' : formatWeight(latestKg, imperial),
      sub: weekChangeText(weekChange),
      onOpen: openWeight,
      teach: { line: 'Weigh in now and then for a trend.', action: 'Weigh in', onAction: openWeight },
    },
    boss: {
      title: cardLabel('boss', used),
      icon: HOME_CARD_META.boss.icon,
      tone: 'terra',
      value: !boss ? '—' : boss.defeated_at ? 'Defeated' : `${fmt(boss.hp_remaining)} HP left`,
      sub: boss?.name ?? '',
      onOpen: () => salo.setTab('hero'),
      teach: {
        line: 'Grows as you log. Beat a weekly boss.',
        action: 'Meet your hero',
        onAction: () => salo.setTab('hero'),
      },
    },
    journal: {
      title: HOME_CARD_META.journal.label,
      icon: HOME_CARD_META.journal.icon,
      tone: 'amber',
      value: journalWritten ? 'Written' : 'Not yet',
      sub: journalWritten ? '' : 'One line about today',
      onOpen: () => openJournal(today),
      teach: {
        line: 'One line about today, whenever you like.',
        action: 'Write',
        onAction: () => openJournal(today),
      },
    },
    training: {
      title: HOME_CARD_META.training.label,
      icon: HOME_CARD_META.training.icon,
      tone: 'teal',
      value: workoutDay?.plan.kind === 'routine' ? (workoutDay.plan.routine_name ?? 'Workout') : 'Rest day',
      sub:
        workoutDay?.status === 'done'
          ? 'Done'
          : workoutDay?.plan.kind === 'routine'
            ? `${(workoutDay.session?.exercises ?? workoutDay.preview).length} exercises`
            : '',
      onOpen: openTrain,
      teach: { line: 'Pick a routine, log sessions.', action: 'Pick a routine', onAction: openRoutines },
    },
  }));
</script>

<header class="hello">
  <div class="words">
    <p class="greeting">{dayOne ? 'Welcome to Salo' : greeting(minute)}</p>
    <p class="date">{dayLabel(today)}</p>
  </div>
  {#if !dayOne && !salo.nutritionOnly && salo.heroProfile}
    <span class="level tabular">Lv. {salo.heroProfile.level}</span>
  {/if}
</header>

<section class="salo-card next" aria-label={next.kind === 'start' ? 'Start here' : 'Up next'}>
  {#if next.kind === 'done'}
    <p class="done">All done for today. Nice and easy.</p>
  {:else}
    <div class="next-words">
      <span class="cap">{next.kind === 'start' ? 'Start here' : 'Up next'}</span>
      {#if next.kind === 'start'}
        <span class="next-title">Log your first meal</span>
        <span class="next-sub">A few taps. The rest can wait.</span>
      {:else if next.kind === 'workout'}
        <span class="next-title">{next.routineName}</span>
        <span class="next-sub">{next.exerciseCount} {next.exerciseCount === 1 ? 'exercise' : 'exercises'}</span>
      {:else if next.kind === 'quest'}
        <span class="next-title">{next.title}</span>
        <span class="next-sub">Due today</span>
      {:else}
        <span class="next-title">Water</span>
        <span class="next-sub tabular">{litres(next.waterMl)} of {litres(next.waterGoalMl)} L</span>
      {/if}
    </div>
    {#if next.kind === 'start'}
      <button type="button" class="salo-btn-primary act" onclick={onLogFood}>Log food</button>
    {:else if next.kind === 'workout'}
      <button type="button" class="salo-btn-primary act" onclick={openTrain}>Start</button>
    {:else if next.kind === 'quest'}
      {@const id = next.id}
      <button type="button" class="salo-btn-primary act" onclick={() => markQuestDone(id)}>Done</button>
    {:else}
      <button type="button" class="salo-btn-primary act" onclick={addGlass}>+ Glass</button>
    {/if}
  {/if}
</section>

{#if recap !== 'hidden'}
  <button type="button" class="salo-card recap" onclick={() => (recapOpen = true)}>
    {#if recap === 'open'}
      <span class="next-title">Evening recap</span>
      <span class="next-sub">Look back on today and rest by the hearth</span>
    {:else}
      <span class="next-title">Recap done</span>
    {/if}
  </button>
{/if}

<WeekStrip
  {today}
  waterGoalMl={prefs.water_goal_ml}
  todayFigures={{ water_ml: waterMl, daily_completed_count: todayQuests.done }}
  onPick={openDay}
  onCalendar={salo.nutritionOnly ? null : openCalendar}
  onMonthDays={(d) => (monthDays = d)}
/>

<div class="cards">
  {#each shown as id (id)}
    {@const c = cards[id]}
    <HomeCard
      title={c.title}
      icon={c.icon}
      tone={c.tone}
      value={c.value}
      sub={c.sub}
      teach={cardTeaches(id, used) ? c.teach : null}
      quickAdd={id === 'water' ? { label: 'Add a glass', onClick: addGlass } : null}
      onOpen={c.onOpen}
    />
  {/each}
</div>

<div class="edit">
  <button type="button" class="text-btn" onclick={onEditHome}>Edit Home</button>
</div>

{#if !salo.nutritionOnly}
  <RecapSheet open={recapOpen} onClose={() => (recapOpen = false)} />
{/if}

<style>
  .hello {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--s-3);
    margin-bottom: var(--s-3);
  }

  .words {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .greeting {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 700;
    line-height: 1.2;
    color: var(--cream);
  }

  .date,
  .cap {
    margin: 0;
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--muted);
  }

  .level {
    flex-shrink: 0;
    padding: var(--s-1) var(--s-2);
    border: 1px solid var(--hair);
    border-radius: 999px;
    font-size: var(--t-xs);
    font-weight: 800;
    color: var(--amber-ink);
  }

  .next {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-3);
  }

  .next-words {
    display: flex;
    flex-direction: column;
    gap: var(--s-1);
    min-width: 0;
  }

  .next-title {
    font-family: var(--font-display);
    font-size: var(--t-lg);
    font-weight: 700;
    line-height: 1.2;
    color: var(--cream);
  }

  .next-sub {
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--muted);
  }

  .done {
    margin: 0;
    font-size: var(--t-sm);
    font-weight: 700;
    color: var(--muted);
  }

  .act {
    flex-shrink: 0;
  }

  .recap {
    display: flex;
    flex-direction: column;
    gap: var(--s-1);
    width: 100%;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .cards {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s-3);
  }

  .edit {
    display: flex;
    justify-content: center;
    margin-top: var(--s-3);
  }

  .text-btn {
    min-height: 44px;
    padding: 0 var(--s-3);
    border: none;
    border-radius: var(--r-control);
    background: transparent;
    color: var(--sage-ink);
    font: inherit;
    font-size: var(--t-sm);
    font-weight: 800;
    cursor: pointer;
  }

  /* Keyboard focus, as the bar and the gates show it. */
  .text-btn:focus-visible,
  .recap:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }
</style>
