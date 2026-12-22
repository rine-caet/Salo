<script lang="ts">
  // A journal entry shown formatted. The HTML comes from lib/markdown.ts, which never passes raw
  // HTML through and loads no images. A tapped link opens outside the app (lib/openExternal.ts);
  // with links off (the Plan card preview) links are plain text.
  import { renderJournal } from '../../lib/markdown';
  import { openExternal } from '../../lib/openExternal';

  let { body, links = true }: { body: string; links?: boolean } = $props();

  const html = $derived(renderJournal(body, { links }));

  function onClick(e: MouseEvent) {
    const a = (e.target as HTMLElement | null)?.closest?.('a[href]');
    if (!a) return;
    e.preventDefault();
    openExternal((a as HTMLAnchorElement).href);
  }
</script>

<!-- The click only catches links, which are keyboard-reachable on their own. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="md" onclick={onClick}>
  <!-- eslint-disable-next-line svelte/no-at-html-tags -- markdown-it with html: false -->
  {@html html}
</div>

<style>
  .md {
    min-width: 0;
    overflow-wrap: anywhere;
    color: var(--cream);
  }

  .md > :global(:first-child) {
    margin-top: 0;
  }

  .md > :global(:last-child) {
    margin-bottom: 0;
  }

  .md :global(:is(p, ul, ol, blockquote, pre, hr, .md-table)) {
    margin: 0 0 var(--s-3);
  }

  .md :global(:is(h3, h4, h5, h6)) {
    margin: var(--s-4) 0 var(--s-2);
    font-family: var(--font-display);
    font-weight: 700;
    line-height: 1.3;
    color: var(--cream);
  }

  .md :global(h3) {
    font-size: var(--t-lg);
  }

  .md :global(h4) {
    font-size: var(--t-md);
  }

  .md :global(:is(h5, h6)) {
    font-size: var(--t-sm);
  }

  .md :global(:is(ul, ol)) {
    padding-left: var(--s-5);
  }

  .md :global(ul) {
    list-style: disc;
  }

  .md :global(ol) {
    list-style: decimal;
  }

  .md :global(li + li) {
    margin-top: var(--s-1);
  }

  .md :global(li:has(> input[type='checkbox'])),
  .md :global(li:has(> p > input[type='checkbox'])) {
    list-style: none;
    margin-left: calc(var(--s-5) * -1 + var(--s-1));
  }

  /* Display-only checkboxes, drawn so a disabled box is not greyed out: a ticked one is filled. */
  .md :global(input[type='checkbox']) {
    appearance: none;
    width: 14px;
    height: 14px;
    margin: 0 var(--s-2) 0 0;
    vertical-align: -2px;
    border: 1.5px solid var(--muted);
    border-radius: 4px;
    background: transparent;
  }

  .md :global(input[type='checkbox']:checked) {
    border-color: var(--sage-ink);
    background: var(--sage-ink);
    box-shadow: inset 0 0 0 2px var(--card);
  }

  .md :global(strong) {
    font-weight: 800;
  }

  .md :global(a) {
    color: var(--sage-ink);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .md :global(a:focus-visible) {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
    border-radius: 2px;
  }

  .md :global(blockquote) {
    padding-left: var(--s-3);
    border-left: 3px solid var(--hair-strong);
    color: var(--muted);
  }

  .md :global(hr) {
    border: 0;
    border-top: 1px solid var(--hair);
  }

  .md :global(code) {
    padding: 1px var(--s-1);
    border-radius: 6px;
    background: var(--well);
    font-family: var(--font-mono);
    font-size: 0.9em;
  }

  .md :global(pre) {
    padding: var(--s-2) var(--s-3);
    border-radius: var(--r-control);
    background: var(--well);
    overflow-x: auto;
  }

  .md :global(pre code) {
    padding: 0;
    background: none;
  }

  /* A wide table scrolls in its own box; the sheet never scrolls sideways. */
  .md :global(.md-table) {
    max-width: 100%;
    overflow-x: auto;
    border: 1px solid var(--hair);
    border-radius: var(--r-control);
  }

  /* Cells keep to one line (as on GitHub); the box scrolls instead of the rows growing tall. */
  .md :global(table) {
    border-collapse: collapse;
    width: max-content;
    min-width: 100%;
    font-size: 0.95em;
  }

  .md :global(:is(th, td)) {
    padding: var(--s-1) var(--s-2);
    border-bottom: 1px solid var(--hair);
    text-align: left;
    vertical-align: top;
    overflow-wrap: normal;
  }

  .md :global(:is(th, td) + :is(th, td)) {
    border-left: 1px solid var(--hair);
  }

  .md :global(tr:last-child td) {
    border-bottom: 0;
  }

  .md :global(th) {
    background: var(--well);
    font-weight: 700;
  }

  .md :global(.md-alt) {
    font-style: italic;
    color: var(--muted);
  }
</style>
