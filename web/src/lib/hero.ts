// Pure Hero rules: request paths, note and hearth rules, the recap overlay and the tapestry
// presets. Imports are type-only so `node --test` runs this file directly.

import type { RejectedOp } from './outbox.ts';
import type { BossStatusDto, HeroDraft, PendingRecap, PixelGrid, RecapDto } from './types/hero.ts';
import type { RpgDeltaResult } from './types.ts';

export const HEARTH_XP = 20;
export const HEARTH_HP = 4;
export const NOTE_MAX_CHARS = 280;
export const RECAP_GLOW_FROM_MINUTE = 18 * 60;
export const TAPESTRY_SIZE = 12;

/** The mockup's painter colours (lowercase hex, so they compare equal to saved cells). */
export const TAPESTRY_PALETTE: readonly string[] = [
  '#d99643',
  '#6b8e5b',
  '#3b7a75',
  '#c45d4b',
  '#f4ece1',
  '#5c4033',
];

// --- Request shapes -----------------------------------------------------------------------
// Every Hero request carries the device's local `today`; without it the server falls back to
// its own UTC date, which is a different day for an owner east or west of UTC.

export function bossPath(today: string): string {
  return `/api/v1/hero/boss?date=${today}`;
}

export function recapPath(date: string, today: string): string {
  return `/api/v1/hero/recap/${date}?today=${today}`;
}

export function claimHearthOp(date: string, today: string): { date: string; today: string } {
  return { date, today };
}

// --- Dates --------------------------------------------------------------------------------

/** UTC arithmetic on a `YYYY-MM-DD` string, so DST never shifts the result. */
export function addDaysIso(iso: string, n: number): string {
  const [y, m, d] = iso.split('-').map(Number);
  const dt = new Date(Date.UTC(y, m - 1, d + n));
  const ny = String(dt.getUTCFullYear()).padStart(4, '0');
  const nm = String(dt.getUTCMonth() + 1).padStart(2, '0');
  const nd = String(dt.getUTCDate()).padStart(2, '0');
  return `${ny}-${nm}-${nd}`;
}

/** The Monday of the week `today` is in: the server's `week_start` for the weekly boss. */
export function weekStartIso(today: string): string {
  const [y, m, d] = today.split('-').map(Number);
  const weekday = new Date(Date.UTC(y, m - 1, d)).getUTCDay(); // 0 is Sunday
  return addDaysIso(today, -((weekday + 6) % 7));
}

/** A boss kept on the device, if it is this week's; last week's boss is not shown in a new week. */
export function bossForWeek(boss: BossStatusDto | undefined | null, today: string): BossStatusDto | null {
  return boss && boss.week_start === weekStartIso(today) ? boss : null;
}

// --- Note ---------------------------------------------------------------------------------

/** Code points of the trimmed note: the server counts `chars()`, not UTF-16 units. */
export function noteLength(raw: string): number {
  return Array.from(raw.trim()).length;
}

/** Trim; blank clears the note (`null`); more than 280 code points is refused. */
export function normalizeNote(raw: string): { note: string | null; tooLong: boolean } {
  const note = raw.trim();
  if (note === '') return { note: null, tooLong: false };
  return { note, tooLong: noteLength(note) > NOTE_MAX_CHARS };
}

// --- Hearth -------------------------------------------------------------------------------

/** The hearth is lit for today or yesterday only, and once per date. */
export function canClaimHearth(date: string, today: string, claimed: boolean): boolean {
  if (claimed) return false;
  return date === today || date === addDaysIso(today, -1);
}

/**
 * `base` is `applyLocalReward(hero, HEARTH_XP, 0)`. The hearth also restores 4 HP, capped at the
 * maximum; a level-up already restores full HP, so that result is left as it is.
 */
export function withHearth(base: RpgDeltaResult, prevHp: number): RpgDeltaResult {
  if (base.leveled_up) return { ...base };
  const hp = Math.min(base.max_hp, prevHp + HEARTH_HP);
  return { ...base, hp, hp_delta: hp - prevHp };
}

/** Claimed on the server (the recap says so) or on this device (a claim still queued). */
export function isHearthClaimed(
  recap: RecapDto | undefined,
  pending: PendingRecap | undefined,
): boolean {
  return Boolean(recap?.hearth_claimed || pending?.hearth);
}

/** Whether "Rest by the hearth" is offered, and so whether a claim may be applied. */
export function hearthOffered(
  date: string,
  today: string,
  recap: RecapDto | undefined,
  pending: PendingRecap | undefined,
): boolean {
  return canClaimHearth(date, today, isHearthClaimed(recap, pending));
}

/** HP is capped at the maximum, so the toast names the HP actually restored (none at full HP). */
export function hearthToast(delta: RpgDeltaResult): string {
  if (delta.leveled_up) return `Level up! Lv ${delta.level}`;
  const hp = delta.hp_delta > 0 ? ` · +${delta.hp_delta} HP` : '';
  return `Rested by the hearth · +${HEARTH_XP} XP${hp}`;
}

// --- Recap --------------------------------------------------------------------------------

/**
 * Lays the local changes still in the sync queue over a server recap, so a read that lands
 * before the queue drains can neither un-claim the hearth nor revert the note.
 */
export function overlayRecap(server: RecapDto, pending: PendingRecap | undefined): RecapDto {
  if (!pending) return server;
  const out: RecapDto = { ...server };
  if (pending.note !== undefined) out.note = pending.note;
  if (pending.hearth) {
    if (!server.hearth_claimed) out.xp_earned = server.xp_earned + HEARTH_XP;
    out.hearth_claimed = true;
  }
  return out;
}

/** `pending` with `change` laid over the entry for `date`; the other fields of that entry stay. */
export function addPending(
  pending: Record<string, PendingRecap>,
  date: string,
  change: PendingRecap,
): Record<string, PendingRecap> {
  return { ...pending, [date]: { ...pending[date], ...change } };
}

const ISO_DATE = /^\d{4}-\d{2}-\d{2}$/;

/**
 * The queued recap changes saved on this device (`saved` comes from the cache, so it is checked
 * field by field and anything malformed is dropped), with `current`, the changes made since
 * start-up, laid over them field by field.
 */
export function restorePending(
  saved: unknown,
  current: Record<string, PendingRecap> = {},
): Record<string, PendingRecap> {
  let out: Record<string, PendingRecap> = {};
  if (saved && typeof saved === 'object' && !Array.isArray(saved)) {
    for (const [date, raw] of Object.entries(saved)) {
      if (!ISO_DATE.test(date) || !raw || typeof raw !== 'object') continue;
      const { note, hearth } = raw as Record<string, unknown>;
      const entry: PendingRecap = {};
      if (typeof note === 'string' || note === null) entry.note = note;
      if (hearth === true) entry.hearth = true;
      if (Object.keys(entry).length > 0) out[date] = entry;
    }
  }
  for (const [date, change] of Object.entries(current)) out = addPending(out, date, change);
  return out;
}

/**
 * What `pending` keeps once the sync queue is empty. The server then has every queued note and
 * hearth. A date whose recap is loaded already shows them, so its entry goes; a date with no
 * recap loaded has only its entry to show them (and to block a second hearth claim), so it stays.
 */
export function pendingAfterSync(
  pending: Record<string, PendingRecap>,
  recaps: Record<string, RecapDto>,
): Record<string, PendingRecap> {
  return Object.fromEntries(Object.entries(pending).filter(([date]) => !recaps[date]));
}

/**
 * Reads a recap from the server, unless queued changes were dropped while the read was out
 * (`drops` counts them). Such a read can predate a change the overlay was still showing, so it
 * could un-claim the hearth; it is read once more, and given up (undefined) if that read is
 * overtaken too. A failed read rejects.
 */
export async function loadUnlessDropped<T>(
  fetch: () => Promise<T>,
  drops: () => number,
): Promise<T | undefined> {
  for (let attempt = 0; attempt < 2; attempt++) {
    const before = drops();
    const copy = await fetch();
    if (drops() === before) return copy;
  }
  return undefined;
}

/** Which queued recap fields the server refused, per date. */
export type RefusedRecap = Record<string, { note?: true; hearth?: true }>;

/**
 * The recap changes (`save_recap_note`, `claim_hearth`) in the record of refused ops that were
 * refused after `seen` (null: all of them), and the newest refusal time, to pass as `seen` next.
 */
export function refusedRecapChanges(
  rejected: readonly RejectedOp[],
  seen: string | null,
): { changes: RefusedRecap; latest: string | null } {
  const changes: RefusedRecap = {};
  let latest = seen;
  for (const entry of rejected) {
    if (seen !== null && entry.rejected_at <= seen) continue;
    if (latest === null || entry.rejected_at > latest) latest = entry.rejected_at;
    const date = entry.payload?.date;
    if (typeof date !== 'string' || !ISO_DATE.test(date)) continue;
    const field = entry.op === 'claim_hearth' ? 'hearth' : entry.op === 'save_recap_note' ? 'note' : null;
    if (field) changes[date] = { ...changes[date], [field]: true };
  }
  return { changes, latest };
}

/** `pending` without the refused fields; an entry left with no field goes. */
export function withoutRefused(
  pending: Record<string, PendingRecap>,
  refused: RefusedRecap,
): Record<string, PendingRecap> {
  if (Object.keys(refused).length === 0) return pending;
  const out: Record<string, PendingRecap> = {};
  for (const [date, entry] of Object.entries(pending)) {
    const next: PendingRecap = { ...entry };
    if (refused[date]?.note) delete next.note;
    if (refused[date]?.hearth) delete next.hearth;
    if (Object.keys(next).length > 0) out[date] = next;
  }
  return out;
}

export function workoutLabel(status: string): {
  label: string;
  tone: 'sage' | 'teal' | 'terra' | 'muted';
} {
  switch (status) {
    case 'done':
      return { label: 'Done', tone: 'sage' };
    case 'in_progress':
      return { label: 'In progress', tone: 'teal' };
    case 'scheduled':
      return { label: 'Scheduled', tone: 'teal' };
    case 'rest':
      return { label: 'Rest day', tone: 'muted' };
    case 'missed':
      return { label: 'Missed', tone: 'terra' };
    default:
      return { label: 'No plan', tone: 'muted' };
  }
}

/** The recap's calorie tile: whole kcal with `en-US` grouping, e.g. `1,840 / 2,100 kcal`. */
export function formatKcal(kcal: number, target: number): string {
  const whole = (v: number) => Math.round(v).toLocaleString('en-US');
  return `${whole(kcal)} / ${whole(target)} kcal`;
}

/** The recap's XP tile, grouped like the calories: `+1,230 XP`. */
export function formatXpEarned(xp: number): string {
  return `+${Math.round(xp).toLocaleString('en-US')} XP`;
}

/** Whole percent of `value` in `max`, clamped to 0..100; a non-positive `max` is 0. */
export function pct(value: number, max: number): number {
  if (!(max > 0)) return 0;
  return Math.min(100, Math.max(0, Math.round((value / max) * 100)));
}

/** The Evening Recap pillow glows from 18:00 local time. */
export function recapGlows(minute: number): boolean {
  return minute >= RECAP_GLOW_FROM_MINUTE;
}

// --- Customize draft ----------------------------------------------------------------------

/** What a blank hero name saves as. */
export const DEFAULT_HERO_NAME = 'Salo Hero';

/** The look a hero starts with; also the fallback for a field an old cache lacks. */
const LOOK_DEFAULTS = {
  skin_tone: '#f1c27d',
  hair_style: 'spiky',
  hair_color: '#1f2937',
  outfit: 'adventurer_tunic',
} as const;

const text = (v: unknown, fallback: string): string =>
  typeof v === 'string' && v !== '' ? v : fallback;
const slot = (v: unknown): string | null => (typeof v === 'string' && v !== '' ? v : null);

/** The Customize draft for a saved hero. A missing or damaged field takes its default. */
export function draftFromHero(hero: HeroDraft): HeroDraft {
  return {
    hero_name: text(hero.hero_name, DEFAULT_HERO_NAME),
    skin_tone: text(hero.skin_tone, LOOK_DEFAULTS.skin_tone),
    hair_style: text(hero.hair_style, LOOK_DEFAULTS.hair_style),
    hair_color: text(hero.hair_color, LOOK_DEFAULTS.hair_color),
    outfit: text(hero.outfit, LOOK_DEFAULTS.outfit),
    hat: slot(hero.hat),
    accessory: slot(hero.accessory),
    pet: slot(hero.pet),
  };
}

/**
 * What "Save appearance" sends: the look, and the name only when it changed (trimmed; blank is
 * the default name). An unchanged name is left out, so a name the server would refuse can never
 * cost the owner a look change.
 */
export function appearancePatch(draft: HeroDraft, savedName: string): Partial<HeroDraft> {
  const { hero_name, ...look } = draft;
  const name = hero_name.trim() || DEFAULT_HERO_NAME;
  return name === savedName ? look : { ...look, hero_name: name };
}

/**
 * Brings the draft up to date with the saved hero. Only the fields the saved hero changed since
 * the last sync (`seen`) are taken, so a save elsewhere (a shop equip, the hero art, the
 * tapestry) never wipes a choice the owner has not saved yet. `seen` null is the first sync.
 */
export function mergeDraft(draft: HeroDraft, seen: HeroDraft | null, saved: HeroDraft): HeroDraft {
  if (!seen) return { ...saved };
  const out: HeroDraft = { ...draft };
  const take = <K extends keyof HeroDraft>(key: K) => {
    if (saved[key] !== seen[key]) out[key] = saved[key];
  };
  for (const key of Object.keys(saved) as (keyof HeroDraft)[]) take(key);
  return out;
}

// --- Studio drafts ------------------------------------------------------------------------

/** The Hero tab's working copies: the look, the hero painter and the tapestry painter. */
export interface StudioDrafts {
  draft: HeroDraft;
  /** The saved look the draft last took fields from (for `mergeDraft`). */
  seenLook: HeroDraft;
  painter: PixelGrid;
  /** True once the owner has drawn on the hero canvas and not saved it. */
  painterDirty: boolean;
  tapestry: PixelGrid;
  tapestryDirty: boolean;
}

/** The saved hero, as the studio needs it. Grids arrive normalised. */
export interface SavedStudio {
  look: HeroDraft;
  /** Saved hero art, or null when the composed hero shows. */
  art: PixelGrid | null;
  /** The sprite composed from `look`. */
  composed: PixelGrid;
  /** The saved tapestry, or the preset when none was saved. */
  tapestry: PixelGrid;
}

function sameGrid(a: PixelGrid, b: PixelGrid): boolean {
  return (
    a.length === b.length &&
    a.every((row, y) => row.length === b[y]?.length && row.every((cell, x) => cell === b[y][x]))
  );
}

/**
 * A painter draft against what is saved. Clean, it shows the saved grid, so it never goes stale.
 * Drawn on, it keeps the owner's work until that work is what is saved.
 */
function follow(
  draft: PixelGrid,
  dirty: boolean,
  saved: PixelGrid,
  savedAsDrawn: PixelGrid | null,
): { grid: PixelGrid; dirty: boolean } {
  if (!dirty) return { grid: saved, dirty: false };
  if (savedAsDrawn && sameGrid(savedAsDrawn, draft)) return { grid: draft, dirty: false };
  return { grid: draft, dirty: true };
}

/**
 * Brings the studio drafts up to date with the saved hero (`prev` null is the first sync). The
 * look takes only the fields that changed (`mergeDraft`). The hero painter shows the saved art,
 * else the composed hero, until the owner draws; the tapestry painter likewise.
 */
export function syncStudio(prev: StudioDrafts | null, saved: SavedStudio): StudioDrafts {
  const hero = saved.art ?? saved.composed;
  if (!prev) {
    return {
      draft: { ...saved.look },
      seenLook: saved.look,
      painter: hero,
      painterDirty: false,
      tapestry: saved.tapestry,
      tapestryDirty: false,
    };
  }
  const painter = follow(prev.painter, prev.painterDirty, hero, saved.art);
  const tapestry = follow(prev.tapestry, prev.tapestryDirty, saved.tapestry, saved.tapestry);
  return {
    draft: mergeDraft(prev.draft, prev.seenLook, saved.look),
    seenLook: saved.look,
    painter: painter.grid,
    painterDirty: painter.dirty,
    tapestry: tapestry.grid,
    tapestryDirty: tapestry.dirty,
  };
}

/**
 * The avatar patch that puts saved hero art back exactly as it was: a deep copy, so nothing that
 * changes the profile or the painter later can reach it. Used by the Undo of "Use composed hero".
 */
export function restoreArt(grid: PixelGrid): { custom_pixel_grid: PixelGrid } {
  return { custom_pixel_grid: JSON.parse(JSON.stringify(grid)) as PixelGrid };
}

// --- Tapestry -----------------------------------------------------------------------------

export function createEmptyTapestry(): PixelGrid {
  return Array.from({ length: TAPESTRY_SIZE }, () =>
    Array.from({ length: TAPESTRY_SIZE }, (): string | null => null),
  );
}

/** The mockup's cottage lantern and leaf preset; `grid[y][x]` is the mockup's cell `y * 12 + x`. */
export function createDefaultTapestry(): PixelGrid {
  const grid = createEmptyTapestry();
  const paint = (x: number, y: number, colour: string) => {
    grid[y][x] = colour;
  };
  for (let x = 2; x <= 9; x++) {
    paint(x, 1, '#5c4033');
    paint(x, 10, '#5c4033');
  }
  for (let y = 2; y <= 9; y++) {
    paint(2, y, '#5c4033');
    paint(9, y, '#5c4033');
  }
  // Warm glow in the middle
  for (let y = 4; y <= 7; y++) for (let x = 5; x <= 6; x++) paint(x, y, '#d99643');
  paint(5, 5, '#f8e3a3');
  paint(6, 5, '#f8e3a3');
  // Sage leaves
  for (const [x, y] of [
    [3, 8],
    [4, 7],
    [4, 8],
    [8, 8],
    [7, 7],
    [7, 8],
  ]) {
    paint(x, y, '#6b8e5b');
  }
  return grid;
}
