<script lang="ts">
  // One session from the Log: its sets per exercise and the volume. It can open the day in Session
  // or delete the session (deferred, with Undo). No primary button.
  import { untrack } from 'svelte';
  import { salo } from '../../lib/state.svelte';
  import { workouts } from '../../lib/stores/workouts.svelte';
  import type { SessionDto, SessionSummaryDto } from '../../lib/types/workouts';
  import { formatFriendlyDate } from '../../lib/units';
  import { formatLoad, formatVolume, sessionStatusLabel, sessionVolumeKg } from '../../lib/workout';
  import ModalSheet from '../ModalSheet.svelte';

  let {
    summary,
    today,
    onClose,
  }: { summary: SessionSummaryDto | null; today: string; onClose: () => void } = $props();

  const imperial = $derived(salo.profile?.unit_system === 'imperial');

  /** The session's day, read when a session opens: undefined while loading, null when unknown. */
  let session = $state<SessionDto | null | undefined>(undefined);

  $effect(() => {
    const s = summary;
    session = undefined;
    if (!s) return;
    let current = true;
    untrack(() => workouts.dayFor(s.date)).then(
      (day) => {
        if (current) session = day.session ?? null;
      },
      () => {
        if (current) session = null;
      },
    );
    return () => {
      current = false;
    };
  });

  /** The day's session, or the Log's summary when the day says nothing more. */
  const status = $derived(sessionStatusLabel(session?.status ?? summary?.status ?? 'not_started'));
  const volumeKg = $derived(session ? sessionVolumeKg(session) : (summary?.volume_kg ?? 0));

  function openInSession() {
    if (!summary) return;
    void workouts.setDate(summary.date);
    workouts.subTab = 'session';
    onClose();
  }

  function remove() {
    if (!summary) return;
    workouts.deleteSession(summary.date, summary.id);
    onClose();
  }
</script>

<ModalSheet open={summary !== null} title={summary?.routine_name ?? ''} {onClose}>
  {#if summary}
    <div class="body">
      <p class="muted">{formatFriendlyDate(summary.date, today)} · {status}</p>

      {#if session === undefined}
        <p class="muted">Loading…</p>
      {:else if session === null || session.exercises.length === 0}
        <p class="muted">The sets for this session are not on this device yet.</p>
      {:else}
        <ul class="exercises">
          {#each session.exercises as ex (ex.id)}
            <li>
              <p class="ex-name">{ex.name}</p>
              {#if ex.sets.length === 0}
                <p class="muted small">No sets logged</p>
              {:else}
                <ul class="sets">
                  {#each ex.sets as set, i (set.id)}
                    <li class="set">
                      <span class="set-label tabular">Set {i + 1}</span>
                      <span class="set-value tabular">
                        {formatLoad(set.weight_kg, imperial)} &times; {set.reps}
                      </span>
                    </li>
                  {/each}
                </ul>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}

      <div class="total">
        <span class="total-label">Total volume</span>
        <span class="total-value tabular">{formatVolume(volumeKg, imperial)}</span>
      </div>

      <button type="button" class="salo-btn-secondary wide" onclick={openInSession}>
        Open in Session
      </button>
      <button type="button" class="delete" onclick={remove}>Delete session</button>
    </div>
  {/if}
</ModalSheet>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .muted {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--muted);
  }

  .muted.small {
    font-size: 13px;
  }

  .exercises,
  .sets {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .exercises > li {
    padding: 10px 0;
  }

  .exercises > li + li {
    border-top: 1px solid var(--hair);
  }

  .ex-name {
    margin: 0 0 4px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 15px;
    font-weight: 700;
    color: var(--cream);
  }

  .set {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding: 3px 0;
    font-size: 14px;
  }

  .set-label {
    color: var(--muted);
    font-weight: 600;
  }

  .set-value {
    color: var(--cream);
    font-weight: 700;
    white-space: nowrap;
  }

  .total {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--hair-strong);
  }

  .total-label {
    font-size: 14px;
    font-weight: 700;
    color: var(--muted);
  }

  .total-value {
    font-size: 15px;
    font-weight: 800;
    color: var(--cream);
    white-space: nowrap;
  }

  .wide {
    width: 100%;
    min-height: 44px;
  }

  .delete {
    align-self: center;
    min-height: 44px;
    padding: 0 8px;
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

  .delete:focus-visible,
  .wide:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }
</style>
