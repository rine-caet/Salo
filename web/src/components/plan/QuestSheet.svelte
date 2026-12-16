<script lang="ts">
  // The quest editor, mounted once in App. It reads its target from `planUi.sheet`: a new quest
  // (with a kind and an optional due date) or an existing habit, daily or to-do.
  import { untrack } from 'svelte';
  import {
    dueFits,
    quickDue,
    titleFits,
    type DailyInput,
    type HabitInput,
    type TodoInput,
  } from '../../lib/quests';
  import {
    editorFromRule,
    MON_FIRST,
    ruleFromEditor,
    withEveryN,
    type RepeatEditor,
    type RepeatMode,
  } from '../../lib/recurrence';
  import { salo } from '../../lib/state.svelte';
  import { closeQuestSheet, planUi, type QuestSheetTarget } from '../../lib/stores/planUi.svelte';
  import { quests } from '../../lib/stores/quests.svelte';
  import type { HabitDto, HabitPolarity, TaskDto } from '../../lib/types';
  import type { QuestItem, QuestKind, ResetFrequency, TaskPriority } from '../../lib/types/quests';
  import { todayIsoDate } from '../../lib/units';
  import ModalSheet from '../ModalSheet.svelte';
  import Segmented from '../ui/Segmented.svelte';

  const KINDS = [
    { value: 'habit', label: 'Habit' },
    { value: 'daily', label: 'Daily' },
    { value: 'todo', label: 'To-do' },
  ];
  const POLARITIES = [
    { value: 'positive', label: '+ Pos' },
    { value: 'negative', label: '− Neg' },
    { value: 'both', label: '± Both' },
  ];
  const RESETS = [
    { value: 'daily', label: 'Daily' },
    { value: 'weekly', label: 'Weekly' },
    { value: 'monthly', label: 'Monthly' },
  ];
  // "Every N", not "Every N days": three options leave about 106px each at 360px.
  const REPEATS = [
    { value: 'every_n', label: 'Every N' },
    { value: 'weekly', label: 'Weekly' },
    { value: 'monthly', label: 'Monthly' },
  ];
  const PRIORITIES = [
    { value: 'normal', label: 'Normal' },
    { value: 'urgent', label: 'Urgent' },
  ];
  const DUE_PILLS = [
    { pill: 'today', label: 'Today' },
    { pill: 'tomorrow', label: 'Tomorrow' },
    { pill: 'next_week', label: 'Next week' },
    { pill: 'none', label: 'No date' },
  ] as const;
  const DAY_LETTER = ['S', 'M', 'T', 'W', 'T', 'F', 'S'];
  const DAY_NAME = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
  const EVERY_N_MAX = 365;

  // Re-read on every open: the sheet stays mounted across midnight.
  let today = $state(todayIsoDate());

  let kind = $state<QuestKind>('todo');
  let title = $state('');
  let notes = $state('');
  let polarity = $state<HabitPolarity>('both');
  let reset = $state<ResetFrequency>('daily');
  let protect = $state(false);
  let tagIds = $state<string[]>([]);
  let newTag = $state('');
  let repeat = $state<RepeatEditor>(editorFromRule(null, todayIsoDate()));
  let dueDate = $state('');
  let priority = $state<TaskPriority>('normal');
  let submitting = $state(false);

  const target = $derived(planUi.sheet);
  const editing = $derived(target?.mode === 'edit');

  // The form is filled once per open, keyed by mode and id, so a store refresh while the sheet
  // is open never overwrites what is being typed.
  let lastKey = '';
  $effect(() => {
    const t = planUi.sheet;
    if (!t) {
      lastKey = '';
      return;
    }
    const key =
      t.mode === 'new'
        ? `new:${t.kind}:${t.date ?? ''}`
        : `edit:${t.item.kind === 'habit' ? t.item.habit.id : t.item.task.id}`;
    if (key === lastKey) return;
    lastKey = key;
    untrack(() => fill(t));
  });

  function fill(t: QuestSheetTarget) {
    today = todayIsoDate();
    submitting = false;
    newTag = '';
    title = '';
    notes = '';
    polarity = 'both';
    reset = 'daily';
    protect = false;
    tagIds = [];
    repeat = editorFromRule(null, today);
    dueDate = '';
    priority = 'normal';

    if (t.mode === 'new') {
      kind = t.kind;
      dueDate = t.date ?? '';
      return;
    }
    if (t.item.kind === 'habit') {
      const h = t.item.habit;
      kind = 'habit';
      title = h.title;
      notes = h.notes ?? '';
      polarity = h.polarity;
      reset = h.reset_frequency;
      protect = h.streak_protection;
      tagIds = h.tags.map((tag) => tag.id);
      return;
    }
    const task = t.item.task;
    kind = task.kind;
    title = task.title;
    notes = task.notes ?? '';
    tagIds = task.tags.map((tag) => tag.id);
    if (task.kind === 'daily') {
      repeat = editorFromRule(task.recurrence, today);
      protect = task.streak_protection;
    } else {
      dueDate = task.due_date ?? '';
      priority = task.priority;
    }
  }

  const sheetTitle = $derived(
    !editing
      ? 'New quest'
      : kind === 'habit'
        ? 'Edit habit'
        : kind === 'daily'
          ? 'Edit daily'
          : 'Edit to-do',
  );
  const submitLabel = $derived(
    editing ? 'Save' : kind === 'habit' ? 'Add habit' : kind === 'daily' ? 'Add daily' : 'Add to-do',
  );

  // Nothing the server would refuse is ever queued: a refused op is lost in sync.
  const valid = $derived(
    titleFits(title) &&
      (kind !== 'daily' || ruleFromEditor(repeat) !== null) &&
      (kind !== 'todo' || dueFits(dueDate)),
  );

  /** The live copy, so a tick or refresh since the sheet opened is not undone by the write. */
  function liveHabit(h: HabitDto): HabitDto {
    return salo.habits.find((x) => x.id === h.id) ?? h;
  }

  function liveTask(t: TaskDto): TaskDto {
    return salo.tasks.find((x) => x.id === t.id) ?? t;
  }

  function knownTagIds(): string[] {
    return tagIds.filter((id) => salo.tags.some((t) => t.id === id));
  }

  function toggleTag(id: string) {
    tagIds = tagIds.includes(id) ? tagIds.filter((x) => x !== id) : [...tagIds, id];
  }

  function addTag() {
    const tag = quests.createTag(newTag);
    if (!tag) return;
    if (!tagIds.includes(tag.id)) tagIds = [...tagIds, tag.id];
    newTag = '';
  }

  function setEveryN(n: number) {
    repeat = withEveryN(repeat, Math.min(EVERY_N_MAX, Math.max(1, n)), today);
  }

  function toggleDay(d: number) {
    const days = repeat.days.includes(d) ? repeat.days.filter((x) => x !== d) : [...repeat.days, d];
    repeat = { ...repeat, days };
  }

  function setDays(days: number[]) {
    repeat = { ...repeat, days };
  }

  function save(e: SubmitEvent) {
    e.preventDefault();
    const t = planUi.sheet;
    if (!title.trim() || !t || submitting || !valid) return;
    submitting = true;

    let message = 'Saved';
    if (kind === 'habit') {
      const input: HabitInput = {
        title,
        notes,
        polarity,
        reset_frequency: reset,
        streak_protection: protect,
        tag_ids: knownTagIds(),
      };
      if (t.mode === 'edit' && t.item.kind === 'habit') {
        quests.updateHabit(liveHabit(t.item.habit), input);
      } else {
        quests.createHabit(input);
        message = 'Habit added';
      }
    } else if (kind === 'daily') {
      const input: DailyInput = {
        title,
        notes,
        repeat,
        streak_protection: protect,
        tag_ids: knownTagIds(),
      };
      const ok =
        t.mode === 'edit' && t.item.kind === 'task'
          ? quests.updateDaily(liveTask(t.item.task), input)
          : quests.createDaily(input) !== null;
      if (!ok) {
        submitting = false;
        return;
      }
      if (t.mode === 'new') message = 'Daily added';
    } else {
      const input: TodoInput = {
        title,
        notes,
        due_date: dueDate || null,
        priority,
        tag_ids: knownTagIds(),
      };
      if (t.mode === 'edit' && t.item.kind === 'task') {
        quests.updateTodo(liveTask(t.item.task), input);
      } else {
        quests.createTodo(input);
        message = 'To-do added';
      }
    }
    salo.toast(message);
    closeQuestSheet();
  }

  function remove() {
    const t = planUi.sheet;
    if (!t || t.mode !== 'edit') return;
    const item: QuestItem =
      t.item.kind === 'habit'
        ? { kind: 'habit', habit: liveHabit(t.item.habit) }
        : { kind: 'task', task: liveTask(t.item.task) };
    quests.archive(item);
    closeQuestSheet();
  }
</script>

<ModalSheet open={target !== null} title={sheetTitle} onClose={closeQuestSheet}>
  <form class="form" onsubmit={save}>
    {#if !editing}
      <Segmented
        options={KINDS}
        value={kind}
        onChange={(v) => (kind = v as QuestKind)}
        ariaLabel="Quest kind"
      />
    {/if}

    <div>
      <label class="salo-label" for="quest-title">Title</label>
      <input
        id="quest-title"
        class="salo-input"
        type="text"
        maxlength="200"
        autocomplete="off"
        bind:value={title}
      />
    </div>

    <div>
      <label class="salo-label" for="quest-notes">Notes</label>
      <input id="quest-notes" class="salo-input" type="text" autocomplete="off" bind:value={notes} />
    </div>

    {#if kind === 'habit'}
      <div>
        <span class="salo-label">Polarity</span>
        <Segmented
          options={POLARITIES}
          value={polarity}
          onChange={(v) => (polarity = v as HabitPolarity)}
          ariaLabel="Polarity"
        />
      </div>
      <div>
        <span class="salo-label">Reset</span>
        <Segmented
          options={RESETS}
          value={reset}
          onChange={(v) => (reset = v as ResetFrequency)}
          ariaLabel="Reset"
        />
      </div>
    {:else if kind === 'daily'}
      <div>
        <span class="salo-label">Repeat</span>
        <Segmented
          options={REPEATS}
          value={repeat.mode}
          onChange={(v) => (repeat = { ...repeat, mode: v as RepeatMode })}
          ariaLabel="Repeat"
        />
        {#if repeat.mode === 'every_n'}
          <div class="stepper">
            <button
              type="button"
              class="round"
              aria-label="Fewer days"
              disabled={repeat.everyN <= 1}
              onclick={() => setEveryN(repeat.everyN - 1)}
            >
              −
            </button>
            <span class="step-value tabular" aria-live="polite">{repeat.everyN}</span>
            <button
              type="button"
              class="round"
              aria-label="More days"
              disabled={repeat.everyN >= EVERY_N_MAX}
              onclick={() => setEveryN(repeat.everyN + 1)}
            >
              +
            </button>
            <span class="hint">{repeat.everyN === 1 ? 'day' : 'days'}</span>
          </div>
        {:else if repeat.mode === 'weekly'}
          <div class="days" role="group" aria-label="Days">
            {#each MON_FIRST as d (d)}
              <button
                type="button"
                class="day"
                aria-pressed={repeat.days.includes(d)}
                aria-label={DAY_NAME[d]}
                onclick={() => toggleDay(d)}
              >
                {DAY_LETTER[d]}
              </button>
            {/each}
          </div>
          <div class="presets">
            <button type="button" class="salo-btn-secondary preset" onclick={() => setDays([1, 2, 3, 4, 5])}>
              Weekdays
            </button>
            <button type="button" class="salo-btn-secondary preset" onclick={() => setDays([0, 6])}>
              Weekends
            </button>
            <button
              type="button"
              class="salo-btn-secondary preset"
              onclick={() => setDays([0, 1, 2, 3, 4, 5, 6])}
            >
              All
            </button>
          </div>
        {:else}
          <div class="sub-field">
            <label class="salo-label" for="quest-day-of-month">Day of month</label>
            <input
              id="quest-day-of-month"
              class="salo-input"
              type="number"
              inputmode="numeric"
              min="1"
              max="31"
              step="1"
              bind:value={repeat.dayOfMonth}
            />
            {#if repeat.dayOfMonth > 28}
              <p class="hint line">Shorter months use their last day.</p>
            {/if}
          </div>
        {/if}
      </div>
    {:else}
      <div>
        <label class="salo-label" for="quest-due">Due</label>
        <input
          id="quest-due"
          class="salo-input"
          type="date"
          min="1900-01-01"
          max="2200-12-31"
          bind:value={dueDate}
        />
        <div class="due-pills">
          {#each DUE_PILLS as p (p.pill)}
            <button
              type="button"
              class="salo-btn-secondary due-pill text-xs"
              onclick={() => (dueDate = quickDue(p.pill, today) ?? '')}
            >
              {p.label}
            </button>
          {/each}
        </div>
      </div>
      <div>
        <span class="salo-label">Priority</span>
        <Segmented
          options={PRIORITIES}
          value={priority}
          onChange={(v) => (priority = v as TaskPriority)}
          ariaLabel="Priority"
        />
      </div>
    {/if}

    {#if kind !== 'todo'}
      <button
        type="button"
        class="switch-row"
        role="switch"
        aria-checked={protect}
        aria-describedby="quest-protect-hint"
        onclick={() => (protect = !protect)}
      >
        <span class="switch-text">
          <span class="switch-label">Streak protection</span>
          <span class="hint" id="quest-protect-hint">Survives one miss, then recharges after 7 in a row.</span>
        </span>
        <span class="salo-switch" class:on={protect} aria-hidden="true"></span>
      </button>
    {/if}

    <div>
      <label class="salo-label" id="quest-tags-label" for="quest-new-tag">Tags</label>
      {#if salo.tags.length > 0}
        <div class="tags" role="group" aria-labelledby="quest-tags-label">
          {#each salo.tags as tag (tag.id)}
            <button
              type="button"
              class="chip"
              aria-pressed={tagIds.includes(tag.id)}
              onclick={() => toggleTag(tag.id)}
            >
              <span class="pill">{tag.name}</span>
            </button>
          {/each}
        </div>
      {/if}
      <div class="new-tag">
        <input
          id="quest-new-tag"
          class="salo-input"
          type="text"
          maxlength="32"
          autocomplete="off"
          placeholder="New tag"
          bind:value={newTag}
          onkeydown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              addTag();
            }
          }}
        />
        <button type="button" class="salo-btn-secondary tag-add" disabled={!newTag.trim()} onclick={addTag}>
          Add
        </button>
      </div>
    </div>

    <div class="footer">
      {#if editing}
        <button type="button" class="delete" onclick={remove}>Delete</button>
      {/if}
      <button type="submit" class="salo-btn-primary submit" disabled={submitting || !valid}>
        {submitLabel}
      </button>
    </div>
  </form>
</ModalSheet>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding-bottom: 4px;
  }

  .salo-label {
    margin-bottom: 6px;
  }

  .hint {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .hint.line {
    margin: 6px 0 0;
  }

  .sub-field {
    margin-top: 12px;
  }

  .stepper {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
  }

  .round {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex-shrink: 0;
    padding: 0;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: var(--raised);
    color: var(--cream);
    font-family: var(--font-sans);
    font-size: 20px;
    font-weight: 800;
    line-height: 1;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .round:active:not(:disabled) {
    transform: scale(0.97);
  }

  .round:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .step-value {
    min-width: 40px;
    font-size: 17px;
    font-weight: 800;
    text-align: center;
    color: var(--cream);
  }

  /* Seven 44px toggles with 2px gaps: 320px, inside the 326px sheet body at 360px. */
  .days {
    display: flex;
    gap: 2px;
    margin-top: 12px;
  }

  .day {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    flex-shrink: 0;
    padding: 0;
    border: 1px solid var(--hair);
    border-radius: 999px;
    background: var(--well);
    color: color-mix(in srgb, var(--cream) 70%, var(--muted));
    font: inherit;
    font-size: 14px;
    font-weight: 800;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy),
      color var(--ease-cozy);
  }

  .day[aria-pressed='true'] {
    border-color: var(--hair-strong);
    background: var(--raised);
    color: var(--cream);
    box-shadow: var(--shadow-card);
  }

  .presets {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 6px;
    margin-top: 8px;
  }

  .preset,
  .due-pill,
  .tag-add {
    min-height: 44px;
    white-space: nowrap;
  }

  .due-pills {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 6px;
    margin-top: 8px;
  }

  .due-pill {
    min-width: 0;
    padding: 0 4px;
  }

  .day:active,
  .switch-row:active,
  .delete:active {
    transform: scale(0.97);
  }

  .day:focus-visible,
  .switch-row:focus-visible,
  .delete:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .switch-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    min-height: 44px;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--cream);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .switch-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .switch-label {
    font-size: 14px;
    font-weight: 700;
  }

  .switch-row .salo-switch {
    display: block;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    column-gap: 6px;
  }

  /* 44px button around a 36px pill. */
  .chip {
    display: inline-flex;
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

  .new-tag {
    display: flex;
    gap: 8px;
    margin-top: 4px;
  }

  .new-tag .salo-input {
    flex: 1;
  }

  .tag-add {
    flex-shrink: 0;
  }

  .footer {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding-top: 4px;
  }

  .delete {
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

  .submit {
    width: 100%;
    min-height: 44px;
  }
</style>
