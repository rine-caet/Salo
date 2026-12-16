// The (+) sheet's kinds, in order. Nutrition-only mode has no quests.

export type AddKind = 'food' | 'quest' | 'weight' | 'workout';

const ALL_KINDS: readonly AddKind[] = ['food', 'quest', 'weight', 'workout'];

export function addKinds(nutritionOnly: boolean): AddKind[] {
  return ALL_KINDS.filter((k) => !(nutritionOnly && k === 'quest'));
}
