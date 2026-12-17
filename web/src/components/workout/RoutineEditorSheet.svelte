<script lang="ts">
  // Make or edit a routine (spec 8.3): its name, its weekly days (warning about days another
  // routine claims too), and its exercises, reordered by drag or by the up and down buttons.
  // Existing exercises keep their ids, so sessions keep their links. Delete sits behind a confirm.
  import { tick, untrack } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import type { RoutineExerciseInput } from '../../lib/types/workouts';
  import { LB_PER_KG } from '../../lib/units';
  import {
    clampExercise,
    clashWeekdays,
    cleanName,
    defaultShortName,
    loadValue,
    moveItem,
    routinePatch,
    toggleWeekday,
    WEEKDAY_NAME,
    WORKOUT_LIMITS,
  } from '../../lib/workout';
  import ModalSheet from '../ModalSheet.svelte';
  import IconButton from './IconButton.svelte';
  import WeekdayPills from './WeekdayPills.svelte';

  /** `routineId` null makes a new routine. */
  let {
    open,
    routineId,
    onClose,
  }: { open: boolean; routineId: string | null; onClose: () => void } = $props();

  /**
   * One exercise as typed. `saved` holds its values as opened: an emptied field falls back to
   * them, and an untouched weight keeps its stored kg rather than the rounded value shown.
   */
  interface Block {
    id: string;
    name: string;
    sets: number | null;
    reps: number | null;
    weight: number | null;
    rest: number | null;
    saved: { sets: number; reps: number; rest: number; kg: number; shown: number };
  }

  const uid = $props.id();
  const L = WORKOUT_LIMITS;

  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const unit = $derived(imperial ? 'lb' : 'kg');
  const maxWeight = $derived(Number(loadValue(L.weightMaxKg, imperial)));

  let editingId = $state<string | null>(null);
  let name = $state('');
  let shortName = $state('');
  /** True once the short name was typed, so it stops following the name. */
  let shortEdited = $state(false);
  let weekdays = $state<number[]>([]);
  let blocks = $state<Block[]>([]);
  let confirming = $state(false);
  let submitting = $state(false);
  /** The id of the block being dragged by its handle. */
  let dragging = $state<string | null>(null);
  /** Ends the drag in progress, if any: drops its window listeners. */
  let endDrag: (() => void) | null = null;
  let listEl: HTMLOListElement | undefined = $state();

  function block(
    id: string,
    name: string,
    sets: number,
    reps: number,
    kg: number,
    rest: number,
  ): Block {
    const shown = Number(loadValue(kg, imperial));
    return { id, name, sets, reps, weight: shown, rest, saved: { sets, reps, rest, kg, shown } };
  }

  const newBlock = () =>
    block(crypto.randomUUID(), '', 3, 8, 0, salo.preferences.default_rest_sec);

  // Fill the form each time the sheet opens. A new routine starts with one empty exercise.
  $effect(() => {
    if (!open) return;
    const id = routineId;
    untrack(() => {
      const r = id === null ? undefined : workouts.routines.find((x) => x.id === id);
      editingId = r?.id ?? null;
      name = r?.name ?? '';
      shortName = r?.short_name ?? '';
      shortEdited = r !== undefined;
      weekdays = r ? [...r.weekdays] : [];
      blocks = r
        ? [...r.exercises]
            .sort((a, b) => a.position - b.position)
            .map((e) => block(e.id, e.name, e.target_sets, e.target_reps, e.weight_kg, e.rest_sec))
        : [newBlock()];
      confirming = false;
      submitting = false;
    });
    // Closing the sheet (or leaving the page) mid-drag ends the drag; so does reopening.
    return () => endDrag?.();
  });

  /** Short names of the other active routines. */
  const takenShort = $derived(
    workouts.routines.filter((r) => r.id !== editingId && !r.archived).map((r) => r.short_name),
  );
  $effect(() => {
    if (open && !shortEdited) shortName = defaultShortName(name, takenShort);
  });
  const shortClash = $derived(shortName.trim() !== '' && takenShort.includes(shortName.trim()));

  const clashes = $derived(
    clashWeekdays(workouts.routines, editingId, name.trim() || 'This routine', weekdays),
  );

  /** `A`, `A and B`, `A, B and C`. */
  function listNames(names: string[]): string {
    return names.length < 2 ? (names[0] ?? '') : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`;
  }

  /** Focus a control in the list after the blocks re-render. */
  async function focusAfterRender(selector: string, fallback?: string) {
    await tick();
    const find = (s: string) => listEl?.querySelector<HTMLElement>(s);
    const el = find(selector);
    (el && !(el as HTMLButtonElement).disabled ? el : fallback ? find(fallback) : el)?.focus();
  }

  function moveBlock(i: number, dir: -1 | 1) {
    const id = blocks[i]?.id;
    if (!id) return;
    blocks = moveItem(blocks, i, i + dir);
    // A moved block can drop keyboard focus: keep it on the button, or its partner at an end.
    void focusAfterRender(`[data-move="${id}:${dir}"]`, `[data-move="${id}:${-dir}"]`);
  }

  function removeBlock(i: number) {
    blocks = blocks.filter((_, k) => k !== i);
  }

  function addBlock() {
    const b = newBlock();
    blocks = [...blocks, b];
    void focusAfterRender(`[data-name="${b.id}"]`);
  }

  /*
   * Drag by the handle: the block swaps with a neighbour once the pointer crosses its midpoint.
   * The pointer is followed on `window`, not through pointer capture on the handle: a swap can
   * re-insert the dragged <li>, and Chromium drops capture from a node that leaves the document,
   * which would end the drag after one step.
   */
  function dragStart(e: PointerEvent, id: string) {
    if (e.pointerType === 'mouse' && e.button !== 0) return;
    e.preventDefault();
    endDrag?.();
    const pointer = e.pointerId;
    const move = (ev: PointerEvent) => {
      if (ev.pointerId !== pointer) return;
      // A mouse whose release went unseen (outside the window) only hovers now.
      if (ev.buttons === 0) endDrag?.();
      else dragTo(ev.clientY);
    };
    const end = (ev: PointerEvent) => {
      if (ev.pointerId === pointer) endDrag?.();
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', end);
    window.addEventListener('pointercancel', end);
    dragging = id;
    endDrag = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', end);
      window.removeEventListener('pointercancel', end);
      endDrag = null;
      dragging = null;
    };
  }

  function dragTo(y: number) {
    if (dragging === null || !listEl) return;
    const from = blocks.findIndex((b) => b.id === dragging);
    if (from < 0) return;
    const items = [...listEl.children] as HTMLElement[];
    const mid = (k: number) => {
      const r = items[k].getBoundingClientRect();
      return r.top + r.height / 2;
    };
    let to = from;
    while (to > 0 && y < mid(to - 1)) to -= 1;
    if (to === from) while (to < items.length - 1 && y > mid(to + 1)) to += 1;
    if (to !== from) blocks = moveItem(blocks, from, to);
  }

  const num = (v: number | null | undefined, fallback: number) =>
    typeof v === 'number' && Number.isFinite(v) ? v : fallback;

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (submitting) return;
    const exercises: RoutineExerciseInput[] = [];
    for (const b of blocks) {
      const shown = num(b.weight, b.saved.shown);
      const ex = clampExercise({
        id: b.id,
        name: b.name,
        target_sets: num(b.sets, b.saved.sets),
        target_reps: num(b.reps, b.saved.reps),
        weight_kg: shown === b.saved.shown ? b.saved.kg : imperial ? shown / LB_PER_KG : shown,
        rest_sec: num(b.rest, b.saved.rest),
      });
      if (!ex) {
        salo.toast('Give every exercise a name');
        return;
      }
      exercises.push(ex);
    }
    if (shortClash) {
      salo.toast('Another routine already uses this short name');
      return;
    }
    const clean = cleanName(name);
    if (clean === null || exercises.length === 0) {
      salo.toast('Add a name and at least one exercise');
      return;
    }
    submitting = true;
    const draft = { name: clean, short_name: shortName.trim() || defaultShortName(clean, takenShort), weekdays: $state.snapshot(weekdays), exercises };
    if (editingId === null) {
      workouts.createRoutine(draft);
    } else {
      const routine = workouts.routines.find((r) => r.id === editingId);
      const patch = routine ? routinePatch($state.snapshot(routine), draft) : {};
      if (Object.keys(patch).length > 0) workouts.updateRoutine(editingId, patch);
    }
    onClose();
  }

  function remove() {
    if (editingId === null) return;
    workouts.deleteRoutine(editingId);
    onClose();
  }
</script>

<ModalSheet {open} title={editingId === null ? 'New routine' : 'Edit routine'} {onClose}>
  <form class="form" onsubmit={save}>
    <div class="field">
      <label class="salo-label" for="{uid}-name">Name</label>
      <input
        id="{uid}-name"
        class="salo-input"
        type="text"
        maxlength={15}
        autocomplete="off"
        placeholder="Routine name"
        bind:value={name}
      />
    </div>

    <div class="field">
      <label class="salo-label" for="{uid}-short">Short name</label>
      <input
        id="{uid}-short"
        class="salo-input"
        type="text"
        maxlength={5}
        autocomplete="off"
        aria-invalid={shortClash}
        aria-describedby={shortClash ? `${uid}-short-err` : undefined}
        value={shortName}
        oninput={(e) => {
          shortName = e.currentTarget.value;
          shortEdited = true;
        }}
      />
      {#if shortClash}
        <p id="{uid}-short-err" class="error" role="alert">Another routine already uses this short name</p>
      {/if}
    </div>

    <div class="field">
      <span class="salo-label" aria-hidden="true">Days</span>
      <WeekdayPills
        days={weekdays}
        label="Days"
        onToggle={(d) => (weekdays = toggleWeekday(weekdays, d))}
      />
      {#each clashes as c (c.weekday)}
        <p class="note">
          {WEEKDAY_NAME[c.weekday]} is also {listNames(c.others)}. {c.winner} comes first in your list.
        </p>
      {/each}
    </div>

    <div class="field">
      <span class="salo-label" id="{uid}-exercises">Exercises</span>
      <ol class="blocks" aria-labelledby="{uid}-exercises" bind:this={listEl}>
        {#each blocks as b, i (b.id)}
          <li class="block" class:dragging={dragging === b.id}>
            <div class="name-row">
              <div
                class="handle"
                aria-hidden="true"
                onpointerdown={(e) => dragStart(e, b.id)}
                ontouchstart={(e) => e.stopPropagation()}
              >
                <span></span><span></span><span></span>
              </div>
              <label class="sr-only" for="{uid}-{b.id}-name">Exercise {i + 1}</label>
              <input
                id="{uid}-{b.id}-name"
                data-name={b.id}
                class="salo-input grow"
                type="text"
                maxlength={L.nameMax}
                autocomplete="off"
                placeholder="Exercise name"
                bind:value={b.name}
              />
              <IconButton
                icon="chevron-right"
                upward
                label="Move up"
                data-move="{b.id}:-1"
                disabled={i === 0}
                onclick={() => moveBlock(i, -1)}
              />
              <IconButton
                icon="chevron-down"
                label="Move down"
                data-move="{b.id}:1"
                disabled={i === blocks.length - 1}
                onclick={() => moveBlock(i, 1)}
              />
              <IconButton icon="close" label="Remove exercise" onclick={() => removeBlock(i)} />
            </div>
            <div class="grid">
              <div class="field">
                <label class="salo-label" for="{uid}-{b.id}-sets">Sets</label>
                <input
                  id="{uid}-{b.id}-sets"
                  class="salo-input salo-num"
                  type="number"
                  inputmode="numeric"
                  min={L.setsMin}
                  max={L.setsMax}
                  step="1"
                  bind:value={b.sets}
                />
              </div>
              <div class="field">
                <label class="salo-label" for="{uid}-{b.id}-reps">Reps</label>
                <input
                  id="{uid}-{b.id}-reps"
                  class="salo-input salo-num"
                  type="number"
                  inputmode="numeric"
                  min={L.targetRepsMin}
                  max={L.targetRepsMax}
                  step="1"
                  bind:value={b.reps}
                />
              </div>
              <div class="field">
                <label class="salo-label" for="{uid}-{b.id}-weight">{unit}</label>
                <input
                  id="{uid}-{b.id}-weight"
                  class="salo-input salo-num"
                  type="number"
                  inputmode="decimal"
                  min="0"
                  max={maxWeight}
                  step="any"
                  bind:value={b.weight}
                />
              </div>
              <div class="field">
                <label class="salo-label" for="{uid}-{b.id}-rest">Rest s</label>
                <input
                  id="{uid}-{b.id}-rest"
                  class="salo-input salo-num"
                  type="number"
                  inputmode="numeric"
                  min="0"
                  max={L.restMaxSec}
                  step="1"
                  bind:value={b.rest}
                />
              </div>
            </div>
          </li>
        {/each}
      </ol>
      <button type="button" class="salo-btn-secondary pill add" onclick={addBlock}>
        + Add exercise
      </button>
    </div>

    {#if editingId !== null}
      {#if confirming}
        <div class="confirm">
          <p class="note grow">Past sessions keep their copy.</p>
          <button type="button" class="salo-btn-secondary confirm-delete" onclick={remove}>Delete</button>
        </div>
      {:else}
        <button type="button" class="delete" onclick={() => (confirming = true)}>Delete routine</button>
      {/if}
    {/if}

    <button type="submit" class="salo-btn-primary save" disabled={submitting}>Save routine</button>
  </form>
</ModalSheet>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .field .salo-label {
    white-space: nowrap;
  }


  .error {
    margin: 0;
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--rose);
  }

  .note {
    margin: 0;
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
  }

  .grow {
    flex: 1;
    min-width: 0;
  }

  .blocks {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .block {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 6px;
    border-radius: var(--r-well);
  }

  .block + .block {
    border-top: 1px solid var(--hair);
  }

  .block.dragging {
    background: var(--raised);
    box-shadow: var(--shadow-card);
  }

  .name-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  /* Three hairline bars drawn in CSS. Pointer only: the up and down buttons do the same. */
  .handle {
    position: relative;
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    gap: 4px;
    width: 36px;
    height: 44px;
    cursor: grab;
    touch-action: none;
    user-select: none;
  }

  .handle::after {
    content: '';
    position: absolute;
    inset: 0 -4px;
  }

  .handle span {
    display: block;
    width: 16px;
    height: 2px;
    border-radius: 999px;
    background: var(--muted);
  }

  .dragging .handle {
    cursor: grabbing;
  }

  /* Four narrow fields that still fit one row at 360px; the weight's values run longest. */
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) minmax(0, 1.4fr) minmax(0, 1fr);
    gap: 8px;
  }

  .grid .salo-input {
    padding: 10px 8px;
  }

  .pill {
    position: relative;
    align-self: flex-start;
    min-height: 36px;
    margin-top: 4px;
    padding: 0 14px;
    white-space: nowrap;
  }

  .pill::after {
    content: '';
    position: absolute;
    inset: -5px -1px;
  }

  .pill:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .delete {
    align-self: flex-start;
    min-height: 44px;
    padding: 0 4px;
    border: none;
    background: transparent;
    color: var(--terra-ink);
    font: inherit;
    font-size: 14px;
    font-weight: 800;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .delete:active {
    transform: scale(0.97);
  }

  .delete:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .confirm {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .confirm-delete {
    flex-shrink: 0;
    min-height: 44px;
    padding: 0 18px;
    color: var(--terra-ink);
  }

  .confirm-delete:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .save {
    width: 100%;
    min-height: 44px;
  }
</style>
