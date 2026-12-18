import { test } from 'node:test';
import assert from 'node:assert/strict';

// A focus ring shows only on focus. In `.a, .b:focus-visible { outline: … }` only `.b` waits
// for focus and `.a` is outlined all the time; that put a green ring round all of Home.

const fsModule = 'node:fs';
const { readdirSync, readFileSync } = (await import(fsModule)) as {
  readdirSync(path: URL, options: { withFileTypes: true }): { name: string; isDirectory(): boolean }[];
  readFileSync(path: URL, encoding: 'utf8'): string;
};

const COMPONENTS = new URL('../components/', import.meta.url);

function svelteFiles(dir: URL): URL[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    if (entry.isDirectory()) return svelteFiles(new URL(`${entry.name}/`, dir));
    return entry.name.endsWith('.svelte') ? [new URL(entry.name, dir)] : [];
  });
}

/** Selectors of rules in `css` that draw an outline but are not limited to focus. */
export function outlinesWithoutFocus(css: string): string[] {
  const bad: string[] = [];
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const [, selectors, body] of plain.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const outline = /(?:^|;|\s)outline\s*:\s*([^;]+)/.exec(body);
    if (!outline || /^\s*(none|0)\b/.test(outline[1])) continue;
    for (const sel of selectors.split(',').map((s) => s.trim())) {
      // A ring that marks the chosen item (a picked colour) is meant to stay.
      if (!/:focus|\[aria-(pressed|selected|current)=/.test(sel)) bad.push(sel);
    }
  }
  return bad;
}

test('finds an outline that is not limited to focus', () => {
  assert.deepEqual(outlinesWithoutFocus('.a,\n.b:focus-visible { outline: 2px solid red; }'), ['.a']);
  assert.deepEqual(outlinesWithoutFocus('.a:focus-visible { outline: 2px solid red; }'), []);
  assert.deepEqual(outlinesWithoutFocus('.a { outline: none; }'), []);
  assert.deepEqual(outlinesWithoutFocus(".s[aria-pressed='true'] { outline: 2px solid red; }"), []);
});

test('every outline in a component shows on focus only', () => {
  const found = svelteFiles(COMPONENTS).flatMap((file) => {
    const style = /<style[^>]*>([\s\S]*?)<\/style>/.exec(readFileSync(file, 'utf8'));
    if (!style) return [];
    return outlinesWithoutFocus(style[1]).map((sel) => `${file.href.slice(COMPONENTS.href.length)}: ${sel}`);
  });
  assert.deepEqual(found, []);
});
