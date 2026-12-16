// Pure helpers for the app shell's appearance and navigation. Type-only imports, no DOM.

import type { LightMode, Phase } from './light';
import type { PreferencesDto } from './types';

export type TabId = 'workout' | 'diet' | 'weight' | 'plan' | 'hero' | 'settings';

const ALL_TABS: readonly TabId[] = ['workout', 'diet', 'weight', 'plan', 'hero', 'settings'];
const NUTRITION_ONLY_HIDDEN: readonly TabId[] = ['plan', 'hero'];

/** The tabs the nav shows, in order. The (+) cell is not a tab. Nutrition-only hides Plan and Hero. */
export function navTabs(nutritionOnly: boolean): TabId[] {
  return ALL_TABS.filter((t) => !(nutritionOnly && NUTRITION_ONLY_HIDDEN.includes(t)));
}

/** Maps a 0.1.x `salo_theme` value onto a light mode: 'light' becomes Sandstone, anything else Auto. */
export function migrateLegacyAppearance(legacyTheme: string | null): 'auto' | 'sandstone' {
  return legacyTheme === 'light' ? 'sandstone' : 'auto';
}

/** A saved tab id that is unknown or hidden in the current mode falls back to Diet. */
export function coerceTab(saved: string | null, nutritionOnly: boolean): TabId {
  const found = navTabs(nutritionOnly).find((t) => t === saved);
  return found ?? 'diet';
}

const PHASE_LABELS: Record<Phase, string> = {
  dawn: 'Dawn 05:00–08:59',
  day: 'Day 09:00–16:59',
  dusk: 'Dusk 17:00–20:59',
  night: 'Night 21:00–04:59',
};

/** A phase with its anchor times (spec 6.3), as Settings › Appearance shows it. */
export function phaseLabel(p: Phase): string {
  return PHASE_LABELS[p];
}

const LIGHT_MODES: readonly LightMode[] = ['auto', 'dawn', 'day', 'dusk', 'night', 'sandstone'];

/** The server's defaults for a user with no saved preferences. */
export const DEFAULT_PREFERENCES: Readonly<PreferencesDto> = {
  light_mode: 'auto',
  window_light: true,
  default_rest_sec: 90,
  goal_weight_kg: null,
  updated_at: '1970-01-01T00:00:00+00:00',
};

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
    return { ...DEFAULT_PREFERENCES, light_mode: migrateLegacyAppearance(legacyTheme) };
  }
  const r = raw as Record<string, unknown>;
  const d = DEFAULT_PREFERENCES;
  return {
    light_mode: LIGHT_MODES.find((m) => m === r.light_mode) ?? d.light_mode,
    window_light: typeof r.window_light === 'boolean' ? r.window_light : d.window_light,
    default_rest_sec: Number.isFinite(r.default_rest_sec) ? (r.default_rest_sec as number) : d.default_rest_sec,
    goal_weight_kg: Number.isFinite(r.goal_weight_kg) ? (r.goal_weight_kg as number) : d.goal_weight_kg,
    updated_at: typeof r.updated_at === 'string' ? r.updated_at : d.updated_at,
  };
}
