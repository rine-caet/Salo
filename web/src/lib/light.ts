// Pure window-light engine: no imports, no DOM. The app shell writes the
// returned variables onto `.salo-shell` once a minute.

export type Phase = 'dawn' | 'day' | 'dusk' | 'night';
export type LightMode = 'auto' | Phase | 'sandstone';

export const LIGHT_VAR_NAMES = [
  '--canvas',
  '--card',
  '--raised',
  '--sun',
  '--sx',
  '--sy',
  '--shx',
  '--skew',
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
  shx: number; // px
  skew: number; // deg
  shaftO: number;
  lamp: number; // alpha of the amber lamp glow
  tint: Rgba;
}

// Surfaces: spec §6.2. Light values: light-and-polish mockup (.t-* rules, blend code), except
// the dawn, day and dusk sun alphas: about 0.3 of the mockup's (.34, .24, .38), so muted text keeps
// 4.5:1 where the glow and the shaft meet on the canvas (spec §6.3; lightContrast.test.ts).
const LOOKS: Record<Phase, Look> = {
  night: {
    canvas: [22, 18, 16], card: [32, 26, 22], raised: [42, 35, 29],
    sun: [90, 150, 160, 0.14], sx: 60, sy: -15, shx: 50, skew: -6, shaftO: 0.25, lamp: 0.2,
    tint: [59, 122, 117, 0.1],
  },
  dawn: {
    canvas: [28, 25, 27], card: [37, 32, 35], raised: [46, 40, 44],
    sun: [242, 170, 135, 0.1], sx: 10, sy: -5, shx: -8, skew: 18, shaftO: 0.55, lamp: 0,
    tint: [220, 150, 140, 0.11],
  },
  day: {
    canvas: [33, 27, 23], card: [44, 36, 30], raised: [56, 46, 38],
    sun: [255, 231, 188, 0.072], sx: 50, sy: -12, shx: 40, skew: 4, shaftO: 0.5, lamp: 0,
    tint: [255, 230, 190, 0.07],
  },
  dusk: {
    canvas: [31, 25, 21], card: [42, 34, 28], raised: [53, 43, 35],
    sun: [217, 150, 67, 0.11], sx: 94, sy: 8, shx: 86, skew: -22, shaftO: 0.6, lamp: 0.06,
    tint: [217, 150, 67, 0.13],
  },
};

// Sandstone: the owner's light palette ([data-theme="sun"]) with a static, soft window light.
const SANDSTONE: Look = {
  canvas: [245, 239, 230], card: [251, 247, 241], raised: [239, 231, 218],
  sun: [255, 226, 170, 0.28], sx: 50, sy: -12, shx: 40, skew: 4, shaftO: 0.3, lamp: 0,
  tint: [255, 230, 190, 0.08],
};

interface Sky {
  top: Rgb;
  low: Rgb;
  orb: Rgb;
  ox: number; // %
  oy: number; // %
}

// Light-and-polish mockup: the `--sky` stops and the orb of each `.t-*` rule. The dawn orb sits
// at 29% rather than the reference's 14%: in the window it would be hidden behind the tapestry.
const SKIES: Record<Phase, Sky> = {
  dawn: { top: [74, 58, 82], low: [201, 138, 115], orb: [246, 201, 160], ox: 29, oy: 66 },
  day: { top: [143, 179, 196], low: [233, 216, 184], orb: [255, 241, 201], ox: 50, oy: 30 },
  dusk: { top: [90, 64, 104], low: [224, 144, 90], orb: [255, 196, 107], ox: 84, oy: 72 },
  night: { top: [15, 26, 38], low: [38, 58, 74], orb: [232, 228, 208], ox: 72, oy: 34 },
};

const LAMP_RGB = [217, 150, 67] as const;

// Hours of the day -> look. 24:00 wraps back to night.
const KEYFRAMES: readonly (readonly [number, Phase])[] = [
  [0, 'night'], [4.5, 'night'], [6.5, 'dawn'], [8.5, 'dawn'], [10.5, 'day'],
  [16, 'day'], [18, 'dusk'], [20, 'dusk'], [22, 'night'], [24, 'night'],
];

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
    '--shx': `${num(lerp(a.shx, b.shx, t))}px`,
    '--skew': `${num(lerp(a.skew, b.skew, t))}deg`,
    '--shaft-o': lerp(a.shaftO, b.shaftO, t).toFixed(3),
    '--lamp': rgba(LAMP_RGB, lerp(a.lamp, b.lamp, t)),
    '--tint': rgba(tint, tint[3]),
  };
}

export function phaseAt(minuteOfDay: number): Phase {
  const m = Math.floor(wrapMinute(minuteOfDay));
  if (m >= 300 && m < 540) return 'dawn';
  if (m >= 540 && m < 1020) return 'day';
  if (m >= 1020 && m < 1260) return 'dusk';
  return 'night';
}

// The two keyframes around a time of day, and how far between them it is.
function blendAt(minuteOfDay: number): { from: Phase; to: Phase; t: number } {
  const h = wrapMinute(minuteOfDay) / 60;
  let i = 0;
  while (i < KEYFRAMES.length - 2 && h > KEYFRAMES[i + 1][0]) i++;
  const [h0, from] = KEYFRAMES[i];
  const [h1, to] = KEYFRAMES[i + 1];
  const t = h1 === h0 ? 0 : Math.min(1, Math.max(0, (h - h0) / (h1 - h0)));
  return { from, to, t };
}

export function lightAt(minuteOfDay: number): LightVars {
  const { from, to, t } = blendAt(minuteOfDay);
  return render(LOOKS[from], LOOKS[to], t);
}

export function lightFor(mode: LightMode, minuteOfDay: number): LightVars {
  if (mode === 'auto') return lightAt(minuteOfDay);
  const look = mode === 'sandstone' ? SANDSTONE : LOOKS[mode];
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

/** The diorama window's sky: 'auto' blends the keyframes, a phase holds it, sandstone is day. */
export function skyFor(mode: LightMode, minuteOfDay: number): SkyVars {
  if (mode === 'auto') {
    const { from, to, t } = blendAt(minuteOfDay);
    return renderSky(SKIES[from], SKIES[to], t);
  }
  const sky = SKIES[mode === 'sandstone' ? 'day' : mode];
  return renderSky(sky, sky, 0);
}

export function minuteOfDay(d: Date): number {
  return d.getHours() * 60 + d.getMinutes();
}
