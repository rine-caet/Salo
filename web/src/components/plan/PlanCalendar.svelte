<script lang="ts">
  // Plan › Calendar: Year ↔ Month ↔ Day. The month card and the year come from the server's
  // calendar reads (cached per key); while local changes are newer, a month's to-do counts and
  // the daily counts of the dates those changes touch come from local quests. Each zoom re-keys
  // the view, which enters with the cozy zoom.
  import { untrack } from 'svelte';
  import { questsApi } from '../../lib/api/quests';
  import {
    localMonth,
    mergeMonth,
    monthBase,
    monthLabel,
    pendingDays,
    preferLocal,
    type MonthBase,
  } from '../../lib/calendar';
  import { currentDay } from '../../lib/currentDay.svelte';
  import { getKvCache, saveKvCache } from '../../lib/offline';
  import { salo } from '../../lib/state.svelte';
  import { planUi, type CalZoom } from '../../lib/stores/planUi.svelte';
  import { liveRead } from '../../lib/stores/quests.svelte';
  import type { PlanMonthResponse, PlanYearResponse } from '../../lib/types/quests';
  import DateSwitcher from '../ui/DateSwitcher.svelte';
  import Icon from '../ui/Icon.svelte';
  import CalendarMonth from './CalendarMonth.svelte';
  import CalendarYear from './CalendarYear.svelte';
  import DayAgenda from './DayAgenda.svelte';
  import UndatedDrawer from './UndatedDrawer.svelte';

  let { onSwapWorkout }: { onSwapWorkout: (date: string) => void } = $props();

  // The local day, kept current: the tab can stay open overnight.
  const today = $derived(currentDay.value);
  const todayYear = $derived(Number(today.slice(0, 4)));
  const todayMonth = $derived(Number(today.slice(5, 7)));
  const RANK: Record<CalZoom, number> = { year: 0, month: 1, day: 2 };

  // The entering view's direction; none on first show.
  let dir = $state<'in' | 'out' | null>(null);

  const pad = (n: number) => String(n).padStart(2, '0');

  function zoomTo(next: CalZoom) {
    if (next === planUi.zoom) return;
    dir = RANK[next] > RANK[planUi.zoom] ? 'in' : 'out';
    planUi.zoom = next;
  }

  /** Shows a month, selecting today in the current month and the 1st otherwise. */
  function showMonth(year: number, month: number) {
    planUi.viewYear = year;
    planUi.viewMonth = month;
    planUi.selected =
      year === todayYear && month === todayMonth ? today : `${year}-${pad(month)}-01`;
  }

  function stepMonth(delta: number) {
    const index = planUi.viewYear * 12 + planUi.viewMonth - 1 + delta;
    showMonth(Math.floor(index / 12), (index % 12) + 1);
  }

  function goToday() {
    showMonth(todayYear, todayMonth);
    zoomTo('month');
  }

  function pickTile(iso: string) {
    if (iso === planUi.selected) zoomTo('day');
    else planUi.selected = iso;
  }

  /** The Day view's switcher: the month view follows the day. */
  function pickDay(iso: string) {
    planUi.selected = iso;
    planUi.viewYear = Number(iso.slice(0, 4));
    planUi.viewMonth = Number(iso.slice(5, 7));
  }

  const monthKey = $derived(`cal_month_${planUi.viewYear}-${pad(planUi.viewMonth)}`);
  const monthRead = liveRead<PlanMonthResponse>(() => {
    if (planUi.zoom !== 'month') return null;
    const [y, m, t] = [planUi.viewYear, planUi.viewMonth, today];
    return { key: `cal_month_${y}-${pad(m)}`, fetch: () => questsApi.calendarMonth(y, m, t) };
  });
  const monthLocal = $derived(
    preferLocal(
      salo.queuedCount,
      monthRead.key === monthKey ? monthRead.version : null,
      salo.questsVersion,
    ),
  );

  // Per month key, the local copy the server's counts last agreed with (see `pendingDays`).
  // Saved beside the month's cache, so an offline start still knows which dates changed.
  let bases = $state.raw<Record<string, MonthBase | null>>({});
  const baseKey = (key: string) => key.replace('cal_month_', 'cal_base_');

  $effect(() => {
    const key = monthKey;
    if (planUi.zoom !== 'month' || monthLocal || monthRead.key !== key || !monthRead.data) return;
    const base = monthBase(
      planUi.viewYear,
      planUi.viewMonth,
      salo.tasks,
      salo.dailyCompletions,
      today,
      monthRead.data.days,
    );
    bases = { ...untrack(() => bases), [key]: base };
    void saveKvCache(baseKey(key), base).catch(() => undefined);
  });

  $effect(() => {
    const key = monthKey;
    if (planUi.zoom !== 'month' || key in untrack(() => bases)) return;
    const live = salo.captureSession();
    void getKvCache<MonthBase>(baseKey(key))
      .then((saved) => {
        // A copy read for the last user is not this session's base.
        if (live() && !(key in bases)) bases = { ...bases, [key]: saved ?? null };
      })
      .catch(() => undefined);
  });

  const monthDays = $derived.by(() => {
    const server = monthRead.key === monthKey ? monthRead.data : null;
    const [y, m] = [planUi.viewYear, planUi.viewMonth];
    const mine = localMonth(y, m, salo.tasks, salo.dailyCompletions, today);
    const pending = pendingDays(bases[monthKey], y, m, salo.tasks, salo.dailyCompletions);
    return mergeMonth(server?.days ?? null, mine, monthLocal, pending);
  });

  const yearKey = $derived(`cal_year_${planUi.viewYear}`);
  const yearRead = liveRead<PlanYearResponse>(() => {
    if (planUi.zoom !== 'year') return null;
    const [y, t] = [planUi.viewYear, today];
    return { key: `cal_year_${y}`, fetch: () => questsApi.calendarYear(y, t) };
  });
  const yearDays = $derived.by((): PlanYearResponse['days'] => {
    if (planUi.zoom !== 'year') return [];
    const server = yearRead.key === yearKey ? yearRead.data : null;
    if (server) return server.days;
    // Offline with no cached copy: levels from local dailies, month by month.
    return Array.from({ length: 12 }, (_, i) =>
      localMonth(planUi.viewYear, i + 1, salo.tasks, salo.dailyCompletions, today),
    )
      .flat()
      .map((d) => ({ date: d.date, level: d.level, workout_status: null }));
  });

  const isThisMonth = $derived(planUi.viewYear === todayYear && planUi.viewMonth === todayMonth);
  const selectedMonth = $derived(
    monthLabel(Number(planUi.selected.slice(0, 4)), Number(planUi.selected.slice(5, 7))),
  );
</script>

{#key planUi.zoom}
  <div class="zoom" class:in={dir === 'in'} class:out={dir === 'out'}>
    {#if planUi.zoom === 'year'}
      <section class="salo-card year-card">
        <div class="bar">
          <div class="stepper">
            <button
              type="button"
              class="icon-btn"
              aria-label="Previous year"
              onclick={() => (planUi.viewYear -= 1)}
            >
              <Icon name="chevron-left" size={20} />
            </button>
            <h2 class="heading tabular">{planUi.viewYear}</h2>
            <button
              type="button"
              class="icon-btn"
              aria-label="Next year"
              onclick={() => (planUi.viewYear += 1)}
            >
              <Icon name="chevron-right" size={20} />
            </button>
          </div>
          <button type="button" class="salo-btn-secondary ghost" onclick={goToday}>Today</button>
        </div>
        <CalendarYear
          year={planUi.viewYear}
          days={yearDays}
          {today}
          onPickMonth={(m) => {
            showMonth(planUi.viewYear, m);
            zoomTo('month');
          }}
        />
      </section>
    {:else if planUi.zoom === 'day'}
      <div class="day-bar">
        <button type="button" class="salo-btn-secondary ghost back" onclick={() => zoomTo('month')}>
          <Icon name="chevron-left" size={16} />
          <span>{selectedMonth}</span>
        </button>
        <DateSwitcher date={planUi.selected} {today} onChange={pickDay} />
      </div>
      <div class="cols day-cols">
        <DayAgenda
          date={planUi.selected}
          zoomed={true}
          onZoom={() => zoomTo('month')}
          {onSwapWorkout}
        />
        <UndatedDrawer />
      </div>
    {:else}
      <div class="cols split">
        <section class="salo-card month-card">
          <div class="bar">
            <div class="stepper">
              <button
                type="button"
                class="icon-btn"
                aria-label="Previous month"
                onclick={() => stepMonth(-1)}
              >
                <Icon name="chevron-left" size={20} />
              </button>
              <button
                type="button"
                class="heading title-btn"
                aria-label="Show year"
                onclick={() => zoomTo('year')}
              >
                {monthLabel(planUi.viewYear, planUi.viewMonth)}
              </button>
              <button
                type="button"
                class="icon-btn"
                aria-label="Next month"
                onclick={() => stepMonth(1)}
              >
                <Icon name="chevron-right" size={20} />
              </button>
            </div>
            <div class="end">
              {#if !isThisMonth}
                <button type="button" class="salo-btn-secondary ghost" onclick={goToday}>
                  Today
                </button>
              {/if}
              <button
                type="button"
                class="icon-btn"
                aria-label="Open day"
                onclick={() => zoomTo('day')}
              >
                <Icon name="expand" size={20} />
              </button>
            </div>
          </div>
          <CalendarMonth
            year={planUi.viewYear}
            month={planUi.viewMonth}
            days={monthDays}
            selected={planUi.selected}
            {today}
            onPick={pickTile}
          />
        </section>
        <div class="cols">
          <DayAgenda
            date={planUi.selected}
            zoomed={false}
            onZoom={() => zoomTo('day')}
            {onSwapWorkout}
          />
          <UndatedDrawer />
        </div>
      </div>
    {/if}
  </div>
{/key}

<style>
  .zoom {
    transform-origin: 50% 30%;
  }

  .zoom.in {
    animation: zoom-in var(--ease-cozy) both;
  }

  .zoom.out {
    animation: zoom-out var(--ease-cozy) both;
  }

  @keyframes zoom-in {
    from {
      opacity: 0;
      transform: scale(0.94);
    }
  }

  @keyframes zoom-out {
    from {
      opacity: 0;
      transform: scale(1.06);
    }
  }

  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
  }

  .stepper,
  .end {
    display: flex;
    align-items: center;
    min-width: 0;
  }

  .end {
    flex-shrink: 0;
    gap: 4px;
  }

  .heading {
    margin: 0;
    font-family: var(--font-display);
    font-size: 17px;
    font-weight: 700;
    line-height: 1.3;
    color: var(--cream);
    white-space: nowrap;
  }

  .title-btn {
    min-height: 44px;
    padding: 0 4px;
    border: none;
    border-radius: 999px;
    background: transparent;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .title-btn:active {
    transform: scale(0.97);
  }

  .title-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .icon-btn {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 44px;
    height: 44px;
    padding: 0;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy);
  }

  .icon-btn:active {
    transform: scale(0.97);
    background: var(--raised);
  }

  .icon-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .ghost {
    min-height: 44px;
    padding: 0 12px;
    white-space: nowrap;
  }

  /* The year header keeps the card's padding; the month card's grid spans its full width. */
  .year-card .bar {
    margin: -4px -4px 12px;
  }

  .month-card {
    margin: 0;
    padding: 8px 0 12px;
  }

  .month-card .bar {
    margin-bottom: 4px;
    padding: 0 12px 0 4px;
  }

  .day-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 16px;
  }

  .back {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    gap: 2px;
    padding: 0 12px 0 8px;
  }

  /* Stacked on a phone; side by side from 900px: the month card or the day beside the rest. */
  .cols {
    display: flex;
    flex-direction: column;
    gap: 24px;
  }

  .cols.split {
    gap: 16px;
  }

  @media (min-width: 900px) {
    .cols.split,
    .day-cols {
      display: grid;
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      column-gap: 32px;
      align-items: start;
    }
  }
</style>
