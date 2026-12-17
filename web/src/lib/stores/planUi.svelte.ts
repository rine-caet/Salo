// The Plan tab's view state and the quest sheet's target. Module-level, so it survives tab
// switches within the session; the sub-tab also survives a reload via sessionStorage. `reset()`
// runs when the user's data is cleared (sign-out, account switch).

import { currentDay, onDayChange } from '../currentDay.svelte.ts';
import type { QuestItem, QuestKind } from '../types/quests.ts';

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

const yearOf = (iso: string) => Number(iso.slice(0, 4));
const monthOf = (iso: string) => Number(iso.slice(5, 7));

class PlanUiStore {
  #sub = $state<PlanSub>(savedSub());
  filter = $state<QuestFilter>('all');
  tagId = $state<string | null>(null);
  zoom = $state<CalZoom>('month');
  selected = $state(currentDay.value);
  viewYear = $state(yearOf(currentDay.value));
  viewMonth = $state(monthOf(currentDay.value));
  sheet = $state<QuestSheetTarget | null>(null);
  /** The day the journal sheet shows, or null while it is closed. */
  journalDate = $state<string | null>(null);

  /** Back to a fresh Plan tab: nothing of the last user's sheet, filters or calendar place. */
  reset(): void {
    const today = currentDay.value;
    this.sheet = null;
    this.journalDate = null;
    this.filter = 'all';
    this.tagId = null;
    this.zoom = 'month';
    this.selected = today;
    this.viewYear = yearOf(today);
    this.viewMonth = monthOf(today);
    this.#sub = 'quests';
    try {
      sessionStorage.removeItem(SUB_KEY);
    } catch {
      // storage unavailable: nothing was saved
    }
  }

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

// A calendar left on today moves on to the new today; one on another day stays there.
onDayChange((day, previous) => {
  if (planUi.selected !== previous) return;
  const onItsMonth = planUi.viewYear === yearOf(previous) && planUi.viewMonth === monthOf(previous);
  planUi.selected = day;
  if (onItsMonth) {
    planUi.viewYear = yearOf(day);
    planUi.viewMonth = monthOf(day);
  }
});

export function openQuestSheet(t: QuestSheetTarget): void {
  planUi.sheet = t;
}

export function closeQuestSheet(): void {
  planUi.sheet = null;
}

export function openJournal(date: string): void {
  planUi.journalDate = date;
}

export function closeJournal(): void {
  planUi.journalDate = null;
}
