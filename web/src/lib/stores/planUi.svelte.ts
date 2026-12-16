// The Plan tab's view state and the quest sheet's target. Module-level, so it survives tab
// switches within the session; the sub-tab also survives a reload via sessionStorage.

import type { QuestItem, QuestKind } from '../types/quests.ts';
import { todayIsoDate } from '../units.ts';

export type PlanSub = 'quests' | 'calendar' | 'consistency';
export type CalZoom = 'year' | 'month' | 'day';
export type QuestFilter = 'all' | 'habits' | 'dailies' | 'todos';
export type QuestSheetTarget =
  | { mode: 'new'; kind: QuestKind; date: string | null }
  | { mode: 'edit'; item: QuestItem };

const SUB_KEY = 'salo_plan_sub';
const SUBS: readonly PlanSub[] = ['quests', 'calendar', 'consistency'];

function savedSub(): PlanSub {
  try {
    const raw = sessionStorage.getItem(SUB_KEY);
    return SUBS.find((s) => s === raw) ?? 'quests';
  } catch {
    return 'quests';
  }
}

const today = todayIsoDate();

class PlanUiStore {
  #sub = $state<PlanSub>(savedSub());
  filter = $state<QuestFilter>('all');
  tagId = $state<string | null>(null);
  zoom = $state<CalZoom>('month');
  selected = $state(today);
  viewYear = $state(Number(today.slice(0, 4)));
  viewMonth = $state(Number(today.slice(5, 7)));
  sheet = $state<QuestSheetTarget | null>(null);

  get sub(): PlanSub {
    return this.#sub;
  }

  set sub(next: PlanSub) {
    this.#sub = next;
    try {
      sessionStorage.setItem(SUB_KEY, next);
    } catch {
      // storage unavailable: the choice lasts for this page only
    }
  }
}

export const planUi = new PlanUiStore();

export function openQuestSheet(t: QuestSheetTarget): void {
  planUi.sheet = t;
}

export function closeQuestSheet(): void {
  planUi.sheet = null;
}
