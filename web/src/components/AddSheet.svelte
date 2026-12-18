<script lang="ts">
  // The (+) sheet: a launcher. Each tile hands its kind to App's `openAdd`, which closes this
  // sheet and opens that tab's own form (spec §11), so no sheet stacks on another.
  import ModalSheet from './ModalSheet.svelte';
  import Icon from './ui/Icon.svelte';
  import { ADD_KIND_META, addKinds, type AddKind } from '../lib/addKinds';

  let {
    open,
    nutritionOnly,
    onClose,
    onOpen,
  }: {
    open: boolean;
    nutritionOnly: boolean;
    onClose: () => void;
    onOpen: (kind: AddKind) => void;
  } = $props();

  const kinds = $derived(addKinds(nutritionOnly));
</script>

<ModalSheet {open} title="Add" {onClose}>
  <div class="tiles">
    {#each kinds as kind (kind)}
      {@const meta = ADD_KIND_META[kind]}
      <button type="button" class="salo-card tile" onclick={() => onOpen(kind)}>
        <span class="glyph"><Icon name={meta.icon} size={24} /></span>
        <span class="label">{meta.label}</span>
        <span class="hint">{meta.hint}</span>
      </button>
    {/each}
  </div>
</ModalSheet>

<style>
  /* The bottom space keeps the last row clear of the round × that sits over the sheet. */
  .tiles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s-3);
    padding-bottom: calc(var(--add-btn) + var(--s-2));
  }

  /* An odd last tile (nutrition-only: three tiles) spans both columns. */
  .tile:last-child:nth-child(odd) {
    grid-column: 1 / -1;
  }

  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--s-1);
    min-width: 0;
    min-height: 96px;
    padding: var(--s-3);
    font: inherit;
    color: var(--cream);
    text-align: center;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .tile:active {
    transform: scale(0.97);
  }

  .tile:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .glyph {
    display: grid;
    place-items: center;
    margin-bottom: var(--s-1);
    color: var(--cream);
  }

  .label {
    font-family: var(--font-display);
    font-size: var(--t-md);
    font-weight: 700;
    white-space: nowrap;
  }

  .hint {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--muted);
  }
</style>
