<script lang="ts">
  // The journal: a written day opens formatted, with Edit; writing has Write / Preview tabs.
  // One day's entry, up to 700 words of markdown, autosaved. Typing stops at the 701st
  // word where the browser lets it; text that gets past (a paste, a keyboard's composition) is
  // kept, shown red, and never sent until it fits. Rules live in lib/journal.ts.
  import { tick, untrack } from 'svelte';
  import { dayLabel } from '../../lib/calendar';
  import { currentDay } from '../../lib/currentDay.svelte';
  import {
    JOURNAL_MAX_WORDS,
    blocksTyping,
    initialJournalMode,
    journalStatus,
    journalStatusLine,
    nextValue,
    shouldRefill,
    trimJournal,
    type JournalMode,
  } from '../../lib/journal';
  import { salo } from '../../lib/state.svelte';
  import { journalStore } from '../../lib/stores/journal.svelte';
  import ModalSheet from '../ModalSheet.svelte';
  import DateSwitcher from '../ui/DateSwitcher.svelte';
  import TabBar from '../ui/TabBar.svelte';
  import JournalText from './JournalText.svelte';

  let {
    open,
    date,
    onClose,
    onDateChange,
  }: {
    open: boolean;
    date: string;
    onClose: () => void;
    onDateChange: (d: string) => void;
  } = $props();

  const AUTOSAVE_MS = 1500;
  const countId = $props.id();
  const today = $derived(currentDay.value);

  let value = $state('');
  let area = $state<HTMLTextAreaElement | null>(null);
  /** The day the field shows, and the saved text it was filled from or last saved as. */
  let fieldDate = '';
  let baseline = '';
  let timer: ReturnType<typeof setTimeout> | null = null;
  /** Read, write or preview; null until the day's view is known. */
  let mode = $state<JournalMode | null>(null);
  /** The view the mode was taken from: a locked day is decided again once it can be read. */
  let modeFrom = '';

  const VIEWS = [
    { value: 'write', label: 'Write' },
    { value: 'preview', label: 'Preview' },
  ];

  // A new day (or opening) fills the field from its draft or saved text. A newer saved text (a
  // load landing late) refills it only while it holds no unsaved edit.
  $effect(() => {
    if (!open) {
      untrack(() => {
        fieldDate = '';
        mode = null;
      });
      return;
    }
    const d = date;
    const incoming = journalStore.savedBody(d);
    untrack(() => {
      if (d !== fieldDate) {
        fieldDate = d;
        mode = null;
        value = journalStore.text(d);
        baseline = incoming;
        void journalStore.init().then(() => {
          // A draft restored from the device after the field filled, while it is untouched.
          const draft = journalStore.drafts[d];
          if (fieldDate === d && draft !== undefined && trimJournal(value) === baseline) value = draft;
        });
        void journalStore.load(d).catch(() => {});
      } else if (shouldRefill(value, baseline, incoming)) {
        value = incoming;
        baseline = incoming;
      }
    });
  });

  // An entry the server has but this device could not read stays read-only (writing would
  // replace it); it is read again when the connection comes back.
  const view = $derived(journalStore.view(date));
  const unreadable = $derived(view === 'locked' || view === 'loading');

  // The mode is taken once per day, when its view is known (or once a locked day can be read).
  $effect(() => {
    if (!open) return;
    const v = view;
    if (mode !== null && !(modeFrom === 'locked' && v !== 'locked')) return;
    const m = initialJournalMode(v, untrack(() => journalStatus(value).over !== null));
    if (m) {
      untrack(() => {
        mode = m;
        modeFrom = v;
      });
    }
  });
  $effect(() => {
    if (open && salo.online && untrack(() => journalStore.view(date)) === 'locked') {
      void journalStore.load(date).catch(() => {});
    }
  });

  // Leaving the app (switching away, locking the phone) saves first.
  $effect(() => {
    if (!open) return;
    const onHide = () => {
      if (document.visibilityState === 'hidden') flush();
    };
    document.addEventListener('visibilitychange', onHide);
    return () => document.removeEventListener('visibilitychange', onHide);
  });

  const status = $derived(journalStatus(value));
  const saveState = $derived(journalStore.status(date, value));
  const line = $derived(journalStatusLine(saveState, status.over));
  const fill = $derived(Math.min(100, (status.words / JOURNAL_MAX_WORDS) * 100));

  /** Saves now if the text fits and changed; over a limit the draft just stays. */
  function flush() {
    if (timer) clearTimeout(timer);
    timer = null;
    if (!fieldDate) return;
    if (journalStore.save(fieldDate) !== 'over') baseline = journalStore.savedBody(fieldDate);
  }

  function onBeforeInput(e: InputEvent) {
    if (!e.cancelable || !area) return;
    const breaks = e.inputType === 'insertLineBreak' || e.inputType === 'insertParagraph';
    const data = e.data ?? (breaks ? '\n' : '');
    const after = nextValue(area.value, area.selectionStart, area.selectionEnd, data);
    if (blocksTyping(area.value, after, e.inputType)) e.preventDefault();
  }

  function onInput(e: Event & { currentTarget: HTMLTextAreaElement }) {
    value = e.currentTarget.value;
    journalStore.setDraft(date, value);
    if (timer) clearTimeout(timer);
    timer = setTimeout(flush, AUTOSAVE_MS);
  }

  function changeDate(next: string) {
    if (next > today) return;
    flush();
    onDateChange(next);
  }

  async function edit() {
    mode = 'write';
    await tick();
    area?.focus();
  }

  function close() {
    flush();
    onClose();
  }

  function done() {
    flush();
    if (!journalStatus(value).over) onClose();
  }
</script>

<ModalSheet {open} title="Journal" onClose={close}>
  <div class="journal">
    <DateSwitcher {date} {today} max={today} onChange={changeDate} />
    {#if mode === 'read'}
      <div class="reading">
        <JournalText body={value} />
      </div>
      <div class="foot">
        <!-- A draft not yet on the server says so here too (an over-limit one opens in Write). -->
        <span class="state" aria-live="polite">{saveState === 'saved' ? '' : line}</span>
        <span class="count tabular muted">{status.words} {status.words === 1 ? 'word' : 'words'}</span>
      </div>
      <button type="button" class="salo-btn-primary done" onclick={edit}>Edit</button>
    {:else}
      {#if (mode === 'write' || mode === 'preview') && !unreadable}
        <TabBar
          options={VIEWS}
          value={mode}
          onChange={(v) => (mode = v === 'preview' ? 'preview' : 'write')}
          ariaLabel="Journal view"
        />
      {/if}
      {#if mode === 'preview'}
        <div class="reading">
          {#if trimJournal(value)}
            <JournalText body={value} />
          {:else}
            <p class="muted">Nothing to preview yet.</p>
          {/if}
        </div>
      {:else}
        <textarea
          bind:this={area}
          class="salo-input entry"
          aria-label={`Journal entry for ${dayLabel(date)}`}
          aria-describedby={countId}
          placeholder={view === 'locked'
            ? 'Saved on the server · connect to read and edit'
            : view === 'loading'
              ? 'Loading…'
              : 'How was the day?'}
          disabled={unreadable}
          {value}
          onbeforeinput={onBeforeInput}
          oninput={onInput}
        ></textarea>
      {/if}
      <div class="meter" aria-hidden="true">
        <span class="meter-fill {status.tone}" style:width="{fill}%"></span>
      </div>
      <div class="foot">
        <span class="state" class:over={saveState === 'over'} aria-live="polite">{line}</span>
        <span id={countId} class="count tabular {status.tone}">
          {status.words} / {JOURNAL_MAX_WORDS} words
        </span>
      </div>
      <button type="button" class="salo-btn-primary done" disabled={status.over !== null} onclick={done}>
        Done
      </button>
    {/if}
  </div>
</ModalSheet>

<style>
  .journal {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    height: min(70dvh, 680px);
  }

  .entry {
    flex: 1;
    min-height: 160px;
    resize: none;
    font-size: var(--t-md);
    line-height: 1.6;
  }

  .reading {
    flex: 1;
    min-height: 160px;
    overflow-y: auto;
    font-size: var(--t-md);
    line-height: 1.6;
  }

  .meter {
    height: 4px;
    margin-bottom: calc(var(--s-2) * -1);
    border-radius: 2px;
    background: var(--hair);
    overflow: hidden;
  }

  .meter-fill {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: var(--muted);
    transition: width var(--ease-cozy);
  }

  .foot {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--s-2);
    font-size: var(--t-xs);
  }

  .state {
    min-width: 0;
    color: var(--muted);
  }

  .state.over {
    color: var(--terra-ink);
  }

  .count {
    flex-shrink: 0;
    font-weight: 700;
  }

  .muted {
    color: var(--muted);
  }

  .amber {
    color: var(--amber-ink);
  }

  .red {
    color: var(--terra-ink);
  }

  .meter-fill.amber {
    background: var(--amber-ink);
  }

  .meter-fill.red {
    background: var(--terra-ink);
  }

  .done {
    width: 100%;
  }
</style>
