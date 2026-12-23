// The (+) sheet's kinds, in order. Nutrition-only mode has no quests, but keeps the journal
// (Plan is hidden there, so this tile is its way in).

export type AddKind = 'food' | 'water' | 'quest' | 'weight' | 'workout' | 'journal';

const ALL_KINDS: readonly AddKind[] = ['food', 'water', 'quest', 'weight', 'workout', 'journal'];

export function addKinds(nutritionOnly: boolean): AddKind[] {
  return ALL_KINDS.filter((k) => !(nutritionOnly && k === 'quest'));
}

/** What each (+) tile shows. Icon names are `Icon` names. */
export const ADD_KIND_META: Record<
  AddKind,
  { label: string; hint: string; icon: 'diet' | 'water' | 'plan' | 'weight' | 'workout' | 'journal' }
> = {
  food: { label: 'Food', hint: 'Meal or snack', icon: 'diet' },
  water: { label: 'Water', hint: 'Glass, cup or bottle', icon: 'water' },
  quest: { label: 'Quest', hint: 'Habit, daily or to-do', icon: 'plan' },
  weight: { label: 'Weight', hint: "Today's weigh-in", icon: 'weight' },
  workout: { label: 'Workout', hint: 'Session, cardio or rest', icon: 'workout' },
  journal: { label: 'Journal', hint: 'Write about today', icon: 'journal' },
};

/** localStorage flag set once the first-run "Tap +" hint has been shown. */
export const ADD_HINT_KEY = 'salo.hint.add';

/** The first-run hint shows once, to a user with nothing logged yet. */
export function shouldShowAddHint(seen: boolean, entries: number): boolean {
  return !seen && entries === 0;
}

/**
 * The day (+) > Food logs to: the day the Food tab shows when it is open on Food, else today
 * (Home and the other tabs show no date).
 */
export function foodLogDate(s: { tab: string; dietSub: string; activeDate: string; today: string }): string {
  return s.tab === 'diet' && s.dietSub === 'food' ? s.activeDate : s.today;
}
