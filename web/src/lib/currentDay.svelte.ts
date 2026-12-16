// The local date as reactive state, for views that stay mounted across midnight (the Plan tab on
// a phone left open overnight). `dayWatch.ts` notices the change; listeners run after `value`
// has moved, so they read the new day.

import { watchDay, type DayWatchEnv } from './dayWatch.ts';
import { todayIsoDate } from './units.ts';

type DayListener = (day: string, previous: string) => void;

class CurrentDay {
  value = $state(todayIsoDate());
}

export const currentDay = new CurrentDay();

const listeners = new Set<DayListener>();

/** Runs `fn` after each change of the local date; the returned function removes it. */
export function onDayChange(fn: DayListener): () => void {
  listeners.add(fn);
  return () => {
    listeners.delete(fn);
  };
}

if (typeof document !== 'undefined' && typeof window !== 'undefined') {
  const env: DayWatchEnv = {
    today: todayIsoDate,
    visible: () => document.visibilityState === 'visible',
    every(ms, fn) {
      const id = setInterval(fn, ms);
      return () => clearInterval(id);
    },
    on(event, fn) {
      const target: EventTarget = event === 'focus' ? window : document;
      target.addEventListener(event, fn);
      return () => target.removeEventListener(event, fn);
    },
  };
  watchDay(env, currentDay.value, (day, previous) => {
    currentDay.value = day;
    for (const fn of [...listeners]) fn(day, previous);
  });
}
