<script lang="ts">
  // One habit on the canvas: `+` and `−` by polarity, a body that opens the edit sheet, and this
  // period's counts over the streak in a tabular right column.
  import { habitCounts, tagSummary } from '../../lib/quests';
  import { openQuestSheet } from '../../lib/stores/planUi.svelte';
  import { quests } from '../../lib/stores/quests.svelte';
  import type { HabitDto } from '../../lib/types';

  let { habit }: { habit: HabitDto } = $props();

  const RESET_LABEL = { daily: 'Daily', weekly: 'Weekly', monthly: 'Monthly' } as const;

  const meta = $derived.by(() => {
    const tags = tagSummary(habit.tags);
    const reset = RESET_LABEL[habit.reset_frequency];
    return tags ? `${reset} · ${tags}` : reset;
  });

  // A 100ms press on the tapped button, so a quick tap still shows.
  let pressed = $state<'up' | 'down' | null>(null);
  let pressTimer: ReturnType<typeof setTimeout> | undefined;

  function score(dir: 'up' | 'down') {
    quests.scoreHabit(habit, dir);
    pressed = dir;
    clearTimeout(pressTimer);
    pressTimer = setTimeout(() => (pressed = null), 100);
  }
</script>

<div class="row border-b border-[var(--hair)]">
  {#if habit.polarity !== 'negative'}
    <button
      type="button"
      class="score up"
      class:pressed={pressed === 'up'}
      aria-label="Log + for {habit.title}"
      onclick={() => score('up')}
    >
      +
    </button>
  {:else}
    <span class="slot" aria-hidden="true"></span>
  {/if}

  <button
    type="button"
    class="body"
    onclick={() => openQuestSheet({ mode: 'edit', item: { kind: 'habit', habit } })}
  >
    <span class="title">{habit.title}</span>
    <span class="meta">{meta}</span>
  </button>

  <span class="nums tabular">
    <span class="counts">{habitCounts(habit)}</span>
    <span class="streak">{habit.streak}d</span>
  </span>

  {#if habit.polarity !== 'positive'}
    <button
      type="button"
      class="score down"
      class:pressed={pressed === 'down'}
      aria-label="Log − for {habit.title}"
      onclick={() => score('down')}
    >
      −
    </button>
  {:else}
    <span class="slot" aria-hidden="true"></span>
  {/if}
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

  /* Raised, not filled: the screen keeps its one filled sage button. */
  .score {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex-shrink: 0;
    padding: 0;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: var(--raised);
    font-family: var(--font-sans);
    font-size: 22px;
    font-weight: 800;
    line-height: 1;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-snappy);
  }

  .score.up {
    color: var(--sage-ink);
  }

  .score.down {
    color: var(--terra-ink);
  }

  .score:active,
  .score.pressed {
    transform: scale(0.97);
  }

  .score.up.pressed {
    background: color-mix(in srgb, var(--sage) 22%, var(--raised));
  }

  .score.down.pressed {
    background: color-mix(in srgb, var(--terra) 22%, var(--raised));
  }

  .score:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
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
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 15px;
    font-weight: 700;
  }

  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .nums {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    align-items: flex-end;
    gap: 2px;
    text-align: right;
    white-space: nowrap;
  }

  .counts {
    font-size: 13px;
    font-weight: 800;
    color: var(--cream);
  }

  .streak {
    font-size: 12px;
    font-weight: 700;
    color: var(--muted);
  }
</style>
