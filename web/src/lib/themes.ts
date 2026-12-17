// Every colour scheme, in picker order: light first, then the mid themes, then the dark ones.
// The tokens live in app.css ([data-theme="<id>"]) and the time-of-day surfaces in light.ts;
// themes.test.ts keeps each swatch equal to them.

export type Theme =
  | 'walnut'
  | 'mossy'
  | 'sandstone'
  | 'meadow'
  | 'honey'
  | 'terracotta'
  | 'driftwood'
  | 'rainy'
  | 'heather';

export interface ThemeMeta {
  id: Theme;
  label: string;
  /** 'light' themes have dark text on light surfaces; 'dark' ones (mid included) the reverse. */
  kind: 'light' | 'dark';
  /** The picker's mini swatch: midday canvas and card, the button, the amber ink. */
  swatch: { canvas: string; card: string; button: string; ink: string };
}

export const THEME_LIST: readonly ThemeMeta[] = [
  { id: 'meadow', label: 'Meadow linen', kind: 'light', swatch: { canvas: '#e6ecdc', card: '#f3f6ec', button: '#4a6b3e', ink: '#7a4f10' } },
  { id: 'sandstone', label: 'Sandstone', kind: 'light', swatch: { canvas: '#f5efe6', card: '#fbf7f1', button: '#557548', ink: '#8a5410' } },
  { id: 'honey', label: 'Honey oak', kind: 'light', swatch: { canvas: '#e9d6b4', card: '#f4e8d0', button: '#7a5424', ink: '#7a410a' } },
  { id: 'terracotta', label: 'Terracotta', kind: 'light', swatch: { canvas: '#efdcd0', card: '#f8ece4', button: '#a2503b', ink: '#72490c' } },
  { id: 'driftwood', label: 'Driftwood', kind: 'light', swatch: { canvas: '#cbbfae', card: '#d9cfc0', button: '#5b4a38', ink: '#5c3a04' } },
  { id: 'rainy', label: 'Rainy window', kind: 'dark', swatch: { canvas: '#34424c', card: '#3e4d59', button: '#d9a35a', ink: '#f3cc91' } },
  { id: 'heather', label: 'Heather', kind: 'dark', swatch: { canvas: '#443e58', card: '#4f486a', button: '#e0b06a', ink: '#f4d08e' } },
  { id: 'mossy', label: 'Mossy cabin', kind: 'dark', swatch: { canvas: '#17211b', card: '#1e2c24', button: '#4f7a52', ink: '#e0a84f' } },
  { id: 'walnut', label: 'Walnut', kind: 'dark', swatch: { canvas: '#211b17', card: '#2c241e', button: '#557548', ink: '#d99643' } },
];

/** New accounts and fresh installs start here; existing accounts keep their theme. */
export const DEFAULT_NEW_THEME: Theme = 'meadow';

export function themeMeta(id: Theme): ThemeMeta {
  return THEME_LIST.find((t) => t.id === id) ?? THEME_LIST[THEME_LIST.length - 1];
}
