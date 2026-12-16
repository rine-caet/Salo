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

  const frame = TAPESTRY.size * TAPESTRY.cell + FRAME_PAD * 2;
  rect(ctx, FRAME, TAPESTRY.x - FRAME_PAD, TAPESTRY.y - FRAME_PAD, frame, frame);
  paintGrid(ctx, scene.tapestry, TAPESTRY, TAPESTRY.x, TAPESTRY.y);

  paintGrid(ctx, scene.hero, HERO, HERO.x, HERO.y + scene.bob);
  if (scene.pet) paintGrid(ctx, scene.pet, PET, PET.x, PET.y - scene.bob);
}

const round = (v: number) => Number(v.toFixed(2));

/** CSS `background` for the window: the orb over the sky, over the mockup's wall stops. */
export function dioramaBackground(sky: SkyVars): string {
  // The orb lives in the sky, which fills the top 48% of the window.
  const orbY = round(parseFloat(sky['--oy']) * 0.48);
  const orb = `radial-gradient(circle at ${sky['--ox']} ${orbY}%, ${sky['--orb']} 0 6px, transparent 7px)`;
  const wall =
    `linear-gradient(180deg, ${sky['--sky-top']} 0%, ${sky['--sky-low']} 48%, ` +
    `${WALL_LOW} 84%, ${WALL_FLOOR} 100%)`;
  return `${orb}, ${wall}`;
}
