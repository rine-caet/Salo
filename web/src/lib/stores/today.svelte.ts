// The calendar day, kept current: read again when the app comes back to the foreground or gets
// focus, so a screen left open past midnight does not keep showing (or logging to) yesterday.

import { todayIsoDate } from '../units';

class CurrentDay {
  value = $state(todayIsoDate());

  /** Reads the clock now; returns today's date and updates `value` if the day has turned. */
  refresh(): string {
    const t = todayIsoDate();
    if (t !== this.value) this.value = t;
    return t;
  }
}

export const currentDay = new CurrentDay();

if (typeof window !== 'undefined') {
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') currentDay.refresh();
  });
  window.addEventListener('focus', () => currentDay.refresh());
}
