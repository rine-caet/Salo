// Pure helpers for the app shell's appearance and navigation. Type-only imports, no DOM.

import type { LightMode, Phase, Theme } from './light';
import { DEFAULT_NEW_THEME, THEME_LIST } from './themes.ts';
import type { PreferencesDto } from './types';

export type TabId = 'home' | 'workout' | 'diet' | 'weight' | 'plan' | 'hero' | 'settings';

/**
 * The bottom bar's tabs, in order; the round (+) floats above the bar and is not a tab. Settings
 * opens from Profile, so nutrition-only (no Plan, no Profile) shows it in the bar instead.
 */
export function navTabs(nutritionOnly: boolean): TabId[] {
  return nutritionOnly
    ? ['home', 'workout', 'diet', 'settings']
    : ['home', 'workout', 'diet', 'plan', 'hero'];
}

/** Maps a 0.1.x `salo_theme` value onto a theme: 'light' becomes Sandstone, anything else Walnut. */
export function migrateLegacyAppearance(legacyTheme: string | null): Theme {
  return legacyTheme === 'light' ? 'sandstone' : 'walnut';
}

/** A saved tab id that is unknown or hidden in the current mode falls back to Diet. */
export function coerceTab(saved: string | null, nutritionOnly: boolean): TabId {
  const found = [...navTabs(nutritionOnly), 'settings' as const].find((t) => t === saved);
  return found ?? 'home';
}

const PHASE_LABELS: Record<Phase, string> = {
  night: 'Night 21:00–04:59',
  dawn: 'Dawn 05:00–06:29',
  morning: 'Early morning 06:30–10:59',
  midday: 'Midday 11:00–13:59',
  afternoon: 'Early afternoon 14:00–15:59',
  late: 'Late afternoon 16:00–17:29',
  golden: 'Golden hour 17:30–18:59',
  dusk: 'Dusk 19:00–20:59',
};

/** A phase with its anchor times (spec 6.3), as Settings › Appearance shows it. */
export function phaseLabel(p: Phase): string {
  return PHASE_LABELS[p];
}

const LIGHT_MODES: readonly LightMode[] = ['auto', 'morning', 'midday', 'golden', 'night'];
const THEMES: readonly Theme[] = THEME_LIST.map((t) => t.id);
// v0.2.0 light modes, as a saved copy from before the update may hold them.
const LEGACY_LIGHT: Record<string, LightMode> = { dawn: 'morning', day: 'midday', dusk: 'golden' };

/** A fresh install's preferences: a new account's server defaults (Meadow linen). */
export const DEFAULT_PREFERENCES: Readonly<PreferencesDto> = {
  theme: DEFAULT_NEW_THEME,
  light_mode: 'auto',
  window_light: true,
  default_rest_sec: 90,
  goal_weight_kg: null,
  water_goal_ml: 2000,
  glass_ml: 250,
  home_layout: null,
  home_used: [],
  updated_at: '1970-01-01T00:00:00+00:00',
};

const HOME_ID = /^[a-z_]{1,24}$/;
const isHomeId = (v: unknown): v is string => typeof v === 'string' && HOME_ID.test(v);
const wholeIn = (v: unknown, min: number, max: number): v is number =>
  Number.isInteger(v) && (v as number) >= min && (v as number) <= max;

/** A saved layout, keeping only well-formed cards; anything but a list is the default (null). */
function restoreLayout(v: unknown): PreferencesDto['home_layout'] {
  if (!Array.isArray(v)) return null;
  return v
    .filter((c) => typeof c === 'object' && c !== null && isHomeId(c.id) && typeof c.shown === 'boolean')
    .map((c) => ({ id: c.id as string, shown: c.shown as boolean }));
}

/**
 * The preferences to start with: the device's saved copy (`salo_prefs`), field by field, or
 * the defaults. With no saved copy, a 0.1.x `salo_theme` key picks the light mode.
 */
export function restorePreferences(saved: string | null, legacyTheme: string | null): PreferencesDto {
  let raw: unknown = null;
  try {
    raw = saved === null ? null : JSON.parse(saved);
  } catch {
    raw = null;
  }
  if (typeof raw !== 'object' || raw === null) {
    // A 0.1.x key means an existing account; with none this is a fresh install.
    return { ...DEFAULT_PREFERENCES, theme: legacyTheme === null ? DEFAULT_NEW_THEME : migrateLegacyAppearance(legacyTheme) };
  }
  const r = raw as Record<string, unknown>;
  const d = DEFAULT_PREFERENCES;
  const legacy = typeof r.light_mode === 'string' ? LEGACY_LIGHT[r.light_mode] : undefined;
  return {
    theme:
      // A saved copy belongs to an existing account: without a known theme it stays on Walnut.
      THEMES.find((t) => t === r.theme) ?? (r.light_mode === 'sandstone' ? 'sandstone' : 'walnut'),
    light_mode: LIGHT_MODES.find((m) => m === r.light_mode) ?? legacy ?? d.light_mode,
    window_light: typeof r.window_light === 'boolean' ? r.window_light : d.window_light,
    default_rest_sec: Number.isFinite(r.default_rest_sec) ? (r.default_rest_sec as number) : d.default_rest_sec,
    goal_weight_kg: Number.isFinite(r.goal_weight_kg) ? (r.goal_weight_kg as number) : d.goal_weight_kg,
    water_goal_ml: wholeIn(r.water_goal_ml, 500, 6000) ? r.water_goal_ml : d.water_goal_ml,
    glass_ml: wholeIn(r.glass_ml, 50, 1000) ? r.glass_ml : d.glass_ml,
    home_layout: restoreLayout(r.home_layout),
    home_used: Array.isArray(r.home_used) ? r.home_used.filter(isHomeId) : [],
    updated_at: typeof r.updated_at === 'string' ? r.updated_at : d.updated_at,
  };
}
