<script lang="ts">
  // Plan › Quests: filter, tag chips and + Add, the Due soon card, then habits, dailies and
  // to-dos as rows on the canvas, and the way into the archive.
  import { dueLabel, dueSoon, newKindForFilter, sortTodos } from '../../lib/quests';
  import { salo } from '../../lib/state.svelte';
  import { openQuestSheet, planUi, type QuestFilter } from '../../lib/stores/planUi.svelte';
  import type { TagDto } from '../../lib/types';
  import { todayIsoDate } from '../../lib/units';
  import Icon from '../ui/Icon.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import ArchiveSheet from './ArchiveSheet.svelte';
  import HabitRow from './HabitRow.svelte';
  import TaskRow from './TaskRow.svelte';

  const FILTERS = [
    { value: 'all', label: 'All' },
    { value: 'habits', label: 'Habits' },
    { value: 'dailies', label: 'Dailies' },
    { value: 'todos', label: 'To-dos' },
  ];

  const today = todayIsoDate();

  let showDone = $state(false);
  let archiveOpen = $state(false);

  // Tags used by at least one quest, in the store's (name) order.
  const usedTags = $derived.by(() => {
    const used = new Set<string>();
    for (const h of salo.habits) for (const t of h.tags) used.add(t.id);
    for (const t of salo.tasks) for (const tag of t.tags) used.add(tag.id);
    return salo.tags.filter((t) => used.has(t.id));
  });
  // A chosen tag that no quest uses any more filters nothing.
  const tagId = $derived(usedTags.some((t) => t.id === planUi.tagId) ? planUi.tagId : null);
  const hasTag = (tags: TagDto[]) => tagId === null || tags.some((t) => t.id === tagId);

  const showHabits = $derived(planUi.filter === 'all' || planUi.filter === 'habits');
  const showDailies = $derived(planUi.filter === 'all' || planUi.filter === 'dailies');
  const showTodos = $derived(planUi.filter === 'all' || planUi.filter === 'todos');

  const habits = $derived(salo.habits.filter((h) => hasTag(h.tags)));
  const dailies = $derived(salo.tasks.filter((t) => t.kind === 'daily' && hasTag(t.tags)));
  const dueDailies = $derived(dailies.filter((t) => t.due_on_date));
  const restingDailies = $derived(dailies.filter((t) => !t.due_on_date));
  const doneToday = $derived(new Set(salo.dailyCompletions[today] ?? []));
  const todos = $derived(
    sortTodos(
      salo.tasks.filter((t) => t.kind === 'todo' && hasTag(t.tags)),
      today,
    ),
  );
  const openTodos = $derived(todos.filter((t) => !t.completed));
  const doneTodos = $derived(todos.filter((t) => t.completed));

  const soon = $derived(dueSoon(salo.tasks, today, salo.notifLeadDays, salo.notifRemindTags));
</script>

<Segmented
  options={FILTERS}
  value={planUi.filter}
  onChange={(v) => (planUi.filter = v as QuestFilter)}
  ariaLabel="Quest filter"
/>

<div class="tools">
  {#if usedTags.length > 0}
    <div class="chips overflow-x-auto" role="group" aria-label="Tags">
      <button
        type="button"
        class="chip"
        aria-pressed={tagId === null}
        onclick={() => (planUi.tagId = null)}
      >
        <span class="pill">All tags</span>
      </button>
      {#each usedTags as tag (tag.id)}
        <button
          type="button"
          class="chip"
          aria-pressed={tagId === tag.id}
          onclick={() => (planUi.tagId = tagId === tag.id ? null : tag.id)}
        >
          <span class="pill">{tag.name}</span>
        </button>
      {/each}
    </div>
  {/if}
  <button
    type="button"
    class="salo-btn-primary add shrink-0"
    onclick={() => openQuestSheet({ mode: 'new', kind: newKindForFilter(planUi.filter), date: null })}
  >
    + Add
  </button>
</div>

{#if soon.length > 0}
  <section class="salo-card soon">
    <SectionHeading title="Due soon" count={soon.length} />
    {#each soon.slice(0, 3) as t (t.id)}
      {@const label = dueLabel(t.due_date, today)}
      <div class="soon-line">
        <span class="soon-title">{t.title}</span>
        <span
          class="soon-due tabular"
          class:alert={t.priority === 'urgent' || label.tone === 'overdue'}
        >
          {label.text}
        </span>
      </div>
    {/each}
  </section>
{/if}

<div class="cols" class:split={showHabits && (showDailies || showTodos)}>
  {#if showHabits}
    <section class="section">
      <SectionHeading title="Habits" count={habits.length} />
      {#if habits.length === 0}
        <p class="empty">No habits yet.</p>
      {:else}
        {#each habits as habit (habit.id)}
          <HabitRow {habit} />
        {/each}
      {/if}
    </section>
  {/if}

  {#if showDailies || showTodos}
    <div>
      {#if showDailies}
        <section class="section">
          <SectionHeading title="Dailies" count={dailies.length} />
          {#if dailies.length === 0}
            <p class="empty">No dailies yet.</p>
          {:else}
            {#each dueDailies as task (task.id)}
              <TaskRow {task} date={today} done={doneToday.has(task.id)} />
            {/each}
            {#each restingDailies as task (task.id)}
              <TaskRow {task} date={today} done={false} dueToday={false} />
            {/each}
          {/if}
        </section>
      {/if}

      {#if showTodos}
        <section class="section">
          <SectionHeading title="To-dos" count={openTodos.length} />
          {#if openTodos.length === 0}
            <p class="empty">Nothing to do.</p>
          {:else}
            {#each openTodos as task (task.id)}
              <TaskRow {task} date={today} done={false} />
            {/each}
          {/if}
          {#if doneTodos.length > 0}
            <button
              type="button"
              class="done-toggle"
              aria-expanded={showDone}
              onclick={() => (showDone = !showDone)}
            >
              <span>Done <span class="tabular">{doneTodos.length}</span></span>
              <span class="chevron" class:open={showDone}><Icon name="chevron-down" size={18} /></span>
            </button>
            {#if showDone}
              {#each doneTodos as task (task.id)}
                <TaskRow {task} date={today} done={true} />
              {/each}
            {/if}
          {/if}
        </section>
      {/if}
    </div>
  {/if}
</div>

<button type="button" class="salo-btn-secondary archive" onclick={() => (archiveOpen = true)}>
  Archive
</button>

<!-- Touches inside the sheet must not start the page's pull-to-refresh. -->
<div class="contents" role="presentation" ontouchstart={(e) => e.stopPropagation()}>
  <ArchiveSheet open={archiveOpen} onClose={() => (archiveOpen = false)} />
</div>

<style>
  .tools {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 8px;
  }

  .chips {
    display: flex;
    flex: 1;
    gap: 6px;
    min-width: 0;
    /* room for the focus ring at both ends of the scroller */
    margin: 0 -3px;
    padding: 0 3px;
    scrollbar-width: none;
  }

  .chips::-webkit-scrollbar {
    display: none;
  }

  /* 44px button around a 36px pill, so the target is full height inside the scroller. */
  .chip {
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    min-height: 44px;
    padding: 0;
    border: none;
    background: none;
    font: inherit;
    cursor: pointer;
  }

  .pill {
    display: inline-flex;
    align-items: center;
    height: 36px;
    padding: 0 14px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    color: color-mix(in srgb, var(--cream) 70%, var(--muted));
    font-size: 13px;
    font-weight: 700;
    white-space: nowrap;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy),
      color var(--ease-cozy);
  }

  .chip[aria-pressed='true'] .pill {
    background: var(--raised);
    color: var(--cream);
  }

  .chip:active .pill {
    transform: scale(0.97);
  }

  .chip:focus-visible {
    outline: none;
  }

  .chip:focus-visible .pill {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .add {
    min-height: 44px;
    margin-left: auto;
    padding: 0 16px;
    white-space: nowrap;
  }

  .soon {
    margin: 16px 0 0;
  }

  .soon-line {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding: 4px 0;
    font-size: 14px;
  }

  .soon-title {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    color: var(--cream);
  }

  .soon-due {
    flex-shrink: 0;
    font-size: 13px;
    font-weight: 800;
    color: var(--muted);
  }

  .soon-due.alert {
    color: var(--terra-ink);
  }

  .section {
    margin-top: 20px;
  }

  .empty {
    margin: 0;
    padding: 4px 0 8px;
    font-size: 14px;
    color: var(--muted);
  }

  .done-toggle {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 44px;
    margin-top: 4px;
    padding: 0 4px;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: color-mix(in srgb, var(--cream) 70%, var(--muted));
    font: inherit;
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .done-toggle:active {
    transform: scale(0.97);
  }

  .done-toggle:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .chevron {
    display: inline-grid;
    transition: transform var(--ease-cozy);
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .archive {
    min-height: 44px;
    margin-top: 24px;
  }

  @media (min-width: 900px) {
    .cols.split {
      display: grid;
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      column-gap: 32px;
      align-items: start;
    }
  }
</style>
