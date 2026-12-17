<script lang="ts">
  // The selected day's journal on the Plan calendar: the first lines and the word count, or an
  // invitation to write. Days after today show nothing (the journal is for today and earlier).
  // A day the server marks but this device cannot read (offline) says so instead of inviting a
  // new entry that would replace it.
  import { dayLabel } from '../../lib/calendar';
  import { countWords, trimJournal } from '../../lib/journal';
  import { salo } from '../../lib/state.svelte';
  import { journalStore } from '../../lib/stores/journal.svelte';
  import { openJournal } from '../../lib/stores/planUi.svelte';
  import Icon from '../ui/Icon.svelte';
  import PixelEmpty from '../ui/PixelEmpty.svelte';

  let { date, today }: { date: string; today: string } = $props();

  // Reads on every day change (offline too: the device copy) and again on coming back online,
  // so a day that could not be read fills in.
  $effect(() => {
    void salo.online;
    if (date <= today) void journalStore.load(date).catch(() => {});
  });

  const text = $derived(journalStore.text(date));
  const words = $derived(countWords(text));
  const view = $derived(journalStore.view(date));
</script>

{#if date <= today}
  {#if view === 'card'}
    <button
      type="button"
      class="salo-card journal"
      aria-label={`Journal for ${dayLabel(date)}, ${words} words. Read and edit`}
      onclick={() => openJournal(date)}
    >
      <span class="top">
        <span class="name"><Icon name="journal" size={18} />Journal</span>
        <span class="words tabular">{words} {words === 1 ? 'word' : 'words'}</span>
      </span>
      <span class="preview">{trimJournal(text)}</span>
      <span class="more">Read and edit ›</span>
    </button>
  {:else if view === 'locked'}
    <div class="salo-card journal locked">
      <span class="name"><Icon name="journal" size={18} />Journal</span>
      <span class="words">Saved on the server · connect to read</span>
    </div>
  {:else if view === 'empty'}
    <div class="salo-card empty">
      <PixelEmpty
        art="journal"
        layout="row"
        title="No journal entry"
        body="Up to 700 words about this day."
      />
      <button type="button" class="salo-btn-secondary write" onclick={() => openJournal(date)}>
        {date === today ? 'Write about today' : `Write about ${dayLabel(date)}`}
      </button>
    </div>
  {/if}
{/if}

<style>
  .journal,
  .empty {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    width: 100%;
    margin: var(--s-2) 0;
    padding: var(--s-3) var(--s-4);
  }

  .journal {
    font: inherit;
    color: var(--cream);
    text-align: left;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .journal.locked {
    cursor: default;
  }

  .journal:not(.locked):active {
    transform: scale(0.99);
  }

  .journal:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-2);
    min-height: 24px;
  }

  .name {
    display: flex;
    align-items: center;
    gap: var(--s-2);
    font-family: var(--font-display);
    font-size: var(--t-md);
    font-weight: 700;
    color: var(--cream);
  }

  .name :global(svg) {
    color: var(--amber-ink);
  }

  .words {
    font-size: var(--t-xs);
    color: var(--muted);
  }

  .preview {
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
    white-space: pre-line;
    font-size: var(--t-sm);
    line-height: 1.55;
    color: var(--cream);
  }

  .more {
    align-self: flex-end;
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--muted);
  }

  .write {
    width: 100%;
  }
</style>
