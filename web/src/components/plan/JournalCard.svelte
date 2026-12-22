<script lang="ts">
  // The selected day's journal on the Plan calendar: the start of the entry, formatted, and the
  // word count, or an invitation to write. The card is a box with a button stretched over it (a
  // button cannot hold the entry's headings, lists or tables); links in the preview are text. Days after today show nothing (the journal is for today and earlier).
  // A day the server marks but this device cannot read (offline) says so instead of inviting a
  // new entry that would replace it.
  import { dayLabel } from '../../lib/calendar';
  import { tick } from 'svelte';
  import { countWords } from '../../lib/journal';
  import { salo } from '../../lib/state.svelte';
  import { journalStore } from '../../lib/stores/journal.svelte';
  import { openJournal } from '../../lib/stores/planUi.svelte';
  import Icon from '../ui/Icon.svelte';
  import PixelEmpty from '../ui/PixelEmpty.svelte';
  import JournalText from './JournalText.svelte';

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

  // The fade shows only when the preview is cut off.
  let box = $state<HTMLDivElement | null>(null);
  let clipped = $state(false);
  $effect(() => {
    void text;
    const el = box;
    if (!el) return;
    void tick().then(() => {
      clipped = el.scrollHeight > el.clientHeight + 1;
    });
  });
</script>

{#if date <= today}
  {#if view === 'card'}
    <div class="salo-card journal">
      <span class="top">
        <span class="name"><Icon name="journal" size={18} />Journal</span>
        <span class="words tabular">{words} {words === 1 ? 'word' : 'words'}</span>
      </span>
      <div class="preview" class:clipped bind:this={box}>
        <JournalText body={text} links={false} />
      </div>
      <button
        type="button"
        class="more"
        aria-label={`Journal for ${dayLabel(date)}, ${words} words. Read and edit`}
        onclick={() => openJournal(date)}
      >
        Read and edit ›
      </button>
    </div>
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
    position: relative;
    color: var(--cream);
    text-align: left;
    transition: transform var(--ease-snappy);
  }

  .journal:not(.locked):has(.more:active) {
    transform: scale(0.99);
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

  /* Four lines of the entry, then a fade when there is more. */
  .preview {
    max-height: calc(var(--t-sm) * 1.55 * 4);
    overflow: hidden;
    font-size: var(--t-sm);
    line-height: 1.55;
    color: var(--cream);
  }

  .preview.clipped {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 1.55em), transparent);
  }

  .preview :global(:is(h3, h4, h5, h6)) {
    margin: 0;
    font-size: inherit;
    line-height: inherit;
  }

  .preview :global(:is(p, ul, ol, blockquote, pre, hr, .md-table)) {
    margin-bottom: var(--s-1);
  }

  .more {
    align-self: flex-end;
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: var(--t-xs);
    font-weight: 700;
    color: var(--muted);
    cursor: pointer;
  }

  /* The button's hit area is the whole card. */
  .more::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: var(--r-card);
  }

  .more:focus-visible {
    outline: none;
  }

  .more:focus-visible::after {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .write {
    width: 100%;
  }
</style>
