export interface ParsedNutritionText {
  kcal?: number;
  protein_g?: number;
  carbs_g?: number;
  fat_g?: number;
  fiber_g?: number;
  sugar_g?: number;
  sodium_mg?: number;
  serving_grams?: number;
}

/**
 * Extracts calories, macros, sodium, and serving grams from pasted nutrition label or web text.
 */
export function parseNutritionText(raw: string): ParsedNutritionText {
  const out: ParsedNutritionText = {};
  const text = raw.replace(/\r/g, '\n');

  const kcalMatch =
    text.match(/(?:calories|energy|kcal)\s*[:\-]?\s*(\d+(?:\.\d+)?)/i) ??
    text.match(/(\d+(?:\.\d+)?)\s*kcal\b/i);
  if (kcalMatch) out.kcal = Number(kcalMatch[1]);

  const proteinMatch = text.match(/protein\s*[:\-]?\s*(\d+(?:\.\d+)?)\s*g?\b/i);
  if (proteinMatch) out.protein_g = Number(proteinMatch[1]);

  const carbsMatch = text.match(
    /(?:total\s+)?carb(?:ohydrate)?s?\s*[:\-]?\s*(\d+(?:\.\d+)?)\s*g?\b/i,
  );
  if (carbsMatch) out.carbs_g = Number(carbsMatch[1]);

  const fatMatch = text.match(/(?:total\s+)?fat\s*[:\-]?\s*(\d+(?:\.\d+)?)\s*g?\b/i);
  if (fatMatch) out.fat_g = Number(fatMatch[1]);

  const fiberMatch = text.match(/(?:dietary\s+)?fiber\s*[:\-]?\s*(\d+(?:\.\d+)?)\s*g?\b/i);
  if (fiberMatch) out.fiber_g = Number(fiberMatch[1]);

  const sugarMatch = text.match(/(?:total\s+)?sugars?\s*[:\-]?\s*(\d+(?:\.\d+)?)\s*g?\b/i);
  if (sugarMatch) out.sugar_g = Number(sugarMatch[1]);

  const sodiumMatch = text.match(/sodium\s*[:\-]?\s*(\d+(?:\.\d+)?)\s*(mg|g)?\b/i);
  if (sodiumMatch) {
    const val = Number(sodiumMatch[1]);
    out.sodium_mg = sodiumMatch[2]?.toLowerCase() === 'g' ? Math.round(val * 1000) : val;
  }

  const servingMatch =
    text.match(/serving(?:\s+size)?[^\n()]*\(\s*(\d+(?:\.\d+)?)\s*(?:g|ml)\s*\)/i) ??
    text.match(/(?:serving(?:\s+size)?|per)\s*[:\-]?\s*(\d+(?:\.\d+)?)\s*(?:g|ml)\b/i);
  if (servingMatch) {
    const g = Number(servingMatch[1]);
    if (g > 0 && Number.isFinite(g)) out.serving_grams = g;
  }

  return out;
}
