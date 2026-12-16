<script lang="ts">
  import { salo } from '../lib/state.svelte';
  import type { HabitDto, RecurrenceRule, TaskDto } from '../lib/types';
  import { todayIsoDate } from '../lib/units';
  import PixelAvatar from './PixelAvatar.svelte';

  let {
    onAddQuest,
    onEditHabit,
    onEditTask,
  }: {
    onAddQuest?: (kind: 'todo' | 'daily' | 'habit') => void;
    onEditHabit: (habit: HabitDto) => void;
    onEditTask: (task: TaskDto) => void;
  } = $props();

  let kindFilter = $state<'all' | 'habits' | 'dailies' | 'todos'>('all');
  let tagFilterId = $state<string | null>(null);
  let showNotDueDailies = $state(false);
  let showCompletedTodos = $state(false);

  const today = $derived(todayIsoDate());
  const habits = $derived(salo.habits);
  const tasks = $derived(salo.tasks);

  function formatRecurrence(rule: RecurrenceRule | null): string {
    if (!rule || rule.type === 'daily') return 'Every day';
    if (rule.type === 'weekdays') {
      const labels = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
      return rule.days.map((d) => labels[d] ?? '').join(' · ');
    }
    if (rule.type === 'weekly') {
      const labels = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
      return `Weekly (${labels[rule.weekday] ?? ''})`;
    }
    if (rule.type === 'interval_days') return `Every ${rule.every_n} days`;
    return `Monthly (Day ${rule.day_of_month})`;
  }

  function formatDueBadge(
    dueDate: string | null,
  ): { text: string; tone: 'rose' | 'amber' | 'accent' | 'muted' } {
    if (!dueDate) return { text: 'No deadline', tone: 'muted' };
    if (dueDate < today) return { text: 'Overdue', tone: 'rose' };
    if (dueDate === today) return { text: 'Due today', tone: 'amber' };
    const t0 = new Date(`${today}T00:00:00`);
    const t1 = new Date(`${dueDate}T00:00:00`);
    const diff = Math.round((t1.getTime() - t0.getTime()) / 86400000);
    if (diff <= 7) return { text: `In ${diff}d`, tone: 'accent' };
    return { text: dueDate, tone: 'muted' };
  }

  function matchesTag(task: TaskDto): boolean {
    if (!tagFilterId) return true;
    return task.tags.some((t) => t.id === tagFilterId);
  }

  const dailiesDueToday = $derived(
    tasks.filter((t) => t.kind === 'daily' && t.due_on_date && matchesTag(t)),
  );
  const dailiesNotDueToday = $derived(
    tasks.filter((t) => t.kind === 'daily' && !t.due_on_date && matchesTag(t)),
  );
  const activeTodos = $derived(
    tasks.filter((t) => t.kind === 'todo' && !t.completed && matchesTag(t)),
  );
  const completedTodos = $derived(
    tasks.filter((t) => t.kind === 'todo' && t.completed && matchesTag(t)),
  );

  const heroXpPct = $derived(
    salo.heroProfile
      ? Math.min(
          100,
          Math.round((salo.heroProfile.xp / Math.max(1, salo.heroProfile.xp_to_next)) * 100),
        )
      : 0,
  );
</script>

<!-- COMPACT HERO XP / HP / COINS STRIP -->
{#if salo.heroProfile}
  <div class="salo-card mb-3 flex items-center justify-between gap-2.5 py-2.5">
    <div class="flex min-w-0 flex-1 items-center gap-2">
      <div class="grid h-9 w-9 shrink-0 place-items-center rounded-xl border border-[var(--border)] bg-[var(--bg-input)]">
        <PixelAvatar profile={salo.heroProfile} size={32} showPet={false} />
      </div>
      <span class="shrink-0 rounded-full bg-[var(--purple-soft)] px-2.5 py-0.5 text-[11px] font-bold text-[var(--purple)]">
        Lv {salo.heroProfile.level}
      </span>
      <div class="h-1.5 flex-1 overflow-hidden rounded-full border border-[var(--border)] bg-[var(--bg-input)]">
        <div
          class="h-full rounded-full transition-all duration-300"
          style="width: {heroXpPct}%; background: linear-gradient(90deg, var(--accent), var(--purple));"
        ></div>
      </div>
      <span class="shrink-0 text-[11px] font-semibold text-[var(--text-muted)]">
        {salo.heroProfile.xp}/{salo.heroProfile.xp_to_next} XP
      </span>
    </div>

    <div class="flex shrink-0 items-center gap-1.5">
      {#if salo.heroProfile.enable_hp_penalty}
        <span class="rounded-full bg-[var(--rose-soft)] px-2 py-0.5 text-[11px] font-bold text-[var(--rose)]">
          ♥ {salo.heroProfile.hp}/{salo.heroProfile.max_hp}
        </span>
      {/if}
      <span class="rounded-full bg-[var(--amber-soft)] px-2 py-0.5 text-[11px] font-bold text-[var(--amber)]">
        {salo.heroProfile.coins}c
      </span>
    </div>
  </div>
{/if}

<!-- UPCOMING 7-DAY TAGGED REMINDERS -->
{#if salo.upcomingReminders.length > 0}
  <div class="mb-3 rounded-2xl border border-[var(--rose)]/35 bg-[var(--rose-soft)] p-3">
    <div class="mb-1.5 flex items-center justify-between text-xs font-bold text-[var(--rose)]">
      <span>Upcoming Tagged Deadlines ({salo.upcomingReminders.length})</span>
      <span>7-day alert</span>
    </div>
    <div class="space-y-1">
      {#each salo.upcomingReminders.slice(0, 3) as rem}
        <div class="flex items-center justify-between gap-2 text-xs">
          <span class="truncate font-semibold text-[var(--text)]">{rem.title}</span>
          <span class="shrink-0 font-bold text-[var(--rose)]">
            {rem.days_until_due === 0
              ? 'Today'
              : rem.days_until_due === 1
                ? 'Tomorrow'
                : `In ${rem.days_until_due}d`}
          </span>
        </div>
      {/each}
    </div>
  </div>
{/if}

<!-- KIND & TAG FILTERS -->
<div class="mb-3 space-y-2">
  <div class="grid grid-cols-4 gap-1 rounded-xl border border-[var(--border)] bg-[var(--bg-card)] p-1">
    {#each [
      ['all', 'All'],
      ['habits', 'Habits'],
      ['dailies', 'Dailies'],
      ['todos', 'To-Dos'],
    ] as [key, label]}
      <button
        type="button"
        onclick={() => (kindFilter = key as typeof kindFilter)}
        class="rounded-lg py-1.5 text-xs font-bold transition {kindFilter === key
          ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
          : 'text-[var(--text-muted)]'}"
      >
        {label}
      </button>
    {/each}
  </div>

  {#if salo.tags.length > 0 && kindFilter !== 'habits'}
    <div class="flex gap-1.5 overflow-x-auto pb-1">
      <button
        type="button"
        onclick={() => (tagFilterId = null)}
        class="shrink-0 rounded-full border px-2.5 py-1 text-[11px] font-semibold transition {tagFilterId === null
          ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
          : 'border-[var(--border)] bg-[var(--bg-card)] text-[var(--text-muted)]'}"
      >
        All tags
      </button>
      {#each salo.tags as tag}
        {@const active = tagFilterId === tag.id}
        <button
          type="button"
          onclick={() => (tagFilterId = active ? null : tag.id)}
          class="shrink-0 rounded-full border px-2.5 py-1 text-[11px] font-semibold transition"
          style={active
            ? `border-color: ${tag.color_hex}; background: ${tag.color_hex}24; color: ${tag.color_hex};`
            : 'border-color: var(--border); background: var(--bg-card); color: var(--text-muted);'}
        >
          #{tag.name}
        </button>
      {/each}
    </div>
  {/if}
</div>

<!-- HABITS SECTION -->
{#if kindFilter === 'all' || kindFilter === 'habits'}
  <div class="mb-4">
    <div class="mb-2 flex items-center justify-between px-1">
      <span class="text-[11px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
        Habits ({habits.length})
      </span>
      {#if onAddQuest}
        <button
          type="button"
          onclick={() => onAddQuest('habit')}
          class="text-xs font-semibold text-[var(--accent)]"
        >
          + Habit
        </button>
      {/if}
    </div>

    {#if habits.length === 0}
      <div class="rounded-2xl border border-dashed border-[var(--border)] bg-[var(--bg-card)] p-4 text-center text-xs text-[var(--text-dim)]">
        No habits yet. Tap + to track good or bad habits.
      </div>
    {:else}
      <div class="space-y-2">
        {#each habits as habit (habit.id)}
          <div class="salo-card mb-0 flex items-center gap-2.5 p-3">
            {#if habit.polarity === 'positive' || habit.polarity === 'both'}
              <button
                type="button"
                onclick={() => salo.scoreHabitLocal(habit, 'up', today)}
                aria-label={`Score ${habit.title} positive`}
                class="grid h-9 w-9 shrink-0 place-items-center rounded-xl border border-[var(--green)]/40 bg-[var(--green-soft)] text-base font-extrabold text-[var(--green)] active:scale-95"
              >
                +
              </button>
            {/if}

            <button
              type="button"
              onclick={() => onEditHabit(habit)}
              class="min-w-0 flex-1 text-left"
              aria-label={`Edit ${habit.title}`}
            >
              <div class="truncate text-sm font-semibold">{habit.title}</div>
              {#if habit.notes}
                <div class="truncate text-xs text-[var(--text-dim)]">{habit.notes}</div>
              {/if}
              <div class="mt-1 flex items-center gap-2 text-[11px] text-[var(--text-muted)]">
                <span>Streak: {habit.streak}</span>
                <span>·</span>
                <span>+{habit.positive_count} / -{habit.negative_count}</span>
              </div>
            </button>

            {#if habit.polarity === 'negative' || habit.polarity === 'both'}
              <button
                type="button"
                onclick={() => salo.scoreHabitLocal(habit, 'down', today)}
                aria-label={`Score ${habit.title} negative`}
                class="grid h-9 w-9 shrink-0 place-items-center rounded-xl border border-[var(--rose)]/40 bg-[var(--rose-soft)] text-base font-extrabold text-[var(--rose)] active:scale-95"
              >
                &minus;
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
{/if}

<!-- DAILIES SECTION -->
{#if kindFilter === 'all' || kindFilter === 'dailies'}
  <div class="mb-4">
    <div class="mb-2 flex items-center justify-between px-1">
      <span class="text-[11px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
        Dailies Due Today ({dailiesDueToday.length})
      </span>
      {#if onAddQuest}
        <button
          type="button"
          onclick={() => onAddQuest('daily')}
          class="text-xs font-semibold text-[var(--accent)]"
        >
          + Daily
        </button>
      {/if}
    </div>

    {#if dailiesDueToday.length === 0}
      <div class="rounded-2xl border border-dashed border-[var(--border)] bg-[var(--bg-card)] p-4 text-center text-xs text-[var(--text-dim)]">
        No repeating dailies scheduled for today.
      </div>
    {:else}
      <div class="space-y-2">
        {#each dailiesDueToday as task (task.id)}
          <div class="salo-card mb-0 flex items-start gap-2.5 p-3 {task.completed_on_date ? 'opacity-65' : ''}">
            <button
              type="button"
              onclick={() => salo.toggleTaskLocal(task, today)}
              aria-label={`Toggle ${task.title}`}
              class="mt-0.5 grid h-6 w-6 shrink-0 place-items-center rounded-lg border-2 text-xs font-extrabold transition {task.completed_on_date
                ? 'border-[var(--green)] bg-[var(--green)] text-white'
                : 'border-[var(--border)] bg-[var(--bg-input)] text-transparent'}"
            >
              ✓
            </button>

            <button
              type="button"
              onclick={() => onEditTask(task)}
              class="min-w-0 flex-1 text-left"
              aria-label={`Edit ${task.title}`}
            >
              <div class="text-sm font-semibold {task.completed_on_date ? 'line-through text-[var(--text-muted)]' : ''}">
                {task.title}
              </div>
              {#if task.notes}
                <div class="text-xs text-[var(--text-dim)]">{task.notes}</div>
              {/if}
              <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                <span class="rounded-full bg-[var(--bg-card-2)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--text-muted)]">
                  {formatRecurrence(task.recurrence)}
                </span>
                {#each task.tags as tag}
                  <span
                    class="rounded-full border px-2 py-0.5 text-[10.5px] font-semibold"
                    style="border-color: {tag.color_hex}44; background: {tag.color_hex}1a; color: {tag.color_hex};"
                  >
                    #{tag.name}
                  </span>
                {/each}
                {#if !task.completed_on_date}
                  <span class="ml-auto text-[11px] font-bold text-[var(--accent)]">+15 XP</span>
                {/if}
              </div>
            </button>
          </div>
        {/each}
      </div>
    {/if}

    {#if dailiesNotDueToday.length > 0}
      <button
        type="button"
        onclick={() => (showNotDueDailies = !showNotDueDailies)}
        class="mt-2 flex w-full items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--bg-card)] px-3 py-2 text-xs font-semibold text-[var(--text-muted)]"
      >
        <span>Other Dailies (not due today · {dailiesNotDueToday.length})</span>
        <span>{showNotDueDailies ? '▾' : '▸'}</span>
      </button>
      {#if showNotDueDailies}
        <div class="mt-1.5 space-y-1.5">
          {#each dailiesNotDueToday as task (task.id)}
            <button
              type="button"
              onclick={() => onEditTask(task)}
              class="flex w-full items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--bg-card)] px-3 py-2 text-left text-xs opacity-80"
            >
              <span class="truncate font-semibold">{task.title}</span>
              <span class="shrink-0 pl-2 text-[var(--text-dim)]">{formatRecurrence(task.recurrence)}</span>
            </button>
          {/each}
        </div>
      {/if}
    {/if}
  </div>
{/if}

<!-- TO-DOS SECTION -->
{#if kindFilter === 'all' || kindFilter === 'todos'}
  <div class="mb-4">
    <div class="mb-2 flex items-center justify-between px-1">
      <span class="text-[11px] font-bold tracking-wider text-[var(--text-muted)] uppercase">
        To-Dos ({activeTodos.length})
      </span>
      {#if onAddQuest}
        <button
          type="button"
          onclick={() => onAddQuest('todo')}
          class="text-xs font-semibold text-[var(--accent)]"
        >
          + To-Do
        </button>
      {/if}
    </div>

    {#if activeTodos.length === 0}
      <div class="rounded-2xl border border-dashed border-[var(--border)] bg-[var(--bg-card)] p-4 text-center text-xs text-[var(--text-dim)]">
        All To-Dos cleared! Tap + to add a new task or deadline.
      </div>
    {:else}
      <div class="space-y-2">
        {#each activeTodos as task (task.id)}
          {@const badge = formatDueBadge(task.due_date)}
          <div class="salo-card mb-0 flex items-start gap-2.5 p-3">
            <button
              type="button"
              onclick={() => salo.toggleTaskLocal(task, today)}
              aria-label={`Complete ${task.title}`}
              class="mt-0.5 grid h-6 w-6 shrink-0 place-items-center rounded-lg border-2 border-[var(--border)] bg-[var(--bg-input)] text-xs font-extrabold text-transparent transition"
            >
              ✓
            </button>

            <button
              type="button"
              onclick={() => onEditTask(task)}
              class="min-w-0 flex-1 text-left"
              aria-label={`Edit ${task.title}`}
            >
              <div class="text-sm font-semibold">{task.title}</div>
              {#if task.notes}
                <div class="text-xs text-[var(--text-dim)]">{task.notes}</div>
              {/if}
              <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
                <span
                  class="rounded-full px-2 py-0.5 text-[10.5px] font-bold {badge.tone === 'rose'
                    ? 'bg-[var(--rose-soft)] text-[var(--rose)]'
                    : badge.tone === 'amber'
                      ? 'bg-[var(--amber-soft)] text-[var(--amber)]'
                      : badge.tone === 'accent'
                        ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                        : 'bg-[var(--bg-card-2)] text-[var(--text-muted)]'}"
                >
                  {badge.text}
                </span>
                {#each task.tags as tag}
                  <span
                    class="rounded-full border px-2 py-0.5 text-[10.5px] font-semibold"
                    style="border-color: {tag.color_hex}44; background: {tag.color_hex}1a; color: {tag.color_hex};"
                  >
                    #{tag.name}
                  </span>
                {/each}
                <span class="ml-auto text-[11px] font-bold text-[var(--accent)]">+20 XP</span>
              </div>
            </button>
          </div>
        {/each}
      </div>
    {/if}

    {#if completedTodos.length > 0}
      <button
        type="button"
        onclick={() => (showCompletedTodos = !showCompletedTodos)}
        class="mt-2 flex w-full items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--bg-card)] px-3 py-2 text-xs font-semibold text-[var(--text-muted)]"
      >
        <span>Completed To-Dos ({completedTodos.length})</span>
        <span>{showCompletedTodos ? '▾' : '▸'}</span>
      </button>
      {#if showCompletedTodos}
        <div class="mt-1.5 space-y-1.5">
          {#each completedTodos as task (task.id)}
            <div class="flex items-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--bg-card)] px-3 py-2 opacity-70">
              <button
                type="button"
                onclick={() => salo.toggleTaskLocal(task, today)}
                aria-label={`Undo ${task.title}`}
                class="grid h-5 w-5 shrink-0 place-items-center rounded-md border border-[var(--green)] bg-[var(--green)] text-[10px] font-extrabold text-white"
              >
                ✓
              </button>
              <button
                type="button"
                onclick={() => onEditTask(task)}
                class="flex-1 truncate text-left text-xs font-semibold line-through"
              >
                {task.title}
              </button>
            </div>
          {/each}
        </div>
      {/if}
    {/if}
  </div>
{/if}
