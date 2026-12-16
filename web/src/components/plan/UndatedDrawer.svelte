<script lang="ts">
  // "No date": open to-dos without a due date, collapsed by default. Each row can be given the
  // calendar's selected day. Always from local quests, so it works offline.
  import { dayLabel, dayShortLabel } from '../../lib/calendar';
  import { currentDay } from '../../lib/currentDay.svelte';
  import { sortTodos } from '../../lib/quests';
  import { salo } from '../../lib/state.svelte';
  import { planUi } from '../../lib/stores/planUi.svelte';
  import { quests } from '../../lib/stores/quests.svelte';
  import type { TaskDto } from '../../lib/types';
  import Icon from '../ui/Icon.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import TaskRow from './TaskRow.svelte';

  const today = $derived(currentDay.value);

  let open = $state(false);

  const undated = $derived(
    sortTodos(
      salo.tasks.filter((t) => t.kind === 'todo' && !t.archived && !t.due_date && !t.completed),
      today,
    ),
  );

  function setDate(task: TaskDto) {
    const date = planUi.selected;
    quests.setTodoDate(task, date);
    salo.toast(`Moved to ${dayLabel(date)}`);
  }
</script>

{#snippet toggle()}
  <button
    type="button"
    class="toggle"
    aria-label="Undated to-dos"
    aria-expanded={open}
    onclick={() => (open = !open)}
  >
    <span class="chevron" class:open><Icon name="chevron-down" size={20} /></span>
  </button>
{/snippet}

<section>
  <SectionHeading
    title="No date"
    count={undated.length}
    action={undated.length > 0 ? toggle : undefined}
  />
  {#if open && undated.length > 0}
    <div class="list">
      {#each undated as task (task.id)}
        <TaskRow {task} date={planUi.selected} done={false}>
          {#snippet trailing()}
            <button type="button" class="salo-btn-secondary set" onclick={() => setDate(task)}>
              Set {dayShortLabel(planUi.selected)}
            </button>
          {/snippet}
        </TaskRow>
      {/each}
    </div>
  {/if}
</section>

<style>
  .toggle {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    margin: -11px -12px -11px 0; /* a 44px target in the 22px heading row, icon on the edge */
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

  .toggle:active {
    transform: scale(0.97);
    background: var(--raised);
  }

  .toggle:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .chevron {
    display: inline-grid;
    transition: transform var(--ease-cozy);
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .list {
    animation: drawer-in var(--ease-cozy) both;
  }

  @keyframes drawer-in {
    from {
      opacity: 0;
      transform: translateY(-6px);
    }
  }

  .set {
    flex-shrink: 0;
    min-height: 44px;
    padding: 0 12px;
    white-space: nowrap;
  }
</style>
