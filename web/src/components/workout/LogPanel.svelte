<script lang="ts">
  // The Log sub-tab (spec 8.5): every session (with its status) and cardio entry, newest first,
  // as rows on the canvas. A row opens its sheet; delete lives there, behind an Undo toast.
  import { onMount } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import type { ExerciseEntryDto } from '../../lib/types';
  import type { SessionSummaryDto } from '../../lib/types/workouts';
  import { formatFriendlyDate, todayIsoDate } from '../../lib/units';
  import { formatVolume, historyRows, sessionStatusLabel } from '../../lib/workout';
  import ExerciseModal from '../ExerciseModal.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import CardioDetailSheet from './CardioDetailSheet.svelte';
  import SessionDetailSheet from './SessionDetailSheet.svelte';

  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const history = $derived(workouts.history);
  const rows = $derived(history ? historyRows(history.sessions, history.cardio) : []);

  /** Re-read when the app comes back, so "Today" and "Yesterday" move past midnight. */
  let today = $state(todayIsoDate());
  let session = $state<SessionSummaryDto | null>(null);
  let cardio = $state<ExerciseEntryDto | null>(null);
  let logging = $state(false);

  onMount(() => {
    void workouts.loadHistory();
    const onVisible = () => {
      if (document.visibilityState === 'visible') today = todayIsoDate();
    };
    document.addEventListener('visibilitychange', onVisible);
    return () => document.removeEventListener('visibilitychange', onVisible);
  });

  const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
  const kcal = (n: number) => `${Math.round(n).toLocaleString()} kcal`;
</script>

<section class="log" aria-label="Workout log">
  <SectionHeading title="History" count={history ? rows.length : undefined}>
    {#snippet action()}
      <button type="button" class="salo-btn-secondary pill" onclick={() => (logging = true)}>
        Log cardio
      </button>
    {/snippet}
  </SectionHeading>

  {#if !history}
    <p class="muted">Loading…</p>
  {:else if rows.length === 0}
    <p class="muted">Finished sessions and cardio show up here.</p>
  {:else}
    <ul class="rows">
      {#each rows as row (`${row.kind}:${row.item.id}`)}
        <li>
          {#if row.kind === 'session'}
            {@const s = row.item}
            <button type="button" class="row" onclick={() => (session = s)}>
              <span class="text">
                <span class="name">{s.routine_name}</span>
                <span class="meta">
                  {formatFriendlyDate(s.date, today)} ·
                  <span class="tabular">{plural(s.set_count, 'set', 'sets')}</span>
                  · {sessionStatusLabel(s.status)}
                </span>
              </span>
              <span class="num tabular">{formatVolume(s.volume_kg, imperial)}</span>
            </button>
          {:else}
            {@const c = row.item}
            <button type="button" class="row" onclick={() => (cardio = c)}>
              <span class="text">
                <span class="name">{c.activity_name}</span>
                <span class="meta">
                  {formatFriendlyDate(c.logged_date, today)} ·
                  <span class="tabular">{Math.round(c.duration_min)} min</span>
                </span>
              </span>
              <span class="num tabular">{kcal(c.calories_burned)}</span>
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  {#if history}
    <div class="footer">
      <button
        type="button"
        class="salo-btn-secondary pill"
        disabled={workouts.historyLoading}
        onclick={() => void workouts.loadHistory(true)}
      >
        Show earlier
      </button>
    </div>
  {/if}
</section>

<SessionDetailSheet summary={session} {today} onClose={() => (session = null)} />
<CardioDetailSheet entry={cardio} {today} onClose={() => (cardio = null)} />
<ExerciseModal
  open={logging}
  onClose={() => (logging = false)}
  date={workouts.date}
  onLogged={(e) => workouts.addCardioLocal(e)}
/>

<style>
  .log {
    min-width: 0;
  }

  .muted {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--muted);
  }

  .rows {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows li + li {
    border-top: 1px solid var(--hair);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 56px;
    padding: 8px 4px;
    border: none;
    border-radius: var(--r-well);
    background: transparent;
    color: var(--cream);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .row:active {
    transform: scale(0.97);
  }

  .row:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: -2px;
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .name,
  .meta {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name {
    font-size: 15px;
    font-weight: 700;
  }

  .meta {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--muted);
  }

  .num {
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 800;
    color: var(--cream);
    white-space: nowrap;
  }

  .footer {
    display: flex;
    justify-content: center;
    margin-top: 12px;
  }

  /* 36px pills with a 44px hit area: 4px beyond the 1px border, measured from the padding box. */
  .pill {
    position: relative;
    min-height: 36px;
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
</style>
