// The (+) sheet's kinds, in order. Nutrition-only mode has no quests.

export type AddKind = 'food' | 'quest' | 'weight' | 'workout';

const ALL_KINDS: readonly AddKind[] = ['food', 'quest', 'weight', 'workout'];

export function addKinds(nutritionOnly: boolean): AddKind[] {
  return ALL_KINDS.filter((k) => !(nutritionOnly && k === 'quest'));
}

/** What each (+) tile shows. Icon names are `Icon` names. */
export const ADD_KIND_META: Record<
  AddKind,
  { label: string; hint: string; icon: 'diet' | 'plan' | 'weight' | 'workout' }
> = {
  food: { label: 'Food', hint: 'Meal or snack', icon: 'diet' },
  quest: { label: 'Quest', hint: 'Habit, daily or to-do', icon: 'plan' },
  weight: { label: 'Weight', hint: "Today's weigh-in", icon: 'weight' },
  workout: { label: 'Workout', hint: 'Session, cardio or rest', icon: 'workout' },
};
