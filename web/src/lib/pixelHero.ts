//! 16x16 layered SVG pixel-art engine for Salo Quests heroes, shop items, and painter tools.

import type { HeroProfileDto } from './types';

export type PixelGrid16 = (string | null)[][];

export const HAIR_STYLES: { id: string; label: string }[] = [
  { id: 'spiky', label: 'Spiky' },
  { id: 'bob', label: 'Bob' },
  { id: 'bun', label: 'Top Bun' },
  { id: 'long', label: 'Long' },
  { id: 'curly', label: 'Curly' },
  { id: 'buzz', label: 'Short' },
];

export const SKIN_TONES = [
  '#fde2c4',
  '#f1c27d',
  '#e0ac69',
  '#c68642',
  '#8d5524',
  '#5c3818',
];

export const HAIR_COLORS = [
  '#1f2937',
  '#4a2c18',
  '#854d0e',
  '#eab308',
  '#dc2626',
  '#0284c7',
  '#7c3aed',
  '#e2e8f0',
];

export const PAINTER_PALETTE = [
  '#0f172a',
  '#ffffff',
  '#94a3b8',
  '#f1c27d',
  '#c68642',
  '#78350f',
  '#ef4444',
  '#f97316',
  '#f59e0b',
  '#eab308',
  '#22c55e',
  '#14b8a6',
  '#38bdf8',
  '#3b82f6',
  '#a78bfa',
  '#ec4899',
];

/** A `size`×`size` grid of empty cells (16 for the hero, 12 for the tapestry). */
export function createEmptyGrid(size: number): PixelGrid16 {
  return Array.from({ length: size }, () => Array<string | null>(size).fill(null));
}

/**
 * A deep copy at `size`×`size`. Missing rows and cells are padded with null, and anything that
 * is not a colour string (an old or damaged cache) becomes null, so the result always draws.
 */
export function cloneGrid(grid: PixelGrid16, size: number): PixelGrid16 {
  const rows: unknown = grid;
  return Array.from({ length: size }, (_, y) => {
    const row: unknown = Array.isArray(rows) ? rows[y] : undefined;
    return Array.from({ length: size }, (_, x) => {
      const cell: unknown = Array.isArray(row) ? row[x] : undefined;
      return typeof cell === 'string' ? cell : null;
    });
  });
}

export function createEmptyGrid16(): PixelGrid16 {
  return createEmptyGrid(16);
}

export function cloneGrid16(grid: PixelGrid16): PixelGrid16 {
  return cloneGrid(grid, 16);
}

export function shadeHex(hex: string, factor: number): string {
  const clean = hex.trim().replace(/^#/, '');
  if (clean.length < 6) return '#1f2937';
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if ([r, g, b].some(Number.isNaN)) return '#1f2937';
  const clampByte = (v: number) => Math.max(0, Math.min(255, Math.round(v)));
  const nr = clampByte(r * factor).toString(16).padStart(2, '0');
  const ng = clampByte(g * factor).toString(16).padStart(2, '0');
  const nb = clampByte(b * factor).toString(16).padStart(2, '0');
  return `#${nr}${ng}${nb}`;
}

function stampPattern(
  grid: (string | null)[][],
  rows: string[],
  palette: Record<string, string>,
  offsetX = 0,
  offsetY = 0,
) {
  for (let y = 0; y < rows.length; y++) {
    const line = rows[y];
    for (let x = 0; x < line.length; x++) {
      const ch = line[x];
      if (ch === '.' || ch === ' ') continue;
      const color = palette[ch];
      if (!color) continue;
      const gx = x + offsetX;
      const gy = y + offsetY;
      if (gy >= 0 && gy < grid.length && gx >= 0 && gx < (grid[gy]?.length ?? 0)) {
        grid[gy][gx] = color;
      }
    }
  }
}

function drawBaseBody(grid: PixelGrid16, skinTone: string) {
  const skinShadow = shadeHex(skinTone, 0.84);
  const blush = '#f48fb1';
  const eye = '#111827';
  const boot = '#451a03';
  const bootHi = '#78350f';
  const pants = '#334155';

  // Head & ears
  stampPattern(
    grid,
    [
      '......ssss......',
      '.....ssssss.....',
      '....dssSSssd....',
      '....ssEssEss....',
      '....sbssssbs....',
      '.....dssssd.....',
    ],
    {
      s: skinTone,
      S: skinTone,
      d: skinShadow,
      E: eye,
      b: blush,
    },
    0,
    3,
  );

  // Arms, hands, legs & boots
  stampPattern(
    grid,
    [
      '....dddddddd....',
      '....s......s....',
      '....s......s....',
      '.....pp..pp.....',
      '.....pp..pp.....',
      '....Bbb..bbB....',
    ],
    {
      s: skinTone,
      d: skinShadow,
      p: pants,
      b: bootHi,
      B: boot,
    },
    0,
    10,
  );
}

function drawHair(grid: PixelGrid16, hairStyle: string, hairColor: string) {
  const hi = shadeHex(hairColor, 1.18);
  const sh = shadeHex(hairColor, 0.72);
  const pal = { h: hairColor, H: hi, s: sh };

  switch (hairStyle) {
    case 'bob':
      stampPattern(
        grid,
        [
          '.....hhhhhh.....',
          '....hHHHHHHh....',
          '...shhhhhhhhs...',
          '...shh....hhs...',
          '...sh......hs...',
          '...ss......ss...',
        ],
        pal,
        0,
        2,
      );
      break;
    case 'bun':
      stampPattern(
        grid,
        [
          '......HHHH......',
          '.....hhhhhh.....',
          '.....sHHHHs.....',
          '....hhhhhhhh....',
          '....sh....hs....',
        ],
        pal,
        0,
        1,
      );
      break;
    case 'long':
      stampPattern(
        grid,
        [
          '.....hhhhhh.....',
          '....hHHHHHHh....',
          '...shhhhhhhhs...',
          '...sh......hs...',
          '...sh......hs...',
          '...sh......hs...',
          '...ss......ss...',
          '...ss......ss...',
        ],
        pal,
        0,
        2,
      );
      break;
    case 'curly':
      stampPattern(
        grid,
        [
          '....Hh.HH.hH....',
          '...hhHHHHHHhh...',
          '...shhshhshhs...',
          '...sh......hs...',
          '...ss......ss...',
        ],
        pal,
        0,
        2,
      );
      break;
    case 'buzz':
      stampPattern(
        grid,
        [
          '.....hhhhhh.....',
          '....shHHHHhs....',
          '....s......s....',
        ],
        pal,
        0,
        3,
      );
      break;
    case 'spiky':
    default:
      stampPattern(
        grid,
        [
          '....H..H..H.....',
          '...hhHHHHHHhh...',
          '....shhhhhhs....',
          '....s.s..s.s....',
        ],
        pal,
        0,
        2,
      );
      break;
  }
}

function drawOutfit(grid: PixelGrid16, outfitId: string) {
  switch (outfitId) {
    case 'barong':
      // Embroidered translucent ivory Barong Tagalog + dark slacks
      stampPattern(
        grid,
        [
          '....iIIccIIi....',
          '...iiIIeeIIii...',
          '...iiIIeeIIii...',
          '....iIIeeIIi....',
          '.....pp..pp.....',
          '.....pp..pp.....',
          '....dbb..bbd....',
        ],
        {
          i: '#f1f5f9',
          I: '#ffffff',
          c: '#cbd5e1',
          e: '#eab308',
          p: '#1e293b',
          b: '#27272a',
          d: '#09090b',
        },
        0,
        9,
      );
      break;

    case 'kimono':
      // Indigo kimono with crossed lapels & warm amber obi sash
      stampPattern(
        grid,
        [
          '....kKwwwwwKk...',
          '...kkKkwwkKkk...',
          '...kkKooookKk...',
          '....kKOOOOkk....',
          '.....kK..Kk.....',
          '.....kK..Kk.....',
          '....wbb..bbw....',
        ],
        {
          k: '#1e3a8a',
          K: '#2563eb',
          w: '#f8fafc',
          o: '#f59e0b',
          O: '#d97706',
          b: '#78350f',
        },
        0,
        9,
      );
      break;

    case 'apron':
      // Culinary apron over slate tee
      stampPattern(
        grid,
        [
          '....ttWWWWtt....',
          '...ttWWWWWWtt...',
          '...ttWWppWWtt...',
          '....tWWWWWWt....',
          '.....dd..dd.....',
          '.....dd..dd.....',
          '....bbb..bbb....',
        ],
        {
          t: '#0284c7',
          W: '#ffffff',
          p: '#94a3b8',
          d: '#334155',
          b: '#451a03',
        },
        0,
        9,
      );
      break;

    case 'knight_armor':
      // Polished steel chestplate, pauldrons, greaves
      stampPattern(
        grid,
        [
          '...MllllllllM...',
          '...mllGGGGllm...',
          '...mllllllllm...',
          '....mMMMMMMm....',
          '.....ll..ll.....',
          '.....mm..mm.....',
          '....dmm..mmd....',
        ],
        {
          l: '#e2e8f0',
          M: '#94a3b8',
          m: '#64748b',
          G: '#f59e0b',
          d: '#334155',
        },
        0,
        9,
      );
      break;

    case 'adventurer_tunic':
    default:
      // Classic green adventurer tunic with leather belt & gold buckle
      stampPattern(
        grid,
        [
          '....ggGGGGgg....',
          '...ggGGGGGGgg...',
          '...ggBBBBBBgg...',
          '....gBBYYBBg....',
          '.....pp..pp.....',
          '.....pp..pp.....',
          '....dbb..bbd....',
        ],
        {
          g: '#15803d',
          G: '#22c55e',
          B: '#78350f',
          Y: '#facc15',
          p: '#334155',
          b: '#92400e',
          d: '#451a03',
        },
        0,
        9,
      );
      break;
  }
}

function drawHat(grid: PixelGrid16, hatId: string | null) {
  if (!hatId) return;
  switch (hatId) {
    case 'salakot':
      stampPattern(
        grid,
        [
          '.......FF.......',
          '......yYYy......',
          '....yyyyyyyy....',
          '..yyYYYYYYYYyy..',
        ],
        {
          F: '#cbd5e1',
          y: '#b45309',
          Y: '#f59e0b',
        },
        0,
        0,
      );
      break;

    case 'straw_hat':
      stampPattern(
        grid,
        [
          '.....yyyyyy.....',
          '....yYYYYYYy....',
          '....rRRRRRRr....',
          '..yyYYYYYYYYyy..',
        ],
        {
          y: '#ca8a04',
          Y: '#fde047',
          r: '#b91c1c',
          R: '#ef4444',
        },
        0,
        0,
      );
      break;

    case 'samurai_helmet':
      stampPattern(
        grid,
        [
          '....G......G....',
          '.....G.GG.G.....',
          '....kkkkkkkk....',
          '...kKKKKKKKKk...',
          '...k........k...',
        ],
        {
          G: '#facc15',
          k: '#1e293b',
          K: '#475569',
        },
        0,
        0,
      );
      break;

    case 'chef_toque':
      stampPattern(
        grid,
        [
          '....wWWWWWWw....',
          '...wWWWWWWWWw...',
          '....wWWWWWWw....',
          '....cCCCCCCc....',
        ],
        {
          W: '#ffffff',
          w: '#e2e8f0',
          c: '#cbd5e1',
          C: '#f1f5f9',
        },
        0,
        0,
      );
      break;

    case 'wizard_hat':
      stampPattern(
        grid,
        [
          '.......bb.......',
          '......bYYb......',
          '.....bbbbbb.....',
          '...bbBBBBBBbb...',
        ],
        {
          b: '#1e3a8a',
          B: '#2563eb',
          Y: '#facc15',
        },
        0,
        0,
      );
      break;
  }
}

function drawAccessory(grid: PixelGrid16, accessoryId: string | null) {
  if (!accessoryId) return;
  switch (accessoryId) {
    case 'wooden_spoon':
      stampPattern(
        grid,
        [
          '............bb..',
          '...........bBBb.',
          '............bb..',
          '............b...',
          '............b...',
          '............b...',
        ],
        { b: '#78350f', B: '#d97706' },
        0,
        7,
      );
      break;

    case 'katana':
      stampPattern(
        grid,
        [
          '..............l.',
          '.............l..',
          '............l...',
          '...........G....',
          '..........h.....',
        ],
        { l: '#e2e8f0', G: '#facc15', h: '#7f1d1d' },
        0,
        6,
      );
      break;

    case 'lantern':
      stampPattern(
        grid,
        [
          '...........kk...',
          '..........rRRr..',
          '..........rYYr..',
          '..........rRRr..',
          '...........kk...',
        ],
        { k: '#1e293b', r: '#dc2626', R: '#f97316', Y: '#fef08a' },
        0,
        9,
      );
      break;

    case 'rice_bowl':
      stampPattern(
        grid,
        [
          '...........ww...',
          '..........WWWW..',
          '..........bbbb..',
          '...........bb...',
        ],
        { W: '#ffffff', w: '#e2e8f0', b: '#0284c7' },
        0,
        10,
      );
      break;
  }
}

export function getPetSprite(petId: string | null): (string | null)[][] | null {
  if (!petId) return null;
  const petGrid: (string | null)[][] = Array.from({ length: 7 }, () =>
    Array<string | null>(7).fill(null),
  );

  switch (petId) {
    case 'shiba_inu':
      stampPattern(
        petGrid,
        [
          '.o...o.',
          '.ooooo.',
          '.oEwEo.',
          '.owwwo.',
          '..ooo.o',
          '..oooo.',
          '..o..o.',
        ],
        { o: '#f97316', w: '#fef3c7', E: '#111827' },
      );
      break;
    case 'tarsier':
      stampPattern(
        petGrid,
        [
          '.b...b.',
          '..bbb..',
          '.bWBWb.',
          '..bbb..',
          '..bbb.b',
          '..b.b..',
        ],
        { b: '#78350f', W: '#fef3c7', B: '#111827' },
        0,
        1,
      );
      break;
    case 'calico_cat':
      stampPattern(
        petGrid,
        [
          '.o...k.',
          '.owwww.',
          '.oEwEk.',
          '..www..',
          '..wwo.o',
          '..w..w.',
        ],
        { o: '#f97316', k: '#1f2937', w: '#ffffff', E: '#111827' },
        0,
        1,
      );
      break;
    case 'mini_slime':
      stampPattern(
        petGrid,
        [
          '...g...',
          '..gGg..',
          '.gGGGg.',
          '.gEwEg.',
          '.ggggg.',
        ],
        { g: '#16a34a', G: '#4ade80', E: '#111827', w: '#dcfce7' },
        0,
        2,
      );
      break;
    default:
      return null;
  }
  return petGrid;
}

export function composeHeroGrid16(
  profile: Pick<
    HeroProfileDto,
    'skin_tone' | 'hair_style' | 'hair_color' | 'outfit' | 'hat' | 'accessory'
  >,
): PixelGrid16 {
  const grid = createEmptyGrid16();
  drawBaseBody(grid, profile.skin_tone || '#f1c27d');
  drawOutfit(grid, profile.outfit || 'adventurer_tunic');
  drawHair(grid, profile.hair_style || 'spiky', profile.hair_color || '#2b2b2b');
  drawHat(grid, profile.hat);
  drawAccessory(grid, profile.accessory);
  return grid;
}

export function getShopItemIconGrid(itemId: string): PixelGrid16 {
  const grid = createEmptyGrid16();
  if (['salakot', 'straw_hat', 'samurai_helmet', 'chef_toque', 'wizard_hat'].includes(itemId)) {
    const tmp = createEmptyGrid16();
    drawHat(tmp, itemId);
    for (let y = 0; y < 8; y++) {
      for (let x = 0; x < 16; x++) {
        if (tmp[y][x]) grid[y + 5][x] = tmp[y][x];
      }
    }
    return grid;
  }

  if (
    ['adventurer_tunic', 'barong', 'kimono', 'apron', 'knight_armor'].includes(itemId)
  ) {
    const tmp = createEmptyGrid16();
    drawOutfit(tmp, itemId);
    for (let y = 8; y < 16; y++) {
      for (let x = 0; x < 16; x++) {
        if (tmp[y][x]) grid[y - 4][x] = tmp[y][x];
      }
    }
    return grid;
  }

  if (['wooden_spoon', 'katana', 'lantern', 'rice_bowl'].includes(itemId)) {
    const tmp = createEmptyGrid16();
    drawAccessory(tmp, itemId);
    for (let y = 0; y < 16; y++) {
      for (let x = 0; x < 16; x++) {
        if (tmp[y][x]) grid[Math.max(0, y - 2)][Math.max(0, x - 5)] = tmp[y][x];
      }
    }
    return grid;
  }

  const pet = getPetSprite(itemId);
  if (pet) {
    for (let y = 0; y < pet.length; y++) {
      for (let x = 0; x < pet[y].length; x++) {
        if (pet[y][x]) grid[y + 5][x + 4] = pet[y][x];
      }
    }
  }
  return grid;
}
