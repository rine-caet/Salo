<script lang="ts">
  // The Evening recap (spec §12): the day's numbers and the hearth. The 0.3.0 note ("One quiet
  // win") is gone: the daily journal replaced it.
  // Every write goes through heroStore (optimistic, then the sync queue).
  import { untrack } from 'svelte';
  import {
    HEARTH_XP,
    canClaimHearth,
    formatKcal,
    formatXpEarned,
    isHearthClaimed,
    workoutLabel,
  } from '../../lib/hero';
  import { heroStore } from '../../lib/stores/hero.svelte';
  import { todayIsoDate } from '../../lib/units';
  import { litres } from '../../lib/water';
  import ModalSheet from '../ModalSheet.svelte';
  import DateSwitcher from '../ui/DateSwitcher.svelte';
  import Icon from '../ui/Icon.svelte';

  let { open, onClose }: { open: boolean; onClose: () => void } = $props();

  const EMPTY = '—';
  const TONE_INK = {
    sage: 'var(--sage-ink)',
    teal: 'var(--teal-ink)',
    terra: 'var(--terra-ink)',
    muted: 'var(--muted)',
  } as const;

  let today = $state(todayIsoDate());
  let date = $state(todayIsoDate());

  const recap = $derived(heroStore.recaps[date]);
  const workout = $derived(recap ? workoutLabel(recap.workout_status) : null);
  // The hearth is lit for today and yesterday only (the server rule); the claimed flag is
  // checked separately so a claimed day still shows its "Rested" pill.
  const hearthDay = $derived(canClaimHearth(date, today, false));
  const hearthClaimed = $derived(isHearthClaimed(recap, heroStore.pending[date]));

  // --- Dates and loading --------------------------------------------------------------------
  function load(d: string) {
    // Offline, the store falls back to the cache; a failing cache read stays silent.
    heroStore.loadRecap(d).catch(() => {});
  }

  $effect(() => {
    if (!open) return;
    untrack(() => {
      today = todayIsoDate();
      date = today;
      load(today);
    });
  });

  function changeDate(next: string) {
    if (next > today) return;
    date = next;
    load(next);
  }

  function close() {
    onClose();
  }
</script>

<ModalSheet {open} title="Evening recap" onClose={close}>
  <div class="recap">
    <div class="date-row">
      <DateSwitcher {date} {today} max={today} onChange={changeDate} />
    </div>

    <div class="tiles">
      <div class="tile">
        <div class="tile-label">Calories</div>
        <div class="tile-value tabular">
          {recap ? formatKcal(recap.kcal, recap.target_kcal) : EMPTY}
        </div>
      </div>
      <div class="tile">
        <div class="tile-label">Workout</div>
        <div class="tile-value" style:color={workout ? TONE_INK[workout.tone] : undefined}>
          {workout?.label ?? EMPTY}
        </div>
      </div>
      <div class="tile">
        <div class="tile-label">Quests done</div>
        <div class="tile-value tabular">{recap ? recap.quests_completed : EMPTY}</div>
      </div>
      <div class="tile">
        <div class="tile-label">Boss damage</div>
        <div class="tile-value tabular" class:damage={recap !== undefined}>
          {recap ? `−${recap.boss_damage} HP` : EMPTY}
        </div>
      </div>
      <div class="tile">
        <div class="tile-label">Water</div>
        <div class="tile-value tabular">
          {recap && recap.water_ml !== undefined ? `${litres(recap.water_ml)} L` : EMPTY}
        </div>
      </div>
      <div class="tile">
        <div class="tile-label">XP earned</div>
        <div class="tile-value tabular">{recap ? formatXpEarned(recap.xp_earned) : EMPTY}</div>
      </div>
    </div>

    {#if hearthDay}
      {#if hearthClaimed}
        <button type="button" class="salo-btn-secondary rested" disabled>
          <Icon name="check" size={16} />Rested by the hearth
        </button>
      {:else}
        <button type="button" class="hearth" onclick={() => heroStore.claimHearth(date)}>
          Rest by the hearth · +{HEARTH_XP} XP
        </button>
      {/if}
    {/if}
  </div>
</ModalSheet>

<style>
  .recap {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .date-row {
    display: flex;
    justify-content: center;
  }

  .tiles {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .tile {
    min-width: 0;
    padding: 10px;
    border: 1px solid var(--hair);
    border-radius: var(--r-well);
    background: var(--well);
  }

  .tile-label {
    font-size: 11px;
    font-weight: 700;
    color: var(--muted);
  }

  .tile-value {
    font-size: 14px;
    font-weight: 800;
    color: var(--cream);
  }

  .damage {
    color: var(--terra-ink);
  }

  .hearth,
  .rested {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    width: 100%;
  }

  /* The amber pillow is not a shared button, so it sets its own 44px. */
  .hearth {
    min-height: 44px;
    padding: 10px;
    border: none;
    border-radius: 999px;
    background: var(--amber);
    color: var(--espresso);
    font: inherit;
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .hearth:active {
    transform: scale(0.97);
  }

  .hearth:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }
</style>
