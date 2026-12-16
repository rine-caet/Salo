// Pure: notices when the local date changes under an app left open (overnight on a phone, a
// laptop resumed from sleep). It checks when the page comes back into view or takes focus, and
// once a minute while visible. The browser parts come in through `env`, so tests drive it by hand.

/** How often the date is checked while the page is visible. */
export const DAY_TICK_MS = 60_000;

export interface DayWatchEnv {
  /** The local date, `YYYY-MM-DD`. */
  today(): string;
  /** Whether the page is visible now. */
  visible(): boolean;
  /** Runs `fn` every `ms`; returns a function that stops it. */
  every(ms: number, fn: () => void): () => void;
  /** Listens for a page event; returns a function that stops listening. */
  on(event: 'visibilitychange' | 'focus', fn: () => void): () => void;
}

/**
 * Calls `onChange(day, previous)` each time the local date differs from the last one seen,
 * starting from `start`. Ticks only while the page is visible. Returns a function that stops it.
 */
export function watchDay(
  env: DayWatchEnv,
  start: string,
  onChange: (day: string, previous: string) => void,
): () => void {
  let day = start;
  let stopTick: (() => void) | null = null;

  const check = () => {
    const next = env.today();
    if (next === day) return;
    const previous = day;
    day = next;
    onChange(next, previous);
  };

  const followVisibility = () => {
    if (env.visible()) {
      stopTick ??= env.every(DAY_TICK_MS, check);
      check();
    } else if (stopTick) {
      stopTick();
      stopTick = null;
    }
  };

  const offVisibility = env.on('visibilitychange', followVisibility);
  const offFocus = env.on('focus', check);
  if (env.visible()) stopTick = env.every(DAY_TICK_MS, check);

  return () => {
    offVisibility();
    offFocus();
    stopTick?.();
    stopTick = null;
  };
}
