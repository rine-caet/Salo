// Pure WCAG contrast maths and a small reader for the CSS tokens, for the contrast tests.
// No imports, no DOM; the app itself does not use it.

export type Rgb = readonly [number, number, number];

/** `#rgb`, `#rrggbb`, `rgb(r, g, b)` or `rgba(r, g, b, a)`. Throws on anything else. */
export function parseColor(css: string): { rgb: Rgb; alpha: number } {
  const s = css.trim();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(s);
  if (hex) {
    const h = hex[1].length === 3 ? [...hex[1]].map((c) => c + c).join('') : hex[1];
    return { rgb: [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)) as unknown as Rgb, alpha: 1 };
  }
  const fn = /^rgba?\(([^)]*)\)$/i.exec(s);
  if (fn) {
    const parts = fn[1].split(',').map((p) => Number(p.trim()));
    if ((parts.length === 3 || parts.length === 4) && parts.every(Number.isFinite)) {
      return { rgb: [parts[0], parts[1], parts[2]], alpha: parts[3] ?? 1 };
    }
  }
  throw new Error(`not a colour: ${css}`);
}

/** `top` at `alpha` painted over `base`, as the browser blends it (unrounded). */
export function over(base: Rgb, top: Rgb, alpha: number): Rgb {
  return [0, 1, 2].map((i) => base[i] * (1 - alpha) + top[i] * alpha) as unknown as Rgb;
}

const channel = (v: number) => {
  const c = v / 255;
  return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
};

/** WCAG relative luminance. */
export function luminance(c: Rgb): number {
  return 0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2]);
}

/** WCAG contrast ratio, 1 to 21, in either order. */
export function contrastRatio(a: Rgb, b: Rgb): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

/**
 * The declarations of every rule whose selector list includes `selector` exactly, later rules
 * winning. Reads innermost rules only (inside `@layer` and `@media` too); comments are ignored.
 */
export function cssDeclarations(css: string, selector: string): Record<string, string> {
  const out: Record<string, string> = {};
  const clean = css.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const m of clean.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const selectors = m[1].split(',').map((s) => s.trim().replace(/\s+/g, ' '));
    if (!selectors.includes(selector)) continue;
    for (const decl of m[2].split(';')) {
      const at = decl.indexOf(':');
      if (at > 0) out[decl.slice(0, at).trim()] = decl.slice(at + 1).trim();
    }
  }
  return out;
}

/** The first colour in a value (`var(--x)` resolved through `tokens`), as CSS text. */
export function resolveColour(value: string, tokens: Record<string, string>): string {
  let v = value;
  for (let i = 0; i < 20 && /var\(/.test(v); i++) {
    v = v.replace(/var\((--[\w-]+)(?:\s*,\s*([^()]*))?\)/g, (_, name: string, fallback?: string) => {
      const t = tokens[name] ?? fallback;
      if (t === undefined) throw new Error(`unknown token ${name}`);
      return t;
    });
  }
  const found = /#[0-9a-f]{3,6}\b|rgba?\([^)]*\)/i.exec(v);
  if (!found) throw new Error(`no colour in ${value}`);
  return found[0];
}
