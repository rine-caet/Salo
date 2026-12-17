// Pure window-light engine: no imports, no DOM. The app shell writes the
// returned variables onto `.salo-shell` once a minute.
//
// v0.3.0: eight phases, a fixed window, the sun crossing east to west. The shaft hangs from
// the window (WindowLight.svelte keeps its top edge fixed): it slants right in the morning,
// stands short and upright at midday and slants long to the left at golden hour.

export type Phase = 'night' | 'dawn' | 'morning' | 'midday' | 'afternoon' | 'late' | 'golden' | 'dusk';
export type LightMode = 'auto' | 'morning' | 'midday' | 'golden' | 'night';
import type { Theme } from './themes';
export type { Theme } from './themes';

export const PHASES: readonly Phase[] = [
  'night', 'dawn', 'morning', 'midday', 'afternoon', 'late', 'golden', 'dusk',
];

export const LIGHT_VAR_NAMES = [
  '--canvas',
  '--card',
  '--raised',
  '--sun',
  '--sx',
  '--sy',
  '--skew',
  '--shaft-h',
  '--shaft-o',
  '--lamp',
  '--tint',
] as const;

export type LightVars = Record<(typeof LIGHT_VAR_NAMES)[number], string>;

// The Hero tab's diorama window: sky stops and the sun/moon orb (colours `rgb(r, g, b)`, orb
// position in %). Phases and blending are the room light's, so the two can never disagree.
export const SKY_VAR_NAMES = ['--sky-top', '--sky-low', '--orb', '--ox', '--oy'] as const;

export type SkyVars = Record<(typeof SKY_VAR_NAMES)[number], string>;

type Rgb = readonly [number, number, number];
type Rgba = readonly [number, number, number, number];

interface Look {
  canvas: Rgb;
  card: Rgb;
  raised: Rgb;
  sun: Rgba;
  sx: number; // %
  sy: number; // %
  skew: number; // deg, within ±28
  shaftH: number; // dvh
  shaftO: number; // ≤ 0.6
  lamp: number; // alpha of the amber lamp glow
  tint: Rgba;
}

// Walnut. Midday's sun alpha is the strongest that keeps muted text at 4.5:1 where the glow and
// the shaft meet on the canvas (lightContrast.test.ts); every other phase sits below it, so
// noon stays the brightest. Prominence otherwise comes from the shaft's size and slant.
const LOOKS: Record<Phase, Look> = {
  night: {
    canvas: [22, 18, 16], card: [32, 26, 22], raised: [42, 35, 29],
    sun: [90, 150, 160, 0.08], sx: 60, sy: -15, skew: 0, shaftH: 60, shaftO: 0.25, lamp: 0.2,
    tint: [59, 122, 117, 0.1],
  },
  dawn: {
    canvas: [28, 25, 27], card: [37, 32, 35], raised: [46, 40, 44],
    sun: [242, 170, 135, 0.07], sx: 12, sy: -4, skew: 24, shaftH: 78, shaftO: 0.4, lamp: 0.04,
    tint: [220, 150, 140, 0.11],
  },
  morning: {
    canvas: [31, 26, 24], card: [42, 35, 31], raised: [53, 44, 39],
    sun: [255, 214, 160, 0.08], sx: 30, sy: -10, skew: 14, shaftH: 64, shaftO: 0.5, lamp: 0,
    tint: [255, 220, 170, 0.08],
  },
  midday: {
    canvas: [33, 27, 23], card: [44, 36, 30], raised: [56, 46, 38],
    sun: [255, 236, 196, 0.095], sx: 50, sy: -14, skew: 0, shaftH: 44, shaftO: 0.6, lamp: 0,
    tint: [255, 235, 200, 0.08],
  },
  afternoon: {
    canvas: [33, 27, 23], card: [44, 36, 30], raised: [56, 46, 38],
    sun: [255, 226, 180, 0.085], sx: 62, sy: -10, skew: -10, shaftH: 56, shaftO: 0.52, lamp: 0,
    tint: [255, 228, 185, 0.08],
  },
  late: {
    canvas: [32, 26, 22], card: [43, 35, 29], raised: [54, 44, 36],
    sun: [245, 196, 130, 0.08], sx: 72, sy: -4, skew: -18, shaftH: 68, shaftO: 0.48, lamp: 0.02,
    tint: [230, 170, 100, 0.1],
  },
  golden: {
    canvas: [31, 25, 21], card: [42, 34, 28], raised: [53, 43, 35],
    sun: [217, 150, 67, 0.1], sx: 86, sy: 4, skew: -26, shaftH: 82, shaftO: 0.46, lamp: 0.06,
    tint: [217, 150, 67, 0.13],
  },
  dusk: {
    canvas: [27, 22, 22], card: [37, 30, 30], raised: [47, 39, 38],
    sun: [170, 110, 130, 0.07], sx: 94, sy: 8, skew: -28, shaftH: 74, shaftO: 0.3, lamp: 0.14,
    tint: [140, 90, 110, 0.1],
  },
};

// Mossy cabin: walnut's surfaces with the channels turned green (r, g, b) -> (b, r, g).
const moss = (c: Rgb): Rgb => [c[2], c[0], c[1]];

interface Surfaces {
  canvas: Rgb;
  card: Rgb;
  raised: Rgb;
}

const hex = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as unknown as Rgb;
const surfaces = (canvas: string, card: string, raised: string): Surfaces => ({
  canvas: hex(canvas), card: hex(card), raised: hex(raised),
});

// Light themes: fixed surfaces under a soft warm light. The sun's strength follows walnut's day
// (noon brightest, `sun` at noon); its position, slant and size follow the sun.
const LIGHT_THEMES: Partial<Record<Theme, Surfaces & { sun: number }>> = {
  sandstone: { ...surfaces('#f5efe6', '#fbf7f1', '#efe7da'), sun: 0.28 },
  meadow: { ...surfaces('#e6ecdc', '#f3f6ec', '#d8e1cb'), sun: 0.28 },
  honey: { ...surfaces('#e9d6b4', '#f4e8d0', '#dcc59c'), sun: 0.28 },
  terracotta: { ...surfaces('#efdcd0', '#f8ece4', '#e4cdbd'), sun: 0.28 },
  driftwood: { ...surfaces('#cbbfae', '#d9cfc0', '#bdb09d'), sun: 0.28 },
};

// Mid themes: their own midday surfaces, moved through the day by walnut's offsets from midday,
// under walnut's light scaled by `sun`.
const MID_THEMES: Partial<Record<Theme, Surfaces & { sun: number }>> = {
  rainy: { ...surfaces('#34424c', '#3e4d59', '#495a67'), sun: 1 },
  heather: { ...surfaces('#443e58', '#4f486a', '#5b5378'), sun: 1 },
};

const clamp255 = (v: number) => Math.min(255, Math.max(0, v));
const shift = (base: Rgb, at: Rgb, noon: Rgb): Rgb => [
  clamp255(base[0] + at[0] - noon[0]),
  clamp255(base[1] + at[1] - noon[1]),
  clamp255(base[2] + at[2] - noon[2]),
];

function themed(look: Look, theme: Theme): Look {
  if (theme === 'mossy') {
    return { ...look, canvas: moss(look.canvas), card: moss(look.card), raised: moss(look.raised) };
  }
  const light = LIGHT_THEMES[theme];
  if (light) {
    const alpha = (light.sun * look.sun[3]) / LOOKS.midday.sun[3];
    return {
      ...look,
      canvas: light.canvas, card: light.card, raised: light.raised,
      sun: [255, 226, 170, alpha], shaftO: 0.3, lamp: 0, tint: [255, 230, 190, 0.08],
    };
  }
  const mid = MID_THEMES[theme];
  if (mid) {
    const noon = LOOKS.midday;
    return {
      ...look,
      canvas: shift(mid.canvas, look.canvas, noon.canvas),
      card: shift(mid.card, look.card, noon.card),
      raised: shift(mid.raised, look.raised, noon.raised),
      sun: [look.sun[0], look.sun[1], look.sun[2], look.sun[3] * mid.sun],
      tint: [look.tint[0], look.tint[1], look.tint[2], look.tint[3] * mid.sun],
    };
  }
  return look;
}

interface Sky {
  top: Rgb;
  low: Rgb;
  orb: Rgb;
  ox: number; // %
  oy: number; // %
}

// The diorama window's sky; the orb crosses east (left) to west (right) through the day.
const SKIES: Record<Phase, Sky> = {
  night: { top: [15, 26, 38], low: [38, 58, 74], orb: [232, 228, 208], ox: 72, oy: 34 },
  dawn: { top: [74, 58, 82], low: [201, 138, 115], orb: [246, 201, 160], ox: 22, oy: 66 },
  morning: { top: [118, 150, 178], low: [226, 196, 160], orb: [255, 226, 180], ox: 34, oy: 44 },
  midday: { top: [143, 179, 196], low: [233, 216, 184], orb: [255, 241, 201], ox: 50, oy: 30 },
  afternoon: { top: [136, 170, 190], low: [232, 210, 176], orb: [255, 236, 190], ox: 60, oy: 38 },
  late: { top: [116, 132, 160], low: [230, 180, 130], orb: [255, 216, 150], ox: 70, oy: 52 },
  golden: { top: [90, 64, 104], low: [224, 144, 90], orb: [255, 196, 107], ox: 80, oy: 66 },
  dusk: { top: [52, 40, 72], low: [120, 80, 96], orb: [240, 170, 140], ox: 88, oy: 76 },
};

const LAMP_RGB = [217, 150, 67] as const;

// Phase starts (minute of day), in order from midnight.
const STARTS: readonly (readonly [number, Phase])[] = [
  [300, 'dawn'], [390, 'morning'], [660, 'midday'], [840, 'afternoon'],
  [960, 'late'], [1050, 'golden'], [1140, 'dusk'], [1260, 'night'],
];

// Each change of phase blends over an hour centred on the boundary (sunrise over an hour and
// a half: the sky changes most there); between blends a phase holds its look.
const blendFor = (p: Phase) => (p === 'dawn' ? 45 : 30);
const KEYFRAMES: readonly (readonly [number, Phase])[] = (() => {
  const out: [number, Phase][] = [[0, 'night']];
  let prev: Phase = 'night';
  for (const [m, p] of STARTS) {
    out.push([m - blendFor(p), prev], [m + blendFor(p), p]);
    prev = p;
  }
  out.push([1440, 'night']);
  return out;
})();

const MINUTES_PER_DAY = 1440;

function wrapMinute(m: number): number {
  if (!Number.isFinite(m)) return 0;
  return ((m % MINUTES_PER_DAY) + MINUTES_PER_DAY) % MINUTES_PER_DAY;
}

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const num = (v: number) => String(Number(v.toFixed(3)));
const rgb = (c: readonly number[]) =>
  `rgb(${Math.round(c[0])}, ${Math.round(c[1])}, ${Math.round(c[2])})`;
const rgba = (c: readonly number[], a: number) =>
  `rgba(${Math.round(c[0])}, ${Math.round(c[1])}, ${Math.round(c[2])}, ${a.toFixed(3)})`;
const mix3 = (a: Rgb, b: Rgb, t: number): Rgb => [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)];
const mix4 = (a: Rgba, b: Rgba, t: number): Rgba => [
  lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t), lerp(a[3], b[3], t),
];

function render(a: Look, b: Look, t: number): LightVars {
  const sun = mix4(a.sun, b.sun, t);
  const tint = mix4(a.tint, b.tint, t);
  return {
    '--canvas': rgb(mix3(a.canvas, b.canvas, t)),
    '--card': rgb(mix3(a.card, b.card, t)),
    '--raised': rgb(mix3(a.raised, b.raised, t)),
    '--sun': rgba(sun, sun[3]),
    '--sx': `${num(lerp(a.sx, b.sx, t))}%`,
    '--sy': `${num(lerp(a.sy, b.sy, t))}%`,
    '--skew': `${num(lerp(a.skew, b.skew, t))}deg`,
    '--shaft-h': `${num(lerp(a.shaftH, b.shaftH, t))}dvh`,
    '--shaft-o': lerp(a.shaftO, b.shaftO, t).toFixed(3),
    '--lamp': rgba(LAMP_RGB, lerp(a.lamp, b.lamp, t)),
    '--tint': rgba(tint, tint[3]),
  };
}

export function phaseAt(minuteOfDay: number): Phase {
  const m = Math.floor(wrapMinute(minuteOfDay));
  let phase: Phase = 'night';
  for (const [start, p] of STARTS) if (m >= start) phase = p;
  return phase;
}

// The two keyframes around a time of day, and how far between them it is.
function blendAt(minuteOfDay: number): { from: Phase; to: Phase; t: number } {
  const m = wrapMinute(minuteOfDay);
  let i = 0;
  while (i < KEYFRAMES.length - 2 && m > KEYFRAMES[i + 1][0]) i++;
  const [m0, from] = KEYFRAMES[i];
  const [m1, to] = KEYFRAMES[i + 1];
  const t = m1 === m0 ? 0 : Math.min(1, Math.max(0, (m - m0) / (m1 - m0)));
  return { from, to, t };
}

export function lightAt(minuteOfDay: number, theme: Theme = 'walnut'): LightVars {
  const { from, to, t } = blendAt(minuteOfDay);
  return render(themed(LOOKS[from], theme), themed(LOOKS[to], theme), t);
}

export function lightFor(mode: LightMode, minuteOfDay: number, theme: Theme = 'walnut'): LightVars {
  if (mode === 'auto') return lightAt(minuteOfDay, theme);
  const look = themed(LOOKS[mode], theme);
  return render(look, look, 0);
}

function renderSky(a: Sky, b: Sky, t: number): SkyVars {
  return {
    '--sky-top': rgb(mix3(a.top, b.top, t)),
    '--sky-low': rgb(mix3(a.low, b.low, t)),
    '--orb': rgb(mix3(a.orb, b.orb, t)),
    '--ox': `${num(lerp(a.ox, b.ox, t))}%`,
    '--oy': `${num(lerp(a.oy, b.oy, t))}%`,
  };
}

/** The diorama window's sky: 'auto' blends the keyframes, a fixed mode holds its phase. */
export function skyFor(mode: LightMode, minuteOfDay: number): SkyVars {
  if (mode === 'auto') {
    const { from, to, t } = blendAt(minuteOfDay);
    return renderSky(SKIES[from], SKIES[to], t);
  }
  const sky = SKIES[mode];
  return renderSky(sky, sky, 0);
}

export function minuteOfDay(d: Date): number {
  return d.getHours() * 60 + d.getMinutes();
}
