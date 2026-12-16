<script lang="ts">
  // Edit one date's weigh-in: weight, date and note. Older entries logged the same date (from
  // before one-per-date) are listed so they can be deleted. Mounted per row.
  import { untrack } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { currentDay } from '../../lib/stores/today.svelte';
  import { weightStore } from '../../lib/stores/weight.svelte';
  import type { WeightPoint } from '../../lib/types/weight';
  import { formatWeight } from '../../lib/units';
  import { dayLabel, displayToKg, kgToDisplay, weightBounds, weightInBounds } from '../../lib/weight';
  import ModalSheet from '../ModalSheet.svelte';

  let { point, onClose }: { point: WeightPoint; onClose: () => void } = $props();

  const uid = $props.id();
  const today = $derived(currentDay.value);
  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const unit = $derived(imperial ? 'lb' : 'kg');
  const bounds = $derived(weightBounds(imperial));

  const entry = untrack(() => point.entry);
  const startShown = untrack(() => kgToDisplay(entry.weight_kg, imperial));
  let weight = $state<number | null>(startShown);
  let date = $state(entry.logged_date);
  let note = $state(entry.note ?? '');
  let submitting = $state(false);

  /** The same date as the store has it now, so deleting an older entry drops its row at once. */
  const older = $derived(weightStore.points.find((p) => p.entry.id === entry.id)?.older ?? []);

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (submitting) return;
    const shown = typeof weight === 'number' && Number.isFinite(weight) ? weight : null;
    // An unchanged pound value keeps its own kg instead of a rounded round trip.
    const kg = shown === null ? Number.NaN : shown === startShown ? entry.weight_kg : displayToKg(shown, imperial);
    if (!weightInBounds(kg)) {
      salo.toast('Enter a weight between 25 and 350 kg');
      return;
    }
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date)) {
      salo.toast('Choose a date');
      return;
    }
    const patch: { weight_kg?: number; logged_date?: string; note?: string } = {};
    if (kg !== entry.weight_kg) patch.weight_kg = kg;
    if (date !== entry.logged_date) patch.logged_date = date;
    if (note.trim() !== (entry.note ?? '')) patch.note = note.trim();
    if (Object.keys(patch).length === 0) {
      onClose();
      return;
    }
    submitting = true;
    if (!weightStore.updateWeight(entry, patch)) {
      submitting = false;
      return;
    }
    salo.toast(`Saved ${formatWeight(kg, imperial)} · ${dayLabel(date, today, true)}`);
    onClose();
  }

  function remove() {
    weightStore.deleteWeight(entry);
    onClose();
  }
</script>

<ModalSheet open={true} title={dayLabel(entry.logged_date, today, true)} {onClose}>
  <form class="form" onsubmit={save} novalidate>
    <div class="pair">
      <div class="field">
        <label class="salo-label" for="{uid}-kg">Weight ({unit})</label>
        <input
          id="{uid}-kg"
          class="salo-input num tabular"
          type="number"
          inputmode="decimal"
          min={bounds.min}
          max={bounds.max}
          step="0.1"
          bind:value={weight}
        />
      </div>
      <div class="field">
        <label class="salo-label" for="{uid}-date">Date</label>
        <input id="{uid}-date" class="salo-input tabular" type="date" max={today} bind:value={date} />
      </div>
    </div>

    <div class="field">
      <label class="salo-label" for="{uid}-note">Note</label>
      <input
        id="{uid}-note"
        class="salo-input"
        type="text"
        maxlength="200"
        placeholder="Optional"
        bind:value={note}
      />
    </div>

    {#if older.length > 0}
      <div class="older">
        <p class="older-head">Older entries this date</p>
        <ul>
          {#each older as o (o.id)}
            <li>
              <span class="older-text">
                <span class="older-kg tabular">{formatWeight(o.weight_kg, imperial)}</span>
                {#if o.note}<span class="older-note">{o.note}</span>{/if}
              </span>
              <button type="button" class="delete small" onclick={() => weightStore.deleteWeight(o)}>
                Delete
              </button>
            </li>
          {/each}
        </ul>
      </div>
    {/if}

    <button type="button" class="delete" onclick={remove}>Delete</button>
    <button type="submit" class="salo-btn-primary save" disabled={submitting}>Save</button>
  </form>
</ModalSheet>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .pair {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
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

  .older-head {
    margin: 0 0 2px;
    font-size: 12.5px;
    font-weight: 700;
    color: var(--muted);
  }

  .older ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .older li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 52px;
  }

  .older li + li {
    border-top: 1px solid var(--hair-strong);
  }

  .older-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .older-kg {
    font-size: 14.5px;
    font-weight: 800;
    color: var(--cream);
  }

  .older-note {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12.5px;
    color: var(--muted);
  }

  /* Terracotta ghost pill: the sheet's destructive actions. */
  .delete {
    align-self: flex-start;
    flex-shrink: 0;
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

  .delete.small {
    align-self: center;
    padding: 0 14px;
    font-size: 13px;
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
