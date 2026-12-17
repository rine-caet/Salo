// Pure helpers for the app shell's appearance and navigation. Type-only imports, no DOM.

import type { LightMode, Phase, Theme } from './light';
import type { PreferencesDto } from './types';

export type TabId = 'workout' | 'diet' | 'weight' | 'plan' | 'hero' | 'settings';

const ALL_TABS: readonly TabId[] = ['workout', 'diet', 'weight', 'plan', 'hero', 'settings'];
const NUTRITION_ONLY_HIDDEN: readonly TabId[] = ['plan', 'hero'];

/** The tabs the nav shows, in order. The (+) cell is not a tab. Nutrition-only hides Plan and Hero. */
export function navTabs(nutritionOnly: boolean): TabId[] {
  return ALL_TABS.filter((t) => !(nutritionOnly && NUTRITION_ONLY_HIDDEN.includes(t)));
}

/** Maps a 0.1.x `salo_theme` value onto a theme: 'light' becomes Sandstone, anything else Walnut. */
export function migrateLegacyAppearance(legacyTheme: string | null): Theme {
  return legacyTheme === 'light' ? 'sandstone' : 'walnut';
}

/** A saved tab id that is unknown or hidden in the current mode falls back to Diet. */
export function coerceTab(saved: string | null, nutritionOnly: boolean): TabId {
  const found = navTabs(nutritionOnly).find((t) => t === saved);
  return found ?? 'diet';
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
const THEMES: readonly Theme[] = ['walnut', 'mossy', 'sandstone'];
// v0.2.0 light modes, as a saved copy from before the update may hold them.
const LEGACY_LIGHT: Record<string, LightMode> = { dawn: 'morning', day: 'midday', dusk: 'golden' };

/** The server's defaults for a user with no saved preferences. */
export const DEFAULT_PREFERENCES: Readonly<PreferencesDto> = {
  theme: 'walnut',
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
    return { ...DEFAULT_PREFERENCES, theme: migrateLegacyAppearance(legacyTheme) };
  }
  const r = raw as Record<string, unknown>;
  const d = DEFAULT_PREFERENCES;
  const legacy = typeof r.light_mode === 'string' ? LEGACY_LIGHT[r.light_mode] : undefined;
  return {
    theme:
      THEMES.find((t) => t === r.theme) ?? (r.light_mode === 'sandstone' ? 'sandstone' : d.theme),
    light_mode: LIGHT_MODES.find((m) => m === r.light_mode) ?? legacy ?? d.light_mode,
    window_light: typeof r.window_light === 'boolean' ? r.window_light : d.window_light,
    default_rest_sec: Number.isFinite(r.default_rest_sec) ? (r.default_rest_sec as number) : d.default_rest_sec,
    goal_weight_kg: Number.isFinite(r.goal_weight_kg) ? (r.goal_weight_kg as number) : d.goal_weight_kg,
    updated_at: typeof r.updated_at === 'string' ? r.updated_at : d.updated_at,
  };
}
