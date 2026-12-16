// Diet tab types (Plan 4). The wire types they build on stay in ../types.ts.

import type {
  BaseUnit,
  DiaryEntryDto,
  FoodDto,
  FoodPortion,
  MealSlot,
  MeasureUnit,
  NutrientsPer100,
} from '../types';

/** The unit an entry is shown and edited in (wire strings of salo-core `PortionUnit`). */
export type PortionUnit = 'g' | 'kg' | 'ml' | 'L' | 'oz' | 'serv';

/** A diary row as the 0.2.0 server sends it. The extra fields are absent on older cached rows. */
export type DietEntry = DiaryEntryDto & {
  portion_unit?: PortionUnit | null;
  macros_overridden?: boolean;
  created_at?: string;
};

export interface Macros {
  kcal: number;
  protein_g: number;
  carbs_g: number;
  fat_g: number;
}

/** Body of `PATCH /diary/entries/{id}` and of the `patch_diary` sync op: only changed fields. */
export interface EntryPatch {
  meal_slot?: MealSlot;
  amount?: number;
  unit?: MeasureUnit;
  portion_unit?: PortionUnit;
  portion_label?: string;
  kcal?: number;
  protein_g?: number;
  carbs_g?: number;
  fat_g?: number;
}

/** One pill of the serving row: a named portion of the food or a household measure. */
export interface ServingOption {
  label: string;
  unit: MeasureUnit;
  grams: number;
}

/**
 * What the unit bar converts from: the amount last typed (or the one the picker opened with) in
 * its unit and serving, and the exact quantity of food it stands for. A serving pill moves the
 * quantity; a unit switch never moves the anchor.
 */
export interface PortionAnchor {
  amount: number;
  unit: PortionUnit;
  serving: ServingOption | null;
  /** Canonical grams (or ml), unrounded. */
  grams: number;
}

/** The entry sheet's state. `macros` is null while the user has not touched the macro inputs. */
export interface EntryForm {
  meal_slot: MealSlot;
  amount: number;
  unit: PortionUnit;
  serving: ServingOption | null;
  macros: Macros | null;
}

export type PantryKind = 'custom' | 'saved' | 'recipe';

export interface PantryItemDto {
  kind: PantryKind;
  food: FoodDto;
  recipe_id: string | null;
}

export interface CustomFoodBody {
  name: string;
  brand: string | null;
  barcode: string | null;
  base_unit: BaseUnit;
  nutrients_per_100: NutrientsPer100;
  portions: FoodPortion[];
}

export interface RecipeIngredientInput {
  food_id: string;
  amount: number;
  portion_label: string;
  unit: MeasureUnit;
}

export interface RecipeBody {
  name: string;
  servings_count: number;
  total_cooked_weight_g: number | null;
  notes: string | null;
  ingredients: RecipeIngredientInput[];
}
