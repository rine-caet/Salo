import type { LightMode, Theme } from './light';

export type Sex = 'male' | 'female';
export type ActivityLevel =
  | 'sedentary'
  | 'lightly_active'
  | 'moderately_active'
  | 'very_active'
  | 'extra_active';
export type GoalType = 'lose' | 'maintain' | 'gain';
export type MacroPreset = 'evidence_based' | 'balanced' | 'high_protein' | 'low_carb' | 'custom';
export type UnitSystem = 'metric' | 'imperial';
export type BaseUnit = 'gram' | 'milliliter';
export type MealSlot = 'breakfast' | 'lunch' | 'dinner' | 'snack';

export type MeasureUnit =
  | { type: 'gram' }
  | { type: 'kilogram' }
  | { type: 'ounce' }
  | { type: 'pound' }
  | { type: 'milliliter' }
  | { type: 'liter' }
  | { type: 'cup' }
  | { type: 'tablespoon' }
  | { type: 'teaspoon' }
  | { type: 'fluid_ounce' }
  | { type: 'portion'; gram_weight: number };

export interface HealthResponse {
  status: string;
  version: string;
  has_users: boolean;
  /** Absent on 0.1.x servers. */
  api_level?: number;
  schema_version?: number;
}

/** Per-user preferences (Settings › Appearance and Body), synced across devices. */
export interface PreferencesDto {
  theme: Theme;
  light_mode: LightMode;
  window_light: boolean;
  default_rest_sec: number;
  goal_weight_kg: number | null;
  water_goal_ml: number;
  /** The size of one glass, in ml. */
  glass_ml: number;
  /** Home's cards in the chosen order; null is the default layout. */
  home_layout: { id: string; shown: boolean }[] | null;
  /** Areas the person has used; Home stops teaching them. Only ever grows. */
  home_used: string[];
  updated_at: string;
}

export interface AuthUserDto {
  id: string;
  username: string;
  is_admin: boolean;
}

export interface AuthResponse {
  access_token: string;
  refresh_token: string;
  user: AuthUserDto;
}

export interface AdminUserDto {
  id: string;
  username: string;
  is_admin: boolean;
  created_at: string;
}

export interface InviteDto {
  code: string;
  created_at: string;
  expires_at: string;
  used_by: string | null;
}

export interface CustomMacroTargets {
  protein_g: number;
  carbs_g: number;
  fat_g: number;
  /** Optional daily calorie target; the server raises it to the safety floor. */
  kcal?: number | null;
}

export interface ProfileDto {
  sex: Sex;
  age_years: number;
  height_cm: number;
  current_weight_kg: number;
  activity_level: ActivityLevel;
  goal_type: GoalType;
  weekly_rate_kg: number;
  macro_preset: MacroPreset;
  custom_macros: CustomMacroTargets | null;
  include_exercise_in_budget: boolean;
  unit_system: UnitSystem;
}

export interface NutritionTargets {
  bmr_kcal: number;
  tdee_kcal: number;
  daily_adjustment_kcal: number;
  target_kcal: number;
  safety_floor_applied: boolean;
  safety_warning: string | null;
  protein_g: number;
  carbs_g: number;
  fat_g: number;
  fiber_g: number;
  sugar_g: number;
  sodium_mg: number;
}

export interface ProfileResponse {
  profile: ProfileDto | null;
  targets: NutritionTargets | null;
}

export interface NutrientsPer100 {
  kcal: number;
  protein_g: number;
  carbs_g: number;
  fat_g: number;
  fiber_g: number;
  sugar_g: number;
  sodium_mg: number;
}

export interface FoodPortion {
  label: string;
  gram_weight: number;
}

export interface FoodDto {
  id: string;
  source: string;
  barcode: string | null;
  name: string;
  brand: string | null;
  base_unit: BaseUnit;
  owner_user_id: string | null;
  nutrients_per_100: NutrientsPer100;
  portions: FoodPortion[];
}

export interface RecipeIngredientDto {
  id: string;
  ingredient_food_id: string | null;
  ingredient_name: string;
  amount: number;
  portion_label: string;
  gram_weight: number;
}

export interface RecipeDto {
  id: string;
  food_id: string;
  name: string;
  servings_count: number;
  total_cooked_weight_g: number;
  notes: string | null;
  nutrients_per_100: NutrientsPer100;
  nutrients_per_serving: NutrientsPer100;
  ingredients: RecipeIngredientDto[];
}

export interface DiaryTargetDto {
  target_kcal: number;
  target_protein: number;
  target_carbs: number;
  target_fat: number;
  target_fiber: number;
  target_sugar: number;
  target_sodium_mg: number;
}

export interface DiaryEntryDto {
  id: string;
  client_uuid: string | null;
  logged_date: string;
  meal_slot: MealSlot;
  food_id: string | null;
  food_name: string;
  food_source: string;
  portion_label: string;
  amount: number;
  gram_weight: number;
  kcal: number;
  protein_g: number;
  carbs_g: number;
  fat_g: number;
  fiber_g: number;
  sugar_g: number;
  sodium_mg: number;
}

export interface ExerciseEntryDto {
  id: string;
  client_uuid: string | null;
  logged_date: string;
  activity_name: string;
  met_value: number | null;
  duration_min: number;
  calories_burned: number;
}

export interface DiarySummaryDto {
  food_kcal: number;
  protein_g: number;
  carbs_g: number;
  fat_g: number;
  fiber_g: number;
  sugar_g: number;
  sodium_mg: number;
  exercise_kcal: number;
  include_exercise_in_budget: boolean;
  effective_goal_kcal: number;
  remaining_kcal: number;
}

export interface DiaryDayResponse {
  date: string;
  targets: DiaryTargetDto | null;
  entries: DiaryEntryDto[];
  exercises: ExerciseEntryDto[];
  summary: DiarySummaryDto;
}

export interface MetActivity {
  id: string;
  name: string;
  category: string;
  met: number;
}

export interface WeightLogDto {
  id: string;
  client_uuid: string | null;
  logged_date: string;
  weight_kg: number;
  moving_avg_7d: number;
  note: string | null;
}

export interface WeightHistoryResponse {
  logs: WeightLogDto[];
  latest_weight_kg: number | null;
}

export interface StatsSummaryResponse {
  days_requested: number;
  days_logged: number;
  avg_kcal: number;
  avg_protein_g: number;
  avg_carbs_g: number;
  avg_fat_g: number;
}

export interface ImportedNutritionPreview {
  name: string;
  brand: string | null;
  serving_label: string;
  serving_grams: number;
  nutrients_per_100: NutrientsPer100;
  per_serving: NutrientsPer100;
  source_url: string;
}

export interface AdminSettingsDto {
  has_custom_usda_key: boolean;
  usda_key_preview: string | null;
}

// --- Salo Quests & Pixel Hero ---

export type HabitPolarity = 'positive' | 'negative' | 'both';
export type TaskKind = 'daily' | 'todo';

export type RecurrenceRule =
  | { type: 'daily' }
  | { type: 'weekdays'; days: number[] }
  | { type: 'weekly'; weekday: number }
  | { type: 'monthly'; day_of_month: number }
  | { type: 'interval_days'; every_n: number; anchor_date: string };

export interface RpgDeltaResult {
  level: number;
  xp: number;
  xp_to_next: number;
  coins: number;
  hp: number;
  max_hp: number;
  xp_delta: number;
  coins_delta: number;
  hp_delta: number;
  leveled_up: boolean;
  levels_gained: number;
}

export interface PixelShopItem {
  id: string;
  slot: string;
  name: string;
  price: number;
  description: string;
}

export interface HeroProfileDto {
  user_id: string;
  hero_name: string;
  level: number;
  xp: number;
  xp_to_next: number;
  coins: number;
  hp: number;
  max_hp: number;
  skin_tone: string;
  hair_style: string;
  hair_color: string;
  outfit: string;
  hat: string | null;
  accessory: string | null;
  pet: string | null;
  custom_pixel_grid: (string | null)[][] | null;
  tapestry?: (string | null)[][] | null;
  unlocked_items: string[];
  nutrition_only_mode: boolean;
  enable_hp_penalty: boolean;
  updated_at: string;
}

export interface HeroResponse {
  profile: HeroProfileDto;
  shop_catalog: PixelShopItem[];
}

export interface TagDto {
  id: string;
  name: string;
  color_hex: string;
  created_at: string;
}

export interface HabitDto {
  id: string;
  title: string;
  notes: string | null;
  polarity: HabitPolarity;
  positive_count: number;
  negative_count: number;
  streak: number;
  archived: boolean;
  created_at: string;
  updated_at: string;
  reset_frequency: 'daily' | 'weekly' | 'monthly';
  streak_protection: boolean;
  tags: TagDto[];
  period_up: number;
  period_down: number;
}

export interface ScoreHabitResponse {
  habit: HabitDto;
  rpg: RpgDeltaResult;
}

export interface TaskDto {
  id: string;
  kind: TaskKind;
  title: string;
  notes: string | null;
  due_date: string | null;
  recurrence: RecurrenceRule | null;
  completed: boolean;
  completed_on_date: boolean;
  due_on_date: boolean;
  completed_at: string | null;
  archived: boolean;
  tags: TagDto[];
  created_at: string;
  updated_at: string;
  priority: 'normal' | 'urgent';
  streak_protection: boolean;
  streak: number;
  recurrence_history: { effective_from: string; value: RecurrenceRule }[];
}

export interface ToggleTaskResponse {
  task: TaskDto;
  rpg: RpgDeltaResult | null;
}

export interface CalendarDaySummaryDto {
  date: string;
  todo_due_count: number;
  todo_completed_count: number;
  daily_due_count: number;
  daily_completed_count: number;
  urgent_or_important_count: number;
  tag_colors: string[];
}

export interface CalendarMonthResponse {
  year: number;
  month: number;
  days: CalendarDaySummaryDto[];
  undated_todos: TaskDto[];
}

export interface CalendarDayResponse {
  date: string;
  todos_due: TaskDto[];
  dailies_due: TaskDto[];
  undated_todos: TaskDto[];
  habit_logs_count: number;
}

export interface NotificationSettingsDto {
  user_id: string;
  enabled: boolean;
  lead_days: number;
  remind_tags: string[];
  notify_hour: number;
  ntfy_url: string | null;
  updated_at: string;
}

export interface UpcomingReminderDto {
  task_id: string;
  title: string;
  notes: string | null;
  due_date: string;
  days_until_due: number;
  matched_tags: string[];
  trigger_key: string;
}

export interface UpcomingRemindersResponse {
  enabled: boolean;
  lead_days: number;
  remind_tags: string[];
  reminders: UpcomingReminderDto[];
}

export interface QuestsSnapshotResponse {
  tags: TagDto[];
  habits: HabitDto[];
  tasks: TaskDto[];
  daily_completions: Record<string, string[]>;
  hero: HeroProfileDto;
  shop_catalog: PixelShopItem[];
  upcoming_reminders: UpcomingReminderDto[];
}
