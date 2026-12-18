<script lang="ts">
  // Home's week: Monday to Sunday with today in amber and up to three dots a day (food logged,
  // water goal met, a quest done), from the calendar's month data. Swipe, or ArrowLeft and
  // ArrowRight on a day, to move between weeks; a week across two months reads both.
  import { tick } from 'svelte';
  import { questsApi } from '../../lib/api/quests';
  import { MONTH_SHORT } from '../../lib/calendar';
  import { dayDots, monthsFor, stripDayLabel, weekDays, type DayFigures } from '../../lib/home';
  import { liveRead } from '../../lib/stores/quests.svelte';
  import type { PlanMonthDay, PlanMonthResponse } from '../../lib/types/quests';
  import SectionHeading from '../ui/SectionHeading.svelte';

  let {
    today,
    waterGoalMl,
    todayFigures,
    onPick,
    onCalendar = null,
    onMonthDays,
  }: {
    today: string;
    waterGoalMl: number;
    /** This device's own figures for today, which may be ahead of the server's. */
    todayFigures: Partial<DayFigures>;
    onPick: (date: string) => void;
    /** Opens the month view; no Calendar button without it. */
    onCalendar?: (() => void) | null;
    /** Every day of the months read so far, for Home's "seen" marks. */
    onMonthDays: (days: readonly PlanMonthDay[]) => void;
  } = $props();

  const LETTERS = ['M', 'T', 'W', 'T', 'F', 'S', 'S'];
  const pad = (n: number) => String(n).padStart(2, '0');

  let offset = $state(0);
  const days = $derived(weekDays(today, offset));
  const months = $derived(monthsFor(days));

  const readMonth = (i: number) =>
    liveRead<PlanMonthResponse>(() => {
      const m = months[i];
      if (!m) return null;
      return {
        key: `cal_month_${m.year}-${pad(m.month)}`,
        fetch: () => questsApi.calendarMonth(m.year, m.month, today),
      };
    });
  const first = readMonth(0);
  const second = readMonth(1);

  $effect(() => {
    const all = [...(first.data?.days ?? []), ...(second.data?.days ?? [])];
    if (all.length > 0) onMonthDays(all);
  });

  const byDate = $derived.by(() => {
    const out: Record<string, DayFigures> = {};
    for (const read of [first, second]) {
      for (const d of read.data?.days ?? []) out[d.date] = d;
    }
    const t = out[today];
    if (t || Object.keys(todayFigures).length > 0) {
      out[today] = {
        food_entries: Math.max(t?.food_entries ?? 0, todayFigures.food_entries ?? 0),
        water_ml: todayFigures.water_ml ?? t?.water_ml ?? 0,
        todo_completed_count: Math.max(t?.todo_completed_count ?? 0, todayFigures.todo_completed_count ?? 0),
        daily_completed_count: Math.max(t?.daily_completed_count ?? 0, todayFigures.daily_completed_count ?? 0),
      };
    }
    return out;
  });

  const title = $derived.by(() => {
    if (offset === 0) return 'This week';
    const [a, b] = [days[0], days[6]];
    const label = (iso: string) => `${Number(iso.slice(8, 10))} ${MONTH_SHORT[Number(iso.slice(5, 7)) - 1]}`;
    return `${label(a)} – ${label(b)}`;
  });

  // The day buttons are keyed by date, so a new week makes new ones: focus moves to the same
  // weekday in it, and the arrow keys keep working.
  const dayEls: HTMLButtonElement[] = [];
  function onKey(e: KeyboardEvent, i: number) {
    if (e.key === 'ArrowLeft') offset -= 1;
    else if (e.key === 'ArrowRight') offset += 1;
    else return;
    e.preventDefault();
    void tick().then(() => dayEls[i]?.focus());
  }

  let startX: number | null = null;
  function onTouchStart(e: TouchEvent) {
    startX = e.touches[0]?.clientX ?? null;
  }
  function onTouchEnd(e: TouchEvent) {
    if (startX === null) return;
    const dx = (e.changedTouches[0]?.clientX ?? startX) - startX;
    startX = null;
    if (Math.abs(dx) < 48) return;
    offset += dx > 0 ? -1 : 1;
  }
</script>

{#snippet calendarLink()}
  <button type="button" class="text-btn" onclick={() => onCalendar?.()}>Calendar</button>
{/snippet}

<section class="week" aria-label="Week">
  <SectionHeading {title} action={onCalendar ? calendarLink : undefined} />
  <div
    class="salo-card strip"
    role="presentation"
    ontouchstart={onTouchStart}
    ontouchend={onTouchEnd}
  >
    {#each days as date, i (date)}
      {@const dots = dayDots(byDate[date], waterGoalMl)}
      <button
        type="button"
        class="day"
        class:today={date === today}
        aria-label={stripDayLabel(date, dots, date === today)}
        aria-current={date === today ? 'date' : undefined}
        onclick={() => onPick(date)}
        bind:this={dayEls[i]}
        onkeydown={(e) => onKey(e, i)}
      >
        <span class="letter" aria-hidden="true">{LETTERS[i]}</span>
        <span class="num tabular" aria-hidden="true">{Number(date.slice(8, 10))}</span>
        <span class="dots" aria-hidden="true">
          <span class="dot food" class:on={dots.food}></span>
          <span class="dot water" class:on={dots.water}></span>
          <span class="dot quest" class:on={dots.quest}></span>
        </span>
      </button>
    {/each}
  </div>
</section>

<style>
  .week {
    display: flex;
    flex-direction: column;
  }

  .strip {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: var(--s-1);
    padding: var(--s-2);
    touch-action: pan-y;
  }

  .day {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s-1);
    min-height: 64px;
    padding: var(--s-2) 0;
    border: 2px solid transparent;
    border-radius: var(--r-control);
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .day.today {
    border-color: var(--amber);
  }

  .letter {
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--muted);
  }

  .num {
    font-size: var(--t-md);
    font-weight: 800;
  }

  .today .num {
    color: var(--amber-ink);
  }

  .dots {
    display: flex;
    gap: var(--s-1);
    height: 6px;
  }

  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: transparent;
  }

  .dot.food.on {
    background: var(--sage);
  }

  .dot.water.on {
    background: var(--teal);
  }

  .dot.quest.on {
    background: var(--amber);
  }

  .text-btn {
    min-height: 44px;
    padding: 0 var(--s-2);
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
  .day:focus-visible,
  .text-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }
</style>
