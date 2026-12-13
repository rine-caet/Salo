<script lang="ts">
  import { computeLocalCalendarDay, computeLocalCalendarMonth } from '../lib/localRpg';
  import { salo } from '../lib/state.svelte';
  import type { TaskDto } from '../lib/types';
  import { todayIsoDate } from '../lib/units';

  let {
    onAddForDate,
    onEditTask,
    onDateContextChange,
  }: {
    onAddForDate: (isoDate: string) => void;
    onEditTask: (task: TaskDto) => void;
    onDateContextChange?: (isoDate: string | null) => void;
  } = $props();

  const MONTH_NAMES = [
    'January',
    'February',
    'March',
    'April',
    'May',
    'June',
    'July',
    'August',
    'September',
    'October',
    'November',
    'December',
  ];
  const MONTH_SHORT = [
    'Jan',
    'Feb',
    'Mar',
    'Apr',
    'May',
    'Jun',
    'Jul',
    'Aug',
    'Sep',
    'Oct',
    'Nov',
    'Dec',
  ];
  const WEEKDAYS_MON = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
  const WEEKDAY_FULL = [
    'Sunday',
    'Monday',
    'Tuesday',
    'Wednesday',
    'Thursday',
    'Friday',
    'Saturday',
  ];

  const todayIso = todayIsoDate();
  const [initYear, initMonth] = todayIso.split('-').map(Number);

  let level = $state<'year' | 'month' | 'day'>('month');
  let viewYear = $state(initYear);
  let viewMonth = $state(initMonth); // 1..=12
  let selectedDate = $state(todayIso);

  let showYearJump = $state(false);
  let yearJumpBase = $state(Math.floor(initYear / 12) * 12);
  let drawerOpen = $state(false);

  let zoomOrigin = $state('50% 40%');
  let zoomStartScale = $state(0.92);
  let zoomGen = $state(0);
  let stageEl = $state<HTMLElement | null>(null);

  function parseIso(iso: string): Date {
    const [y, m, d] = iso.split('-').map(Number);
    return new Date(y, (m || 1) - 1, d || 1);
  }

  function formatIso(dt: Date): string {
    const y = dt.getFullYear();
    const m = String(dt.getMonth() + 1).padStart(2, '0');
    const d = String(dt.getDate()).padStart(2, '0');
    return `${y}-${m}-${d}`;
  }

  $effect(() => {
    onDateContextChange?.(level === 'day' ? selectedDate : null);
    return () => {
      onDateContextChange?.(null);
    };
  });

  function computeOriginFromTarget(target: EventTarget | null): string {
    if (!(target instanceof HTMLElement) || !stageEl) return '50% 40%';
    const btn = target.closest('button') ?? target;
    const sRect = stageEl.getBoundingClientRect();
    const bRect = btn.getBoundingClientRect();
    const x = Math.round(bRect.left - sRect.left + bRect.width / 2);
    const y = Math.round(bRect.top - sRect.top + bRect.height / 2);
    return `${x}px ${y}px`;
  }

  function transitionTo(
    next: 'year' | 'month' | 'day',
    origin = '50% 40%',
    startScale = 0.88,
  ) {
    level = next;
    zoomOrigin = origin;
    zoomStartScale = startScale;
    zoomGen += 1;
  }

  function openDayZoom(iso: string, e: MouseEvent) {
    const origin = computeOriginFromTarget(e.currentTarget);
    selectedDate = iso;
    transitionTo('day', origin, 0.36);
  }

  function zoomOutToYear() {
    showYearJump = false;
    transitionTo('year', '50% 14%', 0.84);
  }

  function zoomBackToMonth() {
    transitionTo('month', '50% 35%', 1.12);
  }

  function pickMonthFromYear(m: number, e: MouseEvent) {
    const origin = computeOriginFromTarget(e.currentTarget);
    viewMonth = m;
    if (viewYear === todayY && m === todayM) {
      selectedDate = currentToday;
    } else {
      selectedDate = `${viewYear}-${String(m).padStart(2, '0')}-01`;
    }
    transitionTo('month', origin, 0.42);
  }

  function stepMonth(delta: number) {
    let m = viewMonth + delta;
    let y = viewYear;
    if (m < 1) {
      m = 12;
      y -= 1;
    } else if (m > 12) {
      m = 1;
      y += 1;
    }
    viewYear = y;
    viewMonth = m;
    if (y === todayY && m === todayM) {
      selectedDate = currentToday;
    } else {
      selectedDate = `${y}-${String(m).padStart(2, '0')}-01`;
    }
  }

  function stepYear(delta: number) {
    if (showYearJump) {
      yearJumpBase += delta * 12;
    } else {
      viewYear += delta;
    }
  }

  function stepDay(delta: number) {
    const dt = parseIso(selectedDate);
    dt.setDate(dt.getDate() + delta);
    selectedDate = formatIso(dt);
    viewYear = dt.getFullYear();
    viewMonth = dt.getMonth() + 1;
  }

  function goToday() {
    const nowIso = todayIsoDate();
    const [y, m] = nowIso.split('-').map(Number);
    viewYear = y;
    viewMonth = m;
    selectedDate = nowIso;
    if (level === 'year') {
      transitionTo('month', '50% 40%', 0.48);
    }
  }

  function toggleYearJump() {
    showYearJump = !showYearJump;
    if (showYearJump) {
      yearJumpBase = Math.floor(viewYear / 12) * 12;
    }
  }

  function pickYear(y: number) {
    viewYear = y;
    showYearJump = false;
  }

  function scheduleUndatedToToday(taskId: string) {
    const today = todayIsoDate();
    salo.updateTaskLocal(taskId, { due_date: today });
    salo.toast('Scheduled for Today');
  }

  const currentToday = $derived(todayIsoDate());
  const [todayY, todayM] = $derived(currentToday.split('-').map(Number));

  // Pure local-first calculation (0 ms transitions, works completely offline)
  const activeMonthData = $derived(
    computeLocalCalendarMonth(viewYear, viewMonth, salo.tasks, salo.dailyCompletions),
  );
  const yearSummaries = $derived(
    level === 'year'
      ? Array.from({ length: 12 }, (_, idx) =>
          computeLocalCalendarMonth(viewYear, idx + 1, salo.tasks, salo.dailyCompletions),
        )
      : [],
  );
  const dayDetail = $derived(
    level === 'day' || level === 'month'
      ? computeLocalCalendarDay(selectedDate, salo.tasks, salo.dailyCompletions)
      : null,
  );

  const leadingEmptyCount = $derived(
    (new Date(viewYear, viewMonth - 1, 1).getDay() + 6) % 7,
  );

  const isCurrentMonth = $derived(viewYear === todayY && viewMonth === todayM);
  const isCurrentYear = $derived(viewYear === todayY);

  const selectedDateObj = $derived(parseIso(selectedDate));
  const dayBackLabel = $derived(
    `${MONTH_SHORT[selectedDateObj.getMonth()]} ${selectedDateObj.getFullYear()}`,
  );
  const dayFullTitle = $derived(
    `${WEEKDAY_FULL[selectedDateObj.getDay()]}, ${MONTH_SHORT[selectedDateObj.getMonth()]} ${selectedDateObj.getDate()}`,
  );

  let swipeStart: { x: number; y: number } | null = null;
  function handlePointerDown(e: PointerEvent) {
    const target = e.target as HTMLElement | null;
    if (target?.closest('input, textarea, select')) return;
    swipeStart = { x: e.clientX, y: e.clientY };
  }
  function handlePointerUp(e: PointerEvent) {
    if (!swipeStart) return;
    const dx = e.clientX - swipeStart.x;
    const dy = e.clientY - swipeStart.y;
    swipeStart = null;
    if (Math.abs(dx) > 56 && Math.abs(dx) > Math.abs(dy) * 1.4) {
      const dir = dx < 0 ? 1 : -1;
      if (level === 'month') stepMonth(dir);
      else if (level === 'year') stepYear(dir);
      else stepDay(dir);
    }
  }

  function handleWindowKeydown(e: KeyboardEvent) {
    const activeEl = document.activeElement;
    if (
      activeEl &&
      (activeEl.tagName === 'INPUT' ||
        activeEl.tagName === 'TEXTAREA' ||
        activeEl.tagName === 'SELECT')
    ) {
      return;
    }
    if (document.querySelector('[role="dialog"]')) return;
    if (e.key === 'ArrowLeft') {
      if (level === 'month') stepMonth(-1);
      else if (level === 'year') stepYear(-1);
      else stepDay(-1);
    } else if (e.key === 'ArrowRight') {
      if (level === 'month') stepMonth(1);
      else if (level === 'year') stepYear(1);
      else stepDay(1);
    } else if (e.key === 'Escape' && level === 'day') {
      zoomBackToMonth();
    }
  }

  $effect(() => {
    const el = stageEl;
    if (!el) return;
    el.addEventListener('pointerdown', handlePointerDown);
    el.addEventListener('pointerup', handlePointerUp);
    return () => {
      el.removeEventListener('pointerdown', handlePointerDown);
      el.removeEventListener('pointerup', handlePointerUp);
    };
  });
</script>

<svelte:window onkeydown={handleWindowKeydown} />

<div bind:this={stageEl} class="touch-pan-y">
  {#key `${level}-${zoomGen}`}
    <div
      class="cal-zoom-panel"
      style="--zoom-origin: {zoomOrigin}; --zoom-start: {zoomStartScale};"
    >
      {#if level === 'year'}
        <!-- LEVEL 1: YEAR VIEW & 12-YEAR JUMP GRID -->
        <div class="mb-3 flex items-center justify-between gap-2">
          <div class="flex items-center gap-1.5">
            <button
              type="button"
              onclick={() => stepYear(-1)}
              aria-label="Previous year"
              class="grid h-8 w-8 place-items-center rounded-xl border border-[var(--border)] bg-[var(--bg-card)] text-lg text-[var(--text)]"
            >
              &lsaquo;
            </button>
            <button
              type="button"
              onclick={toggleYearJump}
              class="flex items-center gap-1.5 rounded-xl px-2.5 py-1 text-base font-bold hover:bg-[var(--bg-card)]"
            >
              <span>{showYearJump ? `${yearJumpBase}–${yearJumpBase + 11}` : viewYear}</span>
              <span class="text-xs text-[var(--accent)]">{showYearJump ? '▴' : '▾'}</span>
            </button>
            <button
              type="button"
              onclick={() => stepYear(1)}
              aria-label="Next year"
              class="grid h-8 w-8 place-items-center rounded-xl border border-[var(--border)] bg-[var(--bg-card)] text-lg text-[var(--text)]"
            >
              &rsaquo;
            </button>
          </div>

          <div class="flex items-center gap-1.5">
            {#if !isCurrentYear}
              <button
                type="button"
                onclick={goToday}
                class="rounded-full border border-[var(--accent)] bg-[var(--accent-soft)] px-2.5 py-1 text-xs font-semibold text-[var(--accent)]"
              >
                Today
              </button>
            {/if}
            <button
              type="button"
              onclick={zoomBackToMonth}
              class="rounded-full border border-[var(--border)] bg-[var(--bg-card)] px-3 py-1 text-xs font-semibold text-[var(--text)]"
            >
              Month View
            </button>
          </div>
        </div>

        {#if showYearJump}
          <p class="mb-2.5 text-xs text-[var(--text-muted)]">
            Jump directly to a year ({yearJumpBase}–{yearJumpBase + 11})
          </p>
          <div class="grid grid-cols-3 gap-2.5">
            {#each Array.from({ length: 12 }, (_, idx) => yearJumpBase + idx) as y}
              <button
                type="button"
                onclick={() => pickYear(y)}
                class="rounded-2xl border py-4 text-sm font-bold transition {y === viewYear
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg-card)] text-[var(--text)] hover:border-[var(--accent)]'}"
              >
                {y}
              </button>
            {/each}
          </div>
        {:else}
          <div class="grid grid-cols-3 gap-2.5">
            {#each MONTH_SHORT as mName, mIdx}
              {@const mNum = mIdx + 1}
              {@const mSummary = yearSummaries[mIdx]}
              {@const totalDueTodos = (mSummary?.days ?? []).reduce(
                (acc, d) => acc + d.todo_due_count,
                0,
              )}
              {@const monthColors = Array.from(
                new Set((mSummary?.days ?? []).flatMap((d) => d.tag_colors)),
              ).slice(0, 4)}
              {@const isCur = viewYear === todayY && mNum === todayM}
              <button
                type="button"
                onclick={(e) => pickMonthFromYear(mNum, e)}
                class="flex min-h-[88px] flex-col items-start justify-between rounded-2xl border p-2.5 text-left transition active:scale-95 {isCur
                  ? 'border-[var(--accent)] bg-[var(--bg-card)] shadow-[inset_0_0_0_1px_var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg-card)] hover:border-[var(--accent)]'}"
              >
                <div>
                  <div class="text-sm font-bold {isCur ? 'text-[var(--accent)]' : ''}">
                    {mName}
                  </div>
                  <div class="mt-0.5 text-[11px] text-[var(--text-muted)]">
                    {totalDueTodos > 0
                      ? `${totalDueTodos} to-do${totalDueTodos === 1 ? '' : 's'}`
                      : 'Dailies only'}
                  </div>
                </div>
                <div class="flex gap-1">
                  {#each monthColors as color}
                    <span class="h-1.5 w-1.5 rounded-full" style="background: {color};"></span>
                  {/each}
                </div>
              </button>
            {/each}
          </div>
        {/if}
      {:else if level === 'month'}
        <!-- LEVEL 2: MONDAY-SUNDAY MONTH GRID -->
        <div class="mb-3 flex items-center justify-between gap-2">
          <div class="flex items-center gap-1.5">
            <button
              type="button"
              onclick={() => stepMonth(-1)}
              aria-label="Previous month"
              class="grid h-8 w-8 place-items-center rounded-xl border border-[var(--border)] bg-[var(--bg-card)] text-lg text-[var(--text)]"
            >
              &lsaquo;
            </button>
            <button
              type="button"
              onclick={zoomOutToYear}
              class="flex items-center gap-1.5 rounded-xl px-2.5 py-1 text-base font-bold hover:bg-[var(--bg-card)]"
            >
              <span>{MONTH_NAMES[viewMonth - 1]} {viewYear}</span>
              <span class="text-xs text-[var(--accent)]">▾</span>
            </button>
            <button
              type="button"
              onclick={() => stepMonth(1)}
              aria-label="Next month"
              class="grid h-8 w-8 place-items-center rounded-xl border border-[var(--border)] bg-[var(--bg-card)] text-lg text-[var(--text)]"
            >
              &rsaquo;
            </button>
          </div>

          <div class="flex items-center gap-1.5">
            {#if !isCurrentMonth}
              <button
                type="button"
                onclick={goToday}
                class="rounded-full border border-[var(--accent)] bg-[var(--accent-soft)] px-2.5 py-1 text-xs font-semibold text-[var(--accent)]"
              >
                Today
              </button>
            {/if}
          </div>
        </div>

        <div class="mb-1.5 grid grid-cols-7 gap-1.5 text-center">
          {#each WEEKDAYS_MON as wd}
            <div class="py-1 text-[10.5px] font-bold tracking-wider text-[var(--text-dim)] uppercase">
              {wd}
            </div>
          {/each}
        </div>

        <div class="grid grid-cols-7 gap-1.5">
          {#each Array.from({ length: leadingEmptyCount }) as _}
            <div aria-hidden="true"></div>
          {/each}

          {#each activeMonthData.days as s, idx (s.date)}
            {@const dayNum = idx + 1}
            {@const isToday = s.date === currentToday}
            {@const isSelected = s.date === selectedDate}
            {@const isFuture = s.date > currentToday}
            {@const incompleteCount = isFuture
              ? s.todo_due_count
              : s.todo_due_count + (s.daily_due_count - s.daily_completed_count)}
            {@const totalItems = isFuture
              ? s.todo_due_count + s.todo_completed_count
              : s.todo_due_count + s.todo_completed_count + s.daily_due_count}
            {@const allDone = totalItems > 0 && incompleteCount === 0}
            {@const hasUrgent = s.urgent_or_important_count > 0}

            <button
              type="button"
              onclick={() => (selectedDate = s.date)}
              ondblclick={(e) => openDayZoom(s.date, e)}
              class="relative flex aspect-[0.9] flex-col items-center justify-between rounded-xl border px-1 py-1.5 transition active:scale-95 {isSelected
                ? 'border-[var(--accent)] ring-1 ring-[var(--accent)]'
                : isToday
                  ? 'border-[var(--accent)]/60'
                  : allDone
                    ? 'border-[var(--green)]/40'
                    : 'border-[var(--border)]'} {allDone
                ? 'bg-[var(--green-soft)]'
                : isSelected
                  ? 'bg-[var(--accent-soft)]/50'
                  : 'bg-[var(--bg-card)] hover:border-[var(--accent)]'}"
            >
              {#if hasUrgent}
                <span
                  class="absolute top-1 right-1 h-1.5 w-1.5 rounded-full bg-[var(--rose)] shadow-[0_0_6px_var(--rose)]"
                  title="Urgent / Important due"
                ></span>
              {:else if allDone}
                <span class="absolute top-0.5 right-1 text-[9px] font-extrabold text-[var(--green)]">
                  ✓
                </span>
              {/if}

              <span class="text-xs font-bold {isToday || isSelected ? 'text-[var(--accent)]' : ''}">
                {dayNum}
              </span>

              <div class="flex min-h-[7px] flex-wrap items-center justify-center gap-0.5">
                {#each s.tag_colors as c}
                  <span class="h-1.5 w-1.5 rounded-full" style="background: {c};"></span>
                {/each}
              </div>

              <span class="text-[9.5px] font-semibold leading-none text-[var(--text-muted)]">
                {#if incompleteCount > 0}
                  {incompleteCount} left
                {:else if allDone}
                  done
                {/if}
              </span>
            </button>
          {/each}
        </div>

        <div class="my-2.5 flex flex-wrap items-center justify-between gap-x-3 gap-y-1 px-0.5 text-[11px] text-[var(--text-dim)]">
          <span class="inline-flex items-center gap-1.5">
            <span class="h-1.5 w-1.5 rounded-full bg-[var(--rose)]"></span> Urgent / Important
          </span>
          <span class="inline-flex items-center gap-1">
            <span class="text-[10px] font-extrabold text-[var(--green)]">✓</span> All due done
          </span>
          <span class="inline-flex items-center gap-1.5">
            <span class="inline-flex gap-0.5">
              <span class="h-1.5 w-1.5 rounded-full bg-[#38bdf8]"></span>
              <span class="h-1.5 w-1.5 rounded-full bg-[#22c55e]"></span>
            </span>
            Task tags
          </span>
        </div>

        <!-- SELECTED DAY INLINE AGENDA PANEL -->
        {@const selTodos = dayDetail?.todos_due ?? []}
        {@const selDailies = dayDetail?.dailies_due ?? []}
        <div class="mb-3 rounded-2xl border border-[var(--border)] bg-[var(--bg-card)] p-3">
          <div class="mb-2 flex items-center justify-between gap-2">
            <div class="min-w-0">
              <div class="truncate text-xs font-extrabold">
                {dayFullTitle}{selectedDate === currentToday ? ' · Today' : ''}
              </div>
              <div class="text-[11px] text-[var(--text-muted)]">
                {selTodos.length} To-Do{selTodos.length === 1 ? '' : 's'} · {selDailies.length} Daily{selDailies.length === 1 ? '' : 's'}
              </div>
            </div>
            <div class="flex shrink-0 items-center gap-1.5">
              <button
                type="button"
                onclick={() => onAddForDate(selectedDate)}
                class="rounded-full border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-1 text-[11px] font-semibold text-[var(--accent)] hover:border-[var(--accent)]"
              >
                + Add
              </button>
              <button
                type="button"
                onclick={(e) => openDayZoom(selectedDate, e)}
                class="rounded-full border border-[var(--accent)]/40 bg-[var(--accent-soft)] px-2.5 py-1 text-[11px] font-bold text-[var(--accent)]"
              >
                Day View &rarr;
              </button>
            </div>
          </div>

          {#if selTodos.length === 0 && selDailies.length === 0}
            <div class="rounded-xl border border-dashed border-[var(--border)] bg-[var(--bg-input)]/60 px-3 py-2.5 text-center text-xs text-[var(--text-dim)]">
              No quests scheduled for this date.
            </div>
          {:else}
            <div class="space-y-1.5">
              {#each selTodos as todo (todo.id)}
                <div class="flex items-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-2 {todo.completed ? 'opacity-60' : ''}">
                  <button
                    type="button"
                    onclick={() => salo.toggleTaskLocal(todo, selectedDate)}
                    aria-label={`Toggle ${todo.title}`}
                    class="grid h-4.5 w-4.5 shrink-0 place-items-center rounded border text-[10px] font-extrabold {todo.completed
                      ? 'border-[var(--green)] bg-[var(--green)] text-white'
                      : 'border-[var(--border)] bg-[var(--bg-card)] text-transparent'}"
                  >
                    ✓
                  </button>
                  <button
                    type="button"
                    onclick={() => onEditTask(todo)}
                    class="min-w-0 flex-1 truncate text-left text-xs font-semibold {todo.completed ? 'line-through text-[var(--text-muted)]' : ''}"
                  >
                    {todo.title}
                  </button>
                  <span class="shrink-0 rounded-full bg-[var(--bg-card)] px-1.5 py-0.5 text-[9.5px] font-semibold text-[var(--text-dim)]">
                    To-Do
                  </span>
                </div>
              {/each}
              {#each selDailies as daily (daily.id)}
                <div class="flex items-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg-input)] px-2.5 py-2 {daily.completed_on_date ? 'opacity-60' : ''}">
                  <button
                    type="button"
                    onclick={() => salo.toggleTaskLocal(daily, selectedDate)}
                    aria-label={`Toggle ${daily.title}`}
                    class="grid h-4.5 w-4.5 shrink-0 place-items-center rounded border text-[10px] font-extrabold {daily.completed_on_date
                      ? 'border-[var(--green)] bg-[var(--green)] text-white'
                      : 'border-[var(--border)] bg-[var(--bg-card)] text-transparent'}"
                  >
                    ✓
                  </button>
                  <button
                    type="button"
                    onclick={() => onEditTask(daily)}
                    class="min-w-0 flex-1 truncate text-left text-xs font-semibold {daily.completed_on_date ? 'line-through text-[var(--text-muted)]' : ''}"
                  >
                    {daily.title}
                  </button>
                  <span class="shrink-0 rounded-full bg-[var(--bg-card)] px-1.5 py-0.5 text-[9.5px] font-semibold text-[var(--text-dim)]">
                    Daily
                  </span>
                </div>
              {/each}
            </div>
          {/if}
        </div>

        {#if activeMonthData.undated_todos.length > 0}
          <div class="overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--bg-card)]">
            <button
              type="button"
              onclick={() => (drawerOpen = !drawerOpen)}
              class="flex w-full items-center justify-between px-3.5 py-3 text-left text-xs font-bold hover:bg-[var(--bg-card-2)]"
            >
              <span>No-deadline To-Dos ({activeMonthData.undated_todos.length})</span>
              <span class="text-[var(--accent)]">{drawerOpen ? '▾' : '▸'}</span>
            </button>
            {#if drawerOpen}
              <div class="space-y-2 border-t border-[var(--border)] p-3">
                {#each activeMonthData.undated_todos as todo (todo.id)}
                  <div class="flex items-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg-input)] p-2.5">
                    <button
                      type="button"
                      onclick={() => salo.toggleTaskLocal(todo, currentToday)}
                      aria-label={`Complete ${todo.title}`}
                      class="grid h-5 w-5 shrink-0 place-items-center rounded-md border-2 border-[var(--border)] bg-[var(--bg-card)] text-[10px] text-transparent"
                    >
                      ✓
                    </button>
                    <button
                      type="button"
                      onclick={() => onEditTask(todo)}
                      class="min-w-0 flex-1 text-left"
                      aria-label={`Edit ${todo.title}`}
                    >
                      <div class="truncate text-xs font-semibold">{todo.title}</div>
                      {#if todo.tags.length > 0}
                        <div class="mt-1 flex flex-wrap gap-1">
                          {#each todo.tags as tag}
                            <span
                              class="rounded-full px-1.5 py-0.5 text-[10px] font-semibold"
                              style="background: {tag.color_hex}22; color: {tag.color_hex};"
                            >
                              #{tag.name}
                            </span>
                          {/each}
                        </div>
                      {/if}
                    </button>
                    <button
                      type="button"
                      onclick={() => scheduleUndatedToToday(todo.id)}
                      class="shrink-0 rounded-lg border border-[var(--border)] bg-[var(--bg-card)] px-2 py-1 text-[11px] font-semibold text-[var(--accent)]"
                    >
                      &rarr; Today
                    </button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      {:else}
        <!-- LEVEL 3: ZOOMED DAY DETAIL -->
        <div class="mb-3 flex items-center justify-between gap-2">
          <button
            type="button"
            onclick={zoomBackToMonth}
            class="rounded-full border border-[var(--border)] bg-[var(--bg-card)] px-3 py-1.5 text-xs font-bold hover:border-[var(--accent)] hover:text-[var(--accent)]"
          >
            &larr; {dayBackLabel}
          </button>

          <div class="flex items-center gap-1.5">
            {#if selectedDate !== currentToday}
              <button
                type="button"
                onclick={goToday}
                class="rounded-full border border-[var(--accent)] bg-[var(--accent-soft)] px-2.5 py-1 text-xs font-semibold text-[var(--accent)]"
              >
                Today
              </button>
            {/if}
            <button
              type="button"
              onclick={() => stepDay(-1)}
              aria-label="Previous day"
              class="grid h-8 w-8 place-items-center rounded-xl border border-[var(--border)] bg-[var(--bg-card)] text-lg"
            >
              &lsaquo;
            </button>
            <button
              type="button"
              onclick={() => stepDay(1)}
              aria-label="Next day"
              class="grid h-8 w-8 place-items-center rounded-xl border border-[var(--border)] bg-[var(--bg-card)] text-lg"
            >
              &rsaquo;
            </button>
          </div>
        </div>

        {@const todosDue = dayDetail?.todos_due ?? []}
        {@const dailiesDue = dayDetail?.dailies_due ?? []}
        {@const remainingOnDay =
          todosDue.filter((t) => !t.completed).length +
          dailiesDue.filter((d) => !d.completed_on_date).length}

        <div class="salo-card mb-3">
          <h2 class="text-lg font-extrabold tracking-tight">
            {dayFullTitle}{selectedDate === currentToday ? ' · Today' : ''}
          </h2>
          <p class="mt-0.5 text-xs text-[var(--text-muted)]">
            {todosDue.length} To-Do(s) · {dailiesDue.length} Daily(s) · {remainingOnDay} remaining
          </p>

          {#if selectedDate === currentToday && salo.upcomingReminders.length > 0}
            <div class="mt-2.5 rounded-xl border border-[var(--rose)]/35 bg-[var(--rose-soft)] px-3 py-2 text-xs font-semibold text-[var(--rose)]">
              {salo.upcomingReminders.length} urgent/important task(s) due within 7 days
            </div>
          {/if}
        </div>

        <!-- TO-DOS DUE ON DAY -->
        <div class="mb-2 flex items-center justify-between px-1 text-[11px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
          <span>To-Dos Due</span>
          <span>{todosDue.filter((t) => t.completed).length}/{todosDue.length}</span>
        </div>
        {#if todosDue.length === 0}
          <div class="mb-3 rounded-2xl border border-dashed border-[var(--border)] bg-[var(--bg-card)] p-4 text-center text-xs text-[var(--text-dim)]">
            No deadline To-Dos on this date.
          </div>
        {:else}
          <div class="mb-3 space-y-2">
            {#each todosDue as todo (todo.id)}
              <div class="salo-card mb-0 flex items-start gap-2.5 p-3 {todo.completed ? 'opacity-65' : ''}">
                <button
                  type="button"
                  onclick={() => salo.toggleTaskLocal(todo, selectedDate)}
                  aria-label={`Toggle ${todo.title}`}
                  class="mt-0.5 grid h-5.5 w-5.5 shrink-0 place-items-center rounded-md border-2 text-xs font-extrabold {todo.completed
                    ? 'border-[var(--green)] bg-[var(--green)] text-white'
                    : 'border-[var(--border)] bg-[var(--bg-input)] text-transparent'}"
                >
                  ✓
                </button>
                <button
                  type="button"
                  onclick={() => onEditTask(todo)}
                  class="min-w-0 flex-1 text-left"
                  aria-label={`Edit ${todo.title}`}
                >
                  <div class="text-sm font-semibold {todo.completed ? 'line-through text-[var(--text-muted)]' : ''}">
                    {todo.title}
                  </div>
                  {#if todo.notes}
                    <div class="text-xs text-[var(--text-dim)]">{todo.notes}</div>
                  {/if}
                  <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                    {#each todo.tags as tag}
                      <span
                        class="rounded-full border px-2 py-0.5 text-[10.5px] font-semibold"
                        style="border-color: {tag.color_hex}44; background: {tag.color_hex}1a; color: {tag.color_hex};"
                      >
                        #{tag.name}
                      </span>
                    {/each}
                    {#if !todo.completed}
                      <span class="ml-auto text-[11px] font-bold text-[var(--accent)]">+20 XP</span>
                    {/if}
                  </div>
                </button>
              </div>
            {/each}
          </div>
        {/if}

        <!-- SCHEDULED DAILIES ON DAY -->
        <div class="mb-2 flex items-center justify-between px-1 text-[11px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
          <span>Scheduled Dailies</span>
          <span>{dailiesDue.filter((d) => d.completed_on_date).length}/{dailiesDue.length}</span>
        </div>
        {#if dailiesDue.length === 0}
          <div class="mb-3 rounded-2xl border border-dashed border-[var(--border)] bg-[var(--bg-card)] p-4 text-center text-xs text-[var(--text-dim)]">
            No dailies scheduled for this weekday.
          </div>
        {:else}
          <div class="mb-3 space-y-2">
            {#each dailiesDue as daily (daily.id)}
              <div class="salo-card mb-0 flex items-start gap-2.5 p-3 {daily.completed_on_date ? 'opacity-65' : ''}">
                <button
                  type="button"
                  onclick={() => salo.toggleTaskLocal(daily, selectedDate)}
                  aria-label={`Toggle ${daily.title}`}
                  class="mt-0.5 grid h-5.5 w-5.5 shrink-0 place-items-center rounded-md border-2 text-xs font-extrabold {daily.completed_on_date
                    ? 'border-[var(--green)] bg-[var(--green)] text-white'
                    : 'border-[var(--border)] bg-[var(--bg-input)] text-transparent'}"
                >
                  ✓
                </button>
                <button
                  type="button"
                  onclick={() => onEditTask(daily)}
                  class="min-w-0 flex-1 text-left"
                  aria-label={`Edit ${daily.title}`}
                >
                  <div class="text-sm font-semibold {daily.completed_on_date ? 'line-through text-[var(--text-muted)]' : ''}">
                    {daily.title}
                  </div>
                  {#if daily.notes}
                    <div class="text-xs text-[var(--text-dim)]">{daily.notes}</div>
                  {/if}
                  <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                    {#each daily.tags as tag}
                      <span
                        class="rounded-full border px-2 py-0.5 text-[10.5px] font-semibold"
                        style="border-color: {tag.color_hex}44; background: {tag.color_hex}1a; color: {tag.color_hex};"
                      >
                        #{tag.name}
                      </span>
                    {/each}
                    {#if !daily.completed_on_date}
                      <span class="ml-auto text-[11px] font-bold text-[var(--accent)]">+15 XP</span>
                    {/if}
                  </div>
                </button>
              </div>
            {/each}
          </div>
        {/if}

        <button
          type="button"
          onclick={() => onAddForDate(selectedDate)}
          class="w-full rounded-2xl border border-dashed border-[var(--accent)] bg-[var(--accent-soft)] py-3 text-xs font-bold text-[var(--accent)] active:scale-[0.99]"
        >
          + Add task for {MONTH_SHORT[selectedDateObj.getMonth()]} {selectedDateObj.getDate()}
        </button>
      {/if}
    </div>
  {/key}
</div>

<style>
  @keyframes calZoomIn {
    from {
      opacity: 0;
      transform: scale(var(--zoom-start, 0.88));
    }
    to {
      opacity: 1;
      transform: scale(1);
    }
  }

  .cal-zoom-panel {
    transform-origin: var(--zoom-origin, 50% 40%);
    animation: calZoomIn 0.28s cubic-bezier(0.22, 1, 0.36, 1);
  }
</style>
