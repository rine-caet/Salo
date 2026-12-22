import { test } from 'node:test';
import assert from 'node:assert/strict';
import { renderJournal } from './markdown.ts';

test('tables_are_wrapped', () => {
  const html = renderJournal('| a | b |\n|---|---|\n| 1 | 2 |');
  assert.match(html, /<div class="md-table"><table>/);
  assert.match(html, /<td>1<\/td>/);
  assert.match(html, /<\/table><\/div>/);
});

test('old_plain_text_keeps_its_lines', () => {
  assert.match(renderJournal('Line one\nLine two'), /Line one<br>/);
  assert.doesNotMatch(renderJournal('#tag here'), /<h\d/);
});

test('html_is_text', () => {
  const html = renderJournal('<img src=x onerror=alert(1)>');
  assert.match(html, /&lt;img/);
  assert.doesNotMatch(html, /<img/);
});

test('unsafe_links_are_text', () => {
  assert.doesNotMatch(renderJournal('[x](javascript:alert(1))'), /href/);
});

test('images_show_alt_text', () => {
  const html = renderJournal('![a cat](https://e.com/c.png)');
  assert.doesNotMatch(html, /<img/);
  assert.match(html, /a cat/);
});

test('headings_start_below_the_sheet_title', () => {
  assert.match(renderJournal('# T'), /<h3>T<\/h3>/);
  assert.match(renderJournal('## T'), /<h4>T<\/h4>/);
  assert.match(renderJournal('#### T'), /<h6>T<\/h6>/);
  assert.match(renderJournal('###### T'), /<h6>T<\/h6>/);
});

test('checklists_are_display_only', () => {
  const html = renderJournal('- [x] done\n- [ ] todo');
  assert.equal(html.match(/<input type="checkbox" disabled/g)?.length, 2);
  assert.equal(html.match(/checked/g)?.length, 1);
  assert.match(html, /done/);
  assert.match(html, /todo/);
  assert.doesNotMatch(html, /\[x\]|\[ \]/);
});

test('links_open_outside', () => {
  const html = renderJournal('[site](https://e.com)');
  assert.match(html, /href="https:\/\/e\.com"/);
  assert.match(html, /target="_blank"/);
  assert.match(html, /rel="noopener noreferrer"/);
  const plain = renderJournal('[site](https://e.com) and https://f.com', { links: false });
  assert.doesNotMatch(plain, /<a/);
  assert.match(plain, /site/);
  assert.match(plain, /f\.com/);
});

test('strikethrough', () => {
  assert.match(renderJournal('~~x~~'), /<s>x<\/s>/);
});

test('file_names_are_not_links', () => {
  assert.doesNotMatch(renderJournal('Fixed main.rs and notes.md, then app.py'), /<a/);
  assert.match(renderJournal('see https://f.com'), /<a href="https:\/\/f\.com"/);
});
