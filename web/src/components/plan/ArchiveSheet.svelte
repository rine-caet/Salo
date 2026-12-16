<script lang="ts">
  // Archived quests, read from the server each time the sheet opens. A row opens its detail in
  // place (no second sheet): Restore, or Delete forever with an Undo window.
  import { untrack } from 'svelte';
  import { questsApi } from '../../lib/api/quests';
  import { dueLabel, tagSummary } from '../../lib/quests';
  import { scheduleSummary } from '../../lib/recurrence';
  import { salo } from '../../lib/state.svelte';
  import { quests } from '../../lib/stores/quests.svelte';
  import type { HabitDto, TaskDto } from '../../lib/types';
  import type { QuestItem } from '../../lib/types/quests';
  import { todayIsoDate } from '../../lib/units';
  import ModalSheet from '../ModalSheet.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';

  let { open, onClose }: { open: boolean; onClose: () => void } = $props();

  const RESET_LABEL = { daily: 'Daily', weekly: 'Weekly', monthly: 'Monthly' } as const;

  let status = $state<'loading' | 'ready' | 'offline'>('loading');
  let habits = $state<HabitDto[]>([]);
  let dailies = $state<TaskDto[]>([]);
  let todos = $state<TaskDto[]>([]);
  let detail = $state<QuestItem | null>(null);
  let loadSeq = 0;

  $effect(() => {
    if (open) untrack(() => void load());
  });

  async function load() {
    const seq = ++loadSeq;
    const today = todayIsoDate();
    status = 'loading';
    detail = null;
    try {
      const [h, t] = await Promise.all([
        questsApi.archivedHabits(today),
        questsApi.archivedTasks(today),
      ]);
      if (seq !== loadSeq) return;
      habits = h;
      dailies = t.filter((x) => x.kind === 'daily');
      todos = t.filter((x) => x.kind === 'todo');
      status = 'ready';
    } catch {
      if (seq === loadSeq) status = 'offline';
    }
  }

  function habitMeta(h: HabitDto): string {
    const tags = tagSummary(h.tags);
    return tags ? `${RESET_LABEL[h.reset_frequency]} · ${tags}` : RESET_LABEL[h.reset_frequency];
  }

  /** Takes the item's row out of its list; returns a function that puts it back in place. */
  function takeOut(item: QuestItem): () => void {
    if (item.kind === 'habit') {
      const at = habits.findIndex((h) => h.id === item.habit.id);
      habits = habits.filter((h) => h.id !== item.habit.id);
      return () => {
        if (!habits.some((h) => h.id === item.habit.id)) habits = putAt(habits, at, item.habit);
      };
    }
    const task = item.task;
    const list = task.kind === 'daily' ? dailies : todos;
    const at = list.findIndex((t) => t.id === task.id);
    const without = list.filter((t) => t.id !== task.id);
    if (task.kind === 'daily') dailies = without;
    else todos = without;
    return () => {
      const now = task.kind === 'daily' ? dailies : todos;
      if (now.some((t) => t.id === task.id)) return;
      if (task.kind === 'daily') dailies = putAt(now, at, task);
      else todos = putAt(now, at, task);
    };
  }

  function putAt<T>(list: T[], at: number, item: T): T[] {
    const i = at < 0 ? list.length : Math.min(at, list.length);
    return [...list.slice(0, i), item, ...list.slice(i)];
  }

  function restore(item: QuestItem) {
    quests.restore(item);
    takeOut(item);
    salo.toast('Restored');
    detail = null;
  }

  function deleteForever(item: QuestItem) {
    const putBack = takeOut(item);
    quests.deleteForever(item, putBack);
    detail = null;
  }
</script>

{#snippet row(item: QuestItem, name: string, meta: string)}
  <button type="button" class="row border-b border-[var(--hair)]" onclick={() => (detail = item)}>
    <span class="title">{name}</span>
    {#if meta}<span class="meta">{meta}</span>{/if}
  </button>
{/snippet}

<ModalSheet {open} title="Archive" {onClose}>
  {#if status === 'offline'}
    <p class="muted">The archive needs the server connection.</p>
  {:else if status === 'ready'}
    {#if detail}
      {@const item = detail}
      <div class="detail">
        <h3>{item.kind === 'habit' ? item.habit.title : item.task.title}</h3>
        <p class="muted">Deleting forever removes its history too.</p>
        <div class="actions">
          <button type="button" class="salo-btn-secondary back" onclick={() => (detail = null)}>Back</button>
          <button type="button" class="forever" onclick={() => deleteForever(item)}>Delete forever</button>
        </div>
        <button type="button" class="salo-btn-primary restore" onclick={() => restore(item)}>Restore</button>
      </div>
    {:else}
      <section class="section">
        <SectionHeading title="Habits" count={habits.length} />
        {#each habits as h (h.id)}
          {@render row({ kind: 'habit', habit: h }, h.title, habitMeta(h))}
        {:else}
          <p class="muted">None archived.</p>
        {/each}
      </section>
      <section class="section">
        <SectionHeading title="Dailies" count={dailies.length} />
        {#each dailies as t (t.id)}
          {@render row({ kind: 'task', task: t }, t.title, scheduleSummary(t.recurrence))}
        {:else}
          <p class="muted">None archived.</p>
        {/each}
      </section>
      <section class="section">
        <SectionHeading title="To-dos" count={todos.length} />
        {#each todos as t (t.id)}
          {@render row({ kind: 'task', task: t }, t.title, dueLabel(t.due_date, todayIsoDate()).text)}
        {:else}
          <p class="muted">None archived.</p>
        {/each}
      </section>
    {/if}
  {/if}
</ModalSheet>

<style>
  .muted {
    margin: 0;
    padding: 4px 0 8px;
    font-size: 14px;
    color: var(--muted);
  }

  .section + .section {
    margin-top: 16px;
  }

  .row {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
    width: 100%;
    min-height: 56px;
    padding: 8px 0;
    background: transparent;
    color: var(--cream);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .row:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .title {
    width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 15px;
    font-weight: 700;
  }

  .meta {
    width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .detail {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  h3 {
    margin: 0;
    overflow-wrap: anywhere;
    font-family: var(--font-display);
    font-size: 17px;
    font-weight: 700;
    color: var(--cream);
  }

  .actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-top: 4px;
  }

  .back {
    min-height: 44px;
  }

  .forever {
    min-height: 44px;
    padding: 0 4px;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: var(--terra-ink);
    font: inherit;
    font-size: 14px;
    font-weight: 800;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .forever:active {
    transform: scale(0.97);
  }

  .forever:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .restore {
    width: 100%;
    min-height: 44px;
    margin-top: 8px;
  }
</style>
