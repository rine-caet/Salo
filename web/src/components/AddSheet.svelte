<script lang="ts" module>
  export type AddKind = 'food' | 'exercise' | 'quest' | 'weight';
</script>

<script lang="ts">
  // Interim (+) sheet. Plan 6 replaces it with the full add flow.
  import ModalSheet from './ModalSheet.svelte';
  import Icon, { type IconName } from './ui/Icon.svelte';

  let {
    open,
    nutritionOnly,
    onClose,
    onPick,
  }: {
    open: boolean;
    nutritionOnly: boolean;
    onClose: () => void;
    onPick: (kind: AddKind) => void;
  } = $props();

  const ROWS: { kind: AddKind; icon: IconName; label: string; hint: string }[] = [
    { kind: 'food', icon: 'diet', label: 'Food', hint: 'Search, scan or quick add' },
    { kind: 'exercise', icon: 'workout', label: 'Exercise', hint: 'Cardio or another activity' },
    { kind: 'quest', icon: 'plan', label: 'Quest', hint: 'A habit, daily or to-do' },
    { kind: 'weight', icon: 'weight', label: 'Weight', hint: "Log today's weigh-in" },
  ];

  const rows = $derived(nutritionOnly ? ROWS.filter((r) => r.kind !== 'quest') : ROWS);
</script>

<ModalSheet {open} title="Add" {onClose}>
  <div class="rows">
    {#each rows as row (row.kind)}
      <button type="button" class="row" onclick={() => onPick(row.kind)}>
        <span class="glyph"><Icon name={row.icon} size={22} /></span>
        <span class="text">
          <span class="label">{row.label}</span>
          <span class="hint">{row.hint}</span>
        </span>
        <span class="go"><Icon name="chevron-right" size={18} /></span>
      </button>
    {/each}
  </div>
</ModalSheet>

<style>
  .rows {
    display: flex;
    flex-direction: column;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 60px;
    padding: 8px 4px;
    border: none;
    border-bottom: 1px solid var(--hair);
    background: transparent;
    color: var(--cream);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy);
  }

  .row:last-child {
    border-bottom: none;
  }

  .row:active {
    transform: scale(0.97);
  }

  .row:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
    border-radius: var(--r-well);
  }

  .glyph {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 40px;
    height: 40px;
    border-radius: 999px;
    background: var(--raised);
    color: var(--cream);
  }

  .text {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }

  .label {
    font-size: 15px;
    font-weight: 700;
  }

  .hint {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    font-weight: 500;
    color: var(--muted);
  }

  .go {
    flex-shrink: 0;
    color: var(--muted);
  }
</style>
