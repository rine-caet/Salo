<script lang="ts">
  import { salo } from '../lib/state.svelte';
  import type { HabitDto, HabitPolarity, RecurrenceRule, TaskDto } from '../lib/types';
  import { todayIsoDate } from '../lib/units';
  import ModalSheet from './ModalSheet.svelte';

  let {
    open,
    initialDate = null,
    initialKind = 'todo',
    editHabit = null,
    editTask = null,
    onClose,
  }: {
    open: boolean;
    initialDate?: string | null;
    initialKind?: 'todo' | 'daily' | 'habit';
    editHabit?: HabitDto | null;
    editTask?: TaskDto | null;
    onClose: () => void;
  } = $props();

  const WEEKDAYS_MON = [
    { label: 'Mon', dow: 1 },
    { label: 'Tue', dow: 2 },
    { label: 'Wed', dow: 3 },
    { label: 'Thu', dow: 4 },
    { label: 'Fri', dow: 5 },
    { label: 'Sat', dow: 6 },
    { label: 'Sun', dow: 0 },
  ];

  const TAG_COLORS = ['#b34040', '#ab5807', '#306c4c', '#7d2b2b', '#6b4c6e', '#2e6a63'];

  let kind = $state<'todo' | 'daily' | 'habit'>('todo');
  let title = $state('');
  let notes = $state('');
  let dueDate = $state(todayIsoDate());
  let noDeadline = $state(false);
  let recurrenceMode = $state<'daily' | 'mwf' | 'custom' | 'weekly' | 'monthly'>('daily');
  let customDays = $state<number[]>([1, 3, 5]);
  let polarity = $state<HabitPolarity>('both');
  let selectedTagIds = $state<string[]>([]);

  let newTagOpen = $state(false);
  let newTagName = $state('');
  let newTagColor = $state('#7d2b2b');
  let confirmDelete = $state(false);
  let lastSessionKey = '';

  const isEditing = $derived(Boolean(editHabit || editTask));

  function detectRecurrenceMode(
    rule: RecurrenceRule | null,
  ): { mode: 'daily' | 'mwf' | 'custom' | 'weekly' | 'monthly'; days: number[] } {
    if (!rule || rule.type === 'daily' || rule.type === 'interval_days') {
      return { mode: 'daily', days: [1, 3, 5] };
    }
    if (rule.type === 'weekly') return { mode: 'weekly', days: [1, 3, 5] };
    if (rule.type === 'monthly') return { mode: 'monthly', days: [1, 3, 5] };
    const sorted = [...rule.days].sort((a, b) => a - b);
    if (sorted.length === 3 && sorted[0] === 1 && sorted[1] === 3 && sorted[2] === 5) {
      return { mode: 'mwf', days: sorted };
    }
    return { mode: 'custom', days: sorted.length > 0 ? sorted : [1, 3, 5] };
  }

  $effect(() => {
    if (!open) {
      lastSessionKey = '';
      return;
    }
    const key = editHabit
      ? `h:${editHabit.id}`
      : editTask
        ? `t:${editTask.id}`
        : `new:${initialKind}:${initialDate ?? ''}`;
    if (key === lastSessionKey) return;
    lastSessionKey = key;

    confirmDelete = false;
    newTagOpen = false;
    newTagName = '';

    if (editHabit) {
      kind = 'habit';
      title = editHabit.title;
      notes = editHabit.notes ?? '';
      polarity = editHabit.polarity;
      selectedTagIds = [];
    } else if (editTask) {
      kind = editTask.kind;
      title = editTask.title;
      notes = editTask.notes ?? '';
      dueDate = editTask.due_date || todayIsoDate();
      noDeadline = editTask.due_date === null;
      const rec = detectRecurrenceMode(editTask.recurrence);
      recurrenceMode = rec.mode;
      customDays = rec.days;
      selectedTagIds = editTask.tags.map((t) => t.id);
    } else {
      kind = initialKind;
      title = '';
      notes = '';
      dueDate = initialDate || todayIsoDate();
      noDeadline = false;
      recurrenceMode = 'daily';
      customDays = [1, 3, 5];
      polarity = 'both';
      selectedTagIds = [];
    }
  });

  const hasRemindTag = $derived(
    selectedTagIds.some((id) => {
      const t = salo.tags.find((tag) => tag.id === id);
      const name = t?.name.toLowerCase();
      return name === 'urgent' || name === 'important';
    }),
  );

  const showReminderBanner = $derived(
    kind === 'todo' && !noDeadline && Boolean(dueDate) && hasRemindTag,
  );

  function toggleTagId(id: string) {
    if (selectedTagIds.includes(id)) {
      selectedTagIds = selectedTagIds.filter((x) => x !== id);
    } else {
      selectedTagIds = [...selectedTagIds, id];
    }
  }

  function toggleCustomDay(dow: number) {
    if (customDays.includes(dow)) {
      if (customDays.length > 1) {
        customDays = customDays.filter((d) => d !== dow);
      }
    } else {
      customDays = [...customDays, dow];
    }
  }

  function handleCreateTag() {
    const clean = newTagName.trim();
    if (!clean) return;
    const created = salo.createTagLocal(clean, newTagColor);
    if (!selectedTagIds.includes(created.id)) {
      selectedTagIds = [...selectedTagIds, created.id];
    }
    newTagName = '';
    newTagOpen = false;
    salo.toast(`Tag #${created.name} added`);
  }

  function buildRecurrenceRule(): RecurrenceRule {
    const refIso = dueDate || initialDate || todayIsoDate();
    const [y, m, d] = refIso.split('-').map(Number);
    const dt = new Date(y, (m || 1) - 1, d || 1);
    switch (recurrenceMode) {
      case 'mwf':
        return { type: 'weekdays', days: [1, 3, 5] };
      case 'custom':
        return { type: 'weekdays', days: [...customDays] };
      case 'weekly':
        return { type: 'weekly', weekday: dt.getDay() };
      case 'monthly':
        return { type: 'monthly', day_of_month: dt.getDate() };
      default:
        return { type: 'daily' };
    }
  }

  function submitQuest(e: Event) {
    e.preventDefault();
    const cleanTitle = title.trim();
    if (!cleanTitle) return;

    if (editHabit) {
      salo.updateHabitLocal(editHabit.id, {
        title: cleanTitle,
        notes: notes.trim() || null,
        polarity,
      });
      salo.toast('Habit updated');
      onClose();
      return;
    }

    if (editTask) {
      salo.updateTaskLocal(editTask.id, {
        title: cleanTitle,
        notes: notes.trim() || null,
        due_date: editTask.kind === 'todo' ? (noDeadline ? null : dueDate || null) : null,
        recurrence: editTask.kind === 'daily' ? buildRecurrenceRule() : null,
        tag_ids: selectedTagIds,
      });
      salo.toast('Quest updated');
      onClose();
      return;
    }

    if (kind === 'habit') {
      salo.createHabitLocal({
        title: cleanTitle,
        notes: notes.trim() || null,
        polarity,
      });
      salo.toast('Habit added');
    } else if (kind === 'daily') {
      salo.createTaskLocal({
        kind: 'daily',
        title: cleanTitle,
        notes: notes.trim() || null,
        due_date: null,
        recurrence: buildRecurrenceRule(),
        tag_ids: selectedTagIds,
      });
      salo.toast('Daily added');
    } else {
      const targetDue = noDeadline ? null : dueDate || null;
      salo.createTaskLocal({
        kind: 'todo',
        title: cleanTitle,
        notes: notes.trim() || null,
        due_date: targetDue,
        recurrence: null,
        tag_ids: selectedTagIds,
      });
      salo.toast(targetDue ? `To-Do scheduled for ${targetDue}` : 'Added to No-deadline To-Dos');
    }
    onClose();
  }

  function handleDelete() {
    if (!confirmDelete) {
      confirmDelete = true;
      return;
    }
    if (editHabit) {
      salo.deleteHabitLocal(editHabit.id);
      salo.toast('Habit deleted');
    } else if (editTask) {
      salo.deleteTaskLocal(editTask.id);
      salo.toast('Quest deleted');
    }
    onClose();
  }

  const modalTitle = $derived(
    editHabit
      ? 'Edit Habit'
      : editTask
        ? editTask.kind === 'daily'
          ? 'Edit Daily'
          : 'Edit To-Do'
        : 'Add New Quest',
  );
</script>

<ModalSheet {open} title={modalTitle} {onClose}>
  {#if !isEditing}
    <div class="mb-3 grid grid-cols-3 gap-1 rounded-xl border border-[var(--border)] bg-[var(--bg-input)] p-1">
      <button
        type="button"
        onclick={() => (kind = 'todo')}
        class="rounded-lg py-1.5 text-xs font-bold transition {kind === 'todo'
          ? 'bg-[var(--bg-card-2)] text-[var(--accent)] shadow-xs'
          : 'text-[var(--text-muted)]'}"
      >
        To-Do
      </button>
      <button
        type="button"
        onclick={() => (kind = 'daily')}
        class="rounded-lg py-1.5 text-xs font-bold transition {kind === 'daily'
          ? 'bg-[var(--bg-card-2)] text-[var(--accent)] shadow-xs'
          : 'text-[var(--text-muted)]'}"
      >
        Daily
      </button>
      <button
        type="button"
        onclick={() => (kind = 'habit')}
        class="rounded-lg py-1.5 text-xs font-bold transition {kind === 'habit'
          ? 'bg-[var(--bg-card-2)] text-[var(--accent)] shadow-xs'
          : 'text-[var(--text-muted)]'}"
      >
        Habit
      </button>
    </div>
  {/if}

  <form class="space-y-3" onsubmit={submitQuest}>
    <div>
      <label class="salo-label" for="quest-title-input">Title</label>
      <input
        id="quest-title-input"
        class="salo-input"
        type="text"
        bind:value={title}
        placeholder={kind === 'todo'
          ? 'e.g., Pay electric bill or buy groceries'
          : kind === 'daily'
            ? 'e.g., Stretch for 10 mins'
            : 'e.g., Drink water before coffee'}
        required
      />
    </div>

    <div>
      <label class="salo-label" for="quest-notes-input">Notes (optional)</label>
      <input
        id="quest-notes-input"
        class="salo-input"
        type="text"
        bind:value={notes}
        placeholder="Extra details..."
      />
    </div>

    {#if kind === 'todo'}
      <div>
        <span class="salo-label">Deadline</span>
        <div class="flex items-center gap-2">
          <input
            type="date"
            class="salo-input min-w-0 flex-1 font-medium text-[var(--text)] disabled:text-[var(--text-dim)] disabled:opacity-45"
            bind:value={dueDate}
            disabled={noDeadline}
          />
          <button
            type="button"
            onclick={() => {
              noDeadline = !noDeadline;
              if (!noDeadline && !dueDate) {
                dueDate = todayIsoDate();
              }
            }}
            class="shrink-0 rounded-full border px-3 py-2 text-xs font-semibold transition focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] {noDeadline
              ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
              : 'border-[var(--border)]/70 bg-transparent text-[var(--text-dim)] hover:border-[var(--border)] hover:text-[var(--text-muted)]'}"
          >
            No deadline
          </button>
        </div>
      </div>
    {:else if kind === 'daily'}
      <div>
        <span class="salo-label">Repeat Schedule</span>
        <div class="flex flex-wrap gap-1.5">
          {#each [
            ['daily', 'Every day'],
            ['mwf', 'Mon / Wed / Fri'],
            ['custom', 'Custom days'],
            ['weekly', 'Weekly'],
            ['monthly', 'Monthly'],
          ] as [modeKey, modeLabel]}
            <button
              type="button"
              onclick={() => (recurrenceMode = modeKey as typeof recurrenceMode)}
              class="rounded-full border px-3 py-1.5 text-xs font-semibold transition {recurrenceMode === modeKey
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
            >
              {modeLabel}
            </button>
          {/each}
        </div>
        {#if recurrenceMode === 'custom'}
          <div class="mt-2 grid grid-cols-7 gap-1">
            {#each WEEKDAYS_MON as wd}
              <button
                type="button"
                onclick={() => toggleCustomDay(wd.dow)}
                class="rounded-lg border py-1.5 text-[11px] font-bold transition {customDays.includes(wd.dow)
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
              >
                {wd.label}
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {:else}
      <div>
        <span class="salo-label">Habit Polarity</span>
        <div class="flex flex-wrap gap-1.5">
          {#each [
            ['positive', '+ Positive only'],
            ['negative', '- Negative only'],
            ['both', '± Both'],
          ] as [polKey, polLabel]}
            <button
              type="button"
              onclick={() => (polarity = polKey as HabitPolarity)}
              class="rounded-full border px-3 py-1.5 text-xs font-semibold transition {polarity === polKey
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
            >
              {polLabel}
            </button>
          {/each}
        </div>
      </div>
    {/if}

    {#if kind !== 'habit'}
      <div>
        <div class="mb-1.5 flex items-center justify-between">
          <span class="salo-label mb-0">Tags</span>
          <button
            type="button"
            onclick={() => (newTagOpen = !newTagOpen)}
            class="rounded-full px-2 py-0.5 text-xs font-semibold text-[var(--accent)] transition hover:bg-[var(--accent-soft)] focus:outline-none focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)]"
          >
            {newTagOpen ? 'Cancel tag' : '+ New tag'}
          </button>
        </div>

        <div class="flex flex-wrap gap-1.5">
          {#each salo.tags as tag}
            {@const selected = selectedTagIds.includes(tag.id)}
            <button
              type="button"
              onclick={() => toggleTagId(tag.id)}
              class="rounded-full border px-2.5 py-1 text-xs font-semibold transition"
              style={selected
                ? `border-color: ${tag.color_hex}; background: ${tag.color_hex}24; color: ${tag.color_hex};`
                : 'border-color: var(--border); background: var(--bg-input); color: var(--text-muted);'}
            >
              #{tag.name}
            </button>
          {/each}
        </div>

        {#if newTagOpen}
          <div class="mt-2 space-y-2 rounded-xl border border-[var(--border)] bg-[var(--bg-card)] p-2.5">
            <div class="flex gap-2">
              <input
                type="text"
                class="salo-input min-w-0 flex-1 py-1.5 text-xs"
                bind:value={newTagName}
                placeholder="Tag name (e.g., errands)"
              />
              <button
                type="button"
                disabled={!newTagName.trim()}
                onclick={handleCreateTag}
                class="salo-btn-primary shrink-0 whitespace-nowrap px-3 py-1.5 text-xs disabled:opacity-50"
              >
                Add
              </button>
            </div>
            <div class="flex items-center gap-2">
              <span class="text-[11px] text-[var(--text-dim)]">Color:</span>
              {#each TAG_COLORS as c}
                <button
                  type="button"
                  aria-label={`Color ${c}`}
                  onclick={() => (newTagColor = c)}
                  class="h-5 w-5 rounded-full border-2 transition"
                  style="background: {c}; border-color: {newTagColor === c ? '#ffffff' : 'transparent'};"
                ></button>
              {/each}
            </div>
          </div>
        {/if}
      </div>
    {/if}

    {#if showReminderBanner}
      <div class="flex items-center gap-2 rounded-xl border border-[var(--rose)]/35 bg-[var(--rose-soft)] px-3 py-2 text-xs font-semibold text-[var(--rose)]">
        <span>7-day reminder enabled for #urgent / #important</span>
      </div>
    {/if}

    <div class="flex items-center justify-between gap-2 pt-1">
      {#if isEditing}
        <button
          type="button"
          onclick={handleDelete}
          class="rounded-xl border px-3 py-2 text-xs font-bold transition {confirmDelete
            ? 'border-[var(--rose)] bg-[var(--rose)] text-white'
            : 'border-[var(--rose)]/40 bg-[var(--rose-soft)] text-[var(--rose)]'}"
        >
          {confirmDelete ? 'Confirm Delete' : 'Delete'}
        </button>
      {:else}
        <span></span>
      {/if}

      <div class="flex gap-2">
        <button type="button" class="salo-btn-secondary px-4 py-2 text-xs" onclick={onClose}>
          Cancel
        </button>
        <button type="submit" class="salo-btn-primary px-4 py-2 text-xs">
          {isEditing
            ? 'Save Changes'
            : `Create ${kind === 'todo' ? 'To-Do' : kind === 'daily' ? 'Daily' : 'Habit'}`}
        </button>
      </div>
    </div>
  </form>
</ModalSheet>
