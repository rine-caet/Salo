import type { MeasureUnit, NutrientsPer100 } from './types';

export function canonicalGrams(quantity: number, unit: MeasureUnit): number {
  switch (unit.type) {
    case 'gram':
    case 'milliliter':
      return quantity;
    case 'kilogram':
    case 'liter':
      return quantity * 1000;
    case 'ounce':
      return quantity * 28.349523125;
    case 'pound':
      return quantity * 453.59237;
    case 'cup':
      return quantity * 240;
    case 'tablespoon':
      return quantity * 15;
    case 'teaspoon':
      return quantity * 5;
    case 'fluid_ounce':
      return quantity * 29.5735295625;
    case 'portion':
      return quantity * unit.gram_weight;
  }
}

export function scaleNutrients(per100: NutrientsPer100, quantity: number, unit: MeasureUnit) {
  const grams = canonicalGrams(quantity, unit);
  const s = grams / 100;
  return {
    grams,
    kcal: per100.kcal * s,
    protein_g: per100.protein_g * s,
    carbs_g: per100.carbs_g * s,
    fat_g: per100.fat_g * s,
    fiber_g: per100.fiber_g * s,
    sugar_g: per100.sugar_g * s,
    sodium_mg: per100.sodium_mg * s,
  };
}

/** Pounds in one kilogram: the one factor every weight shown in lb goes through. */
export const LB_PER_KG = 2.20462;

export function kgToLb(kg: number): number {
  return kg * LB_PER_KG;
}

export function lbToKg(lb: number): number {
  return lb / LB_PER_KG;
}

export function formatWeight(kg: number, imperial: boolean): string {
  return imperial ? `${kgToLb(kg).toFixed(1)} lb` : `${kg.toFixed(1)} kg`;
}

export function todayIsoDate(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, '0');
  const d = String(now.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

export function shiftIsoDate(iso: string, deltaDays: number): string {
  const [y, m, d] = iso.split('-').map(Number);
  const dt = new Date(y, m - 1, d);
  dt.setDate(dt.getDate() + deltaDays);
  const ny = dt.getFullYear();
  const nm = String(dt.getMonth() + 1).padStart(2, '0');
  const nd = String(dt.getDate()).padStart(2, '0');
  return `${ny}-${nm}-${nd}`;
}

export function formatFriendlyDate(iso: string, today: string = todayIsoDate()): string {
  if (iso === today) return 'Today';
  if (iso === shiftIsoDate(today, -1)) return 'Yesterday';
  if (iso === shiftIsoDate(today, 1)) return 'Tomorrow';
  const [y, m, d] = iso.split('-').map(Number);
  const dt = new Date(y, m - 1, d);
  return dt.toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' });
}
