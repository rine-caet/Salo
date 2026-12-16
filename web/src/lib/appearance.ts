// Pure helpers for the app shell's appearance and navigation. No imports, no DOM.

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
