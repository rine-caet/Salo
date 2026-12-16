// The Hero tab's study-window scene: pure drawing against a structural context, so tests can
// record the rects. Imports are type-only so `node --test` runs this file directly.

import type { SkyVars } from './light.ts';
import type { PixelGrid } from './types/hero.ts';

export const DIORAMA_W = 300;
export const DIORAMA_H = 158;

/** The subset of CanvasRenderingContext2D the scene needs. */
export interface DioramaCtx {
  fillStyle: string | object;
  imageSmoothingEnabled: boolean;
  fillRect(x: number, y: number, w: number, h: number): void;
  clearRect(x: number, y: number, w: number, h: number): void;
}

export interface DioramaScene {
  hero: PixelGrid;
  pet: PixelGrid | null;
  tapestry: PixelGrid;
  /** 0 or -2 (the idle bob). The hero moves with it and the pet against it. */
  bob: number;
}

const SILL_Y = 134;
const HERO = { size: 16, cell: 6, x: 102, y: 38 };
const PET = { size: 7, cell: 5, x: 214, y: 99 };
const TAPESTRY = { size: 12, cell: 4, x: 18, y: 18 };
const FRAME_PAD = 3;
const LIGHT_COUNT = 11;

/** The dark frame behind the tapestry, in scene (canvas) pixels. */
export const TAPESTRY_FRAME = {
  x: TAPESTRY.x - FRAME_PAD,
  y: TAPESTRY.y - FRAME_PAD,
  w: TAPESTRY.size * TAPESTRY.cell + FRAME_PAD * 2,
  h: TAPESTRY.size * TAPESTRY.cell + FRAME_PAD * 2,
};

/** The sky fills the top 48% of the window; the orb's `--oy` is a share of that band. */
const SKY_BAND = 0.48;
/** Outer radius of the drawn orb: a 6px disc with a 1px soft edge. */
export const ORB_RADIUS = 7;

// Scene colours are data (the mockup's study window), not theme styling.
const SILL = '#3b2b20';
const SILL_LIP = '#523c2e';
const FRAME = '#2a201a';
const LIGHTS = ['#d99643', '#f8e3a3'] as const;

/** Wall stops under the sky, from the mockup's `.study-window`. */
const WALL_LOW = '#4a3526';
const WALL_FLOOR = '#6d462b';

function rect(ctx: DioramaCtx, colour: string, x: number, y: number, w: number, h: number): void {
  ctx.fillStyle = colour;
  ctx.fillRect(x, y, w, h);
}

/** Paints a grid cell by cell. Grids are cropped to their slot so a bad one cannot spill out. */
function paintGrid(
  ctx: DioramaCtx,
  grid: PixelGrid,
  slot: { size: number; cell: number },
  x0: number,
  y0: number,
): void {
  const rows = Math.min(grid.length, slot.size);
  for (let y = 0; y < rows; y++) {
    const row = grid[y];
    const cols = Math.min(row?.length ?? 0, slot.size);
    for (let x = 0; x < cols; x++) {
      const colour = row[x];
      if (colour) rect(ctx, colour, x0 + x * slot.cell, y0 + y * slot.cell, slot.cell, slot.cell);
    }
  }
}

export function drawDiorama(ctx: DioramaCtx, scene: DioramaScene): void {
  ctx.imageSmoothingEnabled = false;
  ctx.clearRect(0, 0, DIORAMA_W, DIORAMA_H);

  rect(ctx, SILL, 0, SILL_Y, DIORAMA_W, DIORAMA_H - SILL_Y);
  rect(ctx, SILL_LIP, 0, SILL_Y, DIORAMA_W, 4);

  for (let i = 0; i < LIGHT_COUNT; i++) {
    rect(ctx, LIGHTS[i % 2], 12 + i * 26, 6 + (i % 2) * 3, 3, 3);
  }

  rect(ctx, FRAME, TAPESTRY_FRAME.x, TAPESTRY_FRAME.y, TAPESTRY_FRAME.w, TAPESTRY_FRAME.h);
  paintGrid(ctx, scene.tapestry, TAPESTRY, TAPESTRY.x, TAPESTRY.y);

  paintGrid(ctx, scene.hero, HERO, HERO.x, HERO.y + scene.bob);
  if (scene.pet) paintGrid(ctx, scene.pet, PET, PET.x, PET.y - scene.bob);
}

const round = (v: number) => Number(v.toFixed(2));

/** Where the orb is drawn, in scene (canvas) pixels. */
export function orbCentre(sky: SkyVars): { x: number; y: number } {
  return {
    x: (parseFloat(sky['--ox']) / 100) * DIORAMA_W,
    y: ((parseFloat(sky['--oy']) * SKY_BAND) / 100) * DIORAMA_H,
  };
}

/**
 * CSS `background` for the window: the orb over the sky, over the mockup's wall stops.
 * The window can be wider than the scene (the canvas is centred), so the orb layer is sized and
 * centred like the canvas, and `--ox`/`--oy` are shares of the scene at every window width.
 */
export function dioramaBackground(sky: SkyVars): string {
  const orbY = round(parseFloat(sky['--oy']) * SKY_BAND);
  const orb =
    `radial-gradient(circle at ${sky['--ox']} ${orbY}%, ${sky['--orb']} 0 ${ORB_RADIUS - 1}px, ` +
    `transparent ${ORB_RADIUS}px) center / min(100%, ${DIORAMA_W}px) 100% no-repeat`;
  const wall =
    `linear-gradient(180deg, ${sky['--sky-top']} 0%, ${sky['--sky-low']} 48%, ` +
    `${WALL_LOW} 84%, ${WALL_FLOOR} 100%)`;
  return `${orb}, ${wall}`;
}
