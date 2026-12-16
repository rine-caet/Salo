<script lang="ts">
  // One daily or to-do on the canvas: checkbox, a body that opens the edit sheet, and a tabular
  // right column (a daily's streak, a to-do's due label). Reused by the calendar's day agenda,
  // where an archived daily is `locked`: its done state shows, but it cannot be ticked or edited.
  import type { Snippet } from 'svelte';
  import { currentDay } from '../../lib/currentDay.svelte';
  import { dueLabel, tagSummary } from '../../lib/quests';
  import { scheduleSummary } from '../../lib/recurrence';
  import { openQuestSheet } from '../../lib/stores/planUi.svelte';
  import { quests } from '../../lib/stores/quests.svelte';
  import type { TaskDto } from '../../lib/types';
  import Icon from '../ui/Icon.svelte';

  let {
    task,
    date,
    done,
    dueToday = true,
    locked = false,
    trailing,
  }: {
    task: TaskDto;
    date: string;
    done: boolean;
    dueToday?: boolean;
    locked?: boolean;
    trailing?: Snippet;
  } = $props();

  const today = $derived(currentDay.value);

  const isDaily = $derived(task.kind === 'daily');
  // A daily that is not due on `date` shows no checkbox and reads muted.
  const resting = $derived(isDaily && !dueToday);
  const urgent = $derived(!isDaily && task.priority === 'urgent' && !done);
  const due = $derived(dueLabel(task.due_date, today));
  const meta = $derived.by(() => {
    if (!isDaily) return tagSummary(task.tags);
    const schedule = scheduleSummary(task.recurrence);
    if (locked) return `Archived · ${schedule}`;
    if (resting) return `Not today · ${schedule}`;
    const tags = tagSummary(task.tags);
    return tags ? `${schedule} · ${tags}` : schedule;
  });
  // Right column colour: terra ink for overdue or urgent, amber ink for today, muted otherwise.
  const tone = $derived.by(() => {
    if (isDaily) return !resting && !locked && task.streak > 0 ? 'good' : 'quiet';
    if (done) return 'quiet';
    if (due.tone === 'overdue') return 'alert';
    if (due.tone === 'today') return 'now';
    return urgent ? 'alert' : 'quiet';
  });
</script>

{#snippet body()}
  <span class="title" class:done>
    {#if urgent}<span class="dot" aria-hidden="true"></span><span class="sr-only">Urgent:</span>{/if}
    <span class="name">{task.title}</span>
  </span>
  {#if meta}<span class="meta">{meta}</span>{/if}
{/snippet}

<div class="row border-b border-[var(--hair)]" class:resting class:locked>
  {#if resting}
    <span class="slot" aria-hidden="true"></span>
  {:else if locked}
    <span class="slot check" class:done role="img" aria-label={done ? 'Done' : 'Not done'}>
      <span class="box">
        {#if done}<Icon name="check" size={16} />{/if}
      </span>
    </span>
  {:else}
    <button
      type="button"
      role="checkbox"
      aria-checked={done}
      aria-label="Complete {task.title}"
      class="check"
      class:done
      onclick={() => quests.toggleTask(task, isDaily ? date : today)}
    >
      <span class="box">
        {#if done}<Icon name="check" size={16} />{/if}
      </span>
    </button>
  {/if}

  {#if locked}
    <div class="body">{@render body()}</div>
  {:else}
    <button
      type="button"
      class="body"
      onclick={() => openQuestSheet({ mode: 'edit', item: { kind: 'task', task } })}
    >
      {@render body()}
    </button>
  {/if}

  <span class="num tabular {tone}">{isDaily ? `${task.streak}d` : due.text}</span>

  {@render trailing?.()}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 60px;
    padding: 8px 0;
  }

  .slot {
    width: 44px;
    height: 44px;
    flex-shrink: 0;
  }

  .check {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex-shrink: 0;
    padding: 0;
    border: none;
    border-radius: 999px;
    background: transparent;
    color: var(--on-sage);
    cursor: pointer;
  }

  .box {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: 2px solid color-mix(in srgb, var(--muted) 80%, transparent);
    border-radius: 999px;
    background: var(--well);
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-snappy),
      border-color var(--ease-snappy);
  }

  .check.done .box {
    border-color: var(--sage);
    background: var(--sage);
  }

  .check:active .box {
    transform: scale(0.97);
  }

  .check:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    min-height: 44px;
    justify-content: center;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--cream);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .body:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
    border-radius: 4px;
  }

  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    font-size: 15px;
    font-weight: 700;
  }

  .name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title.done {
    color: var(--muted);
  }

  .title.done .name {
    text-decoration: line-through;
  }

  .dot {
    width: 6px;
    height: 6px;
    flex-shrink: 0;
    border-radius: 999px;
    background: var(--terra);
  }

  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .resting .title,
  .locked .title {
    color: var(--muted);
  }

  .locked .body {
    cursor: default;
  }

  .slot.check {
    cursor: default;
  }

  .slot.check:active .box {
    transform: none;
  }

  .slot.check:not(.done) .box {
    opacity: 0.6;
  }

  .num {
    flex-shrink: 0;
    font-size: 13px;
    font-weight: 800;
    text-align: right;
    white-space: nowrap;
  }

  .num.quiet {
    color: var(--muted);
  }

  .num.good {
    color: var(--sage-ink);
  }

  .num.now {
    color: var(--amber-ink);
  }

  .num.alert {
    color: var(--terra-ink);
  }
</style>
