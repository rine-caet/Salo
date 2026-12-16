<script lang="ts">
  // Create or edit a milestone: a label, a target weight and an optional target date.
  import { untrack } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { weightStore } from '../../lib/stores/weight.svelte';
  import type { MilestoneDto } from '../../lib/types/weight';
  import { displayToKg, kgToDisplay, MILESTONE_LABEL_MAX, weightBounds, weightInBounds } from '../../lib/weight';
  import ModalSheet from '../ModalSheet.svelte';

  let {
    open,
    milestone,
    onClose,
  }: {
    open: boolean;
    /** null creates a new one. */
    milestone: MilestoneDto | null;
    onClose: () => void;
  } = $props();

  const uid = $props.id();
  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const unit = $derived(imperial ? 'lb' : 'kg');
  const bounds = $derived(weightBounds(imperial));

  let label = $state('');
  let target = $state<number | null>(null);
  let targetShown: number | null = null;
  let date = $state('');
  let submitting = $state(false);

  // Each opening starts from the milestone (or blank for a new one).
  $effect(() => {
    if (!open) return;
    const m = milestone;
    untrack(() => {
      label = m?.label ?? '';
      targetShown = m ? kgToDisplay(m.target_kg, imperial) : null;
      target = targetShown;
      date = m?.target_date ?? '';
      submitting = false;
    });
  });

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (submitting) return;
    const name = label.trim();
    if (name.length < 1 || name.length > MILESTONE_LABEL_MAX) {
      salo.toast(`Name the milestone (up to ${MILESTONE_LABEL_MAX} characters)`);
      return;
    }
    const shown = typeof target === 'number' && Number.isFinite(target) ? target : null;
    // An unchanged pound value keeps its own kg instead of a rounded round trip.
    const kg =
      shown === null
        ? Number.NaN
        : milestone && shown === targetShown
          ? milestone.target_kg
          : displayToKg(shown, imperial);
    if (!weightInBounds(kg)) {
      salo.toast('Enter a target between 25 and 350 kg');
      return;
    }
    const targetDate = date === '' ? null : date;
    submitting = true;
    if (!milestone) {
      if (weightStore.createMilestone({ label: name, target_kg: kg, target_date: targetDate })) {
        salo.toast(`Added ${name}`);
        onClose();
      } else {
        submitting = false;
      }
      return;
    }
    const patch: { label?: string; target_kg?: number; target_date?: string | null } = {};
    if (name !== milestone.label) patch.label = name;
    if (kg !== milestone.target_kg) patch.target_kg = kg;
    if (targetDate !== milestone.target_date) patch.target_date = targetDate;
    if (Object.keys(patch).length > 0) {
      weightStore.updateMilestone(milestone, patch);
      salo.toast(`Updated ${name}`);
    }
    onClose();
  }

  function remove() {
    if (milestone) weightStore.deleteMilestone(milestone);
    onClose();
  }
</script>

<ModalSheet {open} title={milestone ? 'Edit milestone' : 'New milestone'} {onClose}>
  <form class="form" onsubmit={save} novalidate>
    <div class="field">
      <label class="salo-label" for="{uid}-label">Label</label>
      <input
        id="{uid}-label"
        class="salo-input"
        type="text"
        maxlength={MILESTONE_LABEL_MAX}
        placeholder="Halfway there"
        bind:value={label}
      />
    </div>

    <div class="field">
      <label class="salo-label" for="{uid}-kg">Target weight ({unit})</label>
      <input
        id="{uid}-kg"
        class="salo-input num tabular"
        type="number"
        inputmode="decimal"
        min={bounds.min}
        max={bounds.max}
        step="0.1"
        bind:value={target}
      />
    </div>

    <div class="field">
      <label class="salo-label" for="{uid}-date">Target date (optional)</label>
      <div class="date-row">
        <input id="{uid}-date" class="salo-input tabular" type="date" bind:value={date} />
        {#if date !== ''}
          <button type="button" class="clear" onclick={() => (date = '')}>Clear</button>
        {/if}
      </div>
    </div>

    {#if milestone}
      <button type="button" class="delete" onclick={remove}>Delete</button>
    {/if}
    <button type="submit" class="salo-btn-primary save" disabled={submitting}>Save</button>
  </form>
</ModalSheet>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .salo-input {
    min-height: 44px;
  }

  .num {
    -moz-appearance: textfield;
    appearance: textfield;
  }

  .num::-webkit-inner-spin-button,
  .num::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }

  .date-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .clear {
    flex-shrink: 0;
    min-width: 44px;
    min-height: 44px;
    padding: 0 8px;
    border: none;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 13.5px;
    font-weight: 700;
    text-decoration: underline;
    text-decoration-color: var(--hair-strong);
    text-underline-offset: 4px;
    cursor: pointer;
  }

  .clear:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
    border-radius: 6px;
  }

  /* Terracotta ghost pill: the sheet's only destructive action. */
  .delete {
    align-self: flex-start;
    min-height: 44px;
    padding: 0 18px;
    border: 1px solid color-mix(in srgb, var(--terra) 45%, transparent);
    border-radius: 999px;
    background: transparent;
    color: var(--terra-ink);
    font: inherit;
    font-size: 13.5px;
    font-weight: 800;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .delete:active {
    transform: scale(0.97);
  }

  .delete:focus-visible {
    outline: 2px solid var(--terra-ink);
    outline-offset: 2px;
  }

  .save {
    width: 100%;
    min-height: 44px;
  }
</style>
