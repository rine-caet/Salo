<script lang="ts">
  // Edit Home: which cards Home shows, and in what order. Every change saves at once (a queued
  // `put_preferences`); "Reset to default" saves no layout, so the default applies. Up next,
  // This week and the evening recap are fixed parts of Home and are not listed.
  import { tick } from 'svelte';
  import {
    availableCards,
    cardLabel,
    HOME_CARD_META,
    mergeLayout,
    moveCard,
    withVisibleOrder,
    type HomeCardId,
    type HomeCardSetting,
  } from '../../lib/home';
  import { salo } from '../../lib/state.svelte';
  import ModalSheet from '../ModalSheet.svelte';
  import Switch from '../settings/Switch.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconButton from '../workout/IconButton.svelte';

  let { open, onClose }: { open: boolean; onClose: () => void } = $props();

  const uid = $props.id();
  const saved = $derived(salo.preferences.home_layout ?? null);
  const used = $derived(salo.preferences.home_used ?? []);
  let listEl = $state<HTMLUListElement>();
  const layout = $derived(mergeLayout(saved, availableCards(salo.nutritionOnly)));

  function save(visible: HomeCardSetting[]) {
    const full = mergeLayout(saved, availableCards(false));
    salo.savePreferences({ home_layout: withVisibleOrder(full, visible) });
  }

  function toggle(id: HomeCardId) {
    save(layout.map((c) => (c.id === id ? { ...c, shown: !c.shown } : c)));
  }

  function move(id: HomeCardId, dir: -1 | 1) {
    save(moveCard(layout, id, dir));
    // A moved row can drop keyboard focus: keep it on the button, or its partner at an end.
    void tick().then(() => {
      const find = (d: number) => listEl?.querySelector<HTMLButtonElement>(`[data-move="${id}:${d}"]`);
      const el = find(dir);
      (el && !el.disabled ? el : find(-dir))?.focus();
    });
  }

  function reset() {
    salo.savePreferences({ home_layout: null });
    salo.toast('Home is back to the default');
  }
</script>

<ModalSheet {open} title="Edit Home" {onClose}>
  <div class="edit">
    <span class="salo-label" id="{uid}-cards">Cards</span>
    <ul class="rows" aria-labelledby="{uid}-cards" bind:this={listEl}>
      {#each layout as c, i (c.id)}
        {@const label = cardLabel(c.id, used)}
        <li class="row">
          <span class="ico"><Icon name={HOME_CARD_META[c.id].icon} size={20} /></span>
          <span class="name">{label}</span>
          <Switch on={c.shown} label="Show {label}" onToggle={() => toggle(c.id)} />
          <div class="moves">
            <IconButton
              icon="chevron-right"
              upward
              label="Move up"
              data-move="{c.id}:-1"
              disabled={i === 0}
              onclick={() => move(c.id, -1)}
            />
            <IconButton
              icon="chevron-down"
              label="Move down"
              data-move="{c.id}:1"
              disabled={i === layout.length - 1}
              onclick={() => move(c.id, 1)}
            />
          </div>
        </li>
      {/each}
    </ul>
    <button type="button" class="salo-btn-secondary pill" onclick={reset}>Reset to default</button>
  </div>
</ModalSheet>

<style>
  .edit {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    min-height: 56px;
    padding: var(--s-2) var(--s-1);
  }

  .row + .row {
    border-top: 1px solid var(--hair);
  }

  .ico {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--muted);
  }

  .name {
    flex: 1;
    min-width: 0;
    font-size: var(--t-md);
    font-weight: 700;
  }

  .moves {
    display: flex;
    gap: var(--s-2);
  }

  .pill {
    align-self: flex-start;
    min-height: 44px;
    padding: 0 var(--s-4);
    white-space: nowrap;
  }
</style>
