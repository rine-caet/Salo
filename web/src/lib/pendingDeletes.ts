// Pure: the "Delete forever" ops waiting out their undo window, by quest id. Restore and a user
// reset cancel them, so a quest restored inside the window is never deleted after all.

import { UNDO_MS } from './quests.ts';

export interface PendingDeletes {
  /** Runs `send` after the undo window, unless cancelled; replaces any earlier one for `id`. */
  schedule(id: string, send: () => void): void;
  /** Cancels the pending delete of `id`; `true` if there was one. */
  cancel(id: string): boolean;
  has(id: string): boolean;
  /** Cancels every pending delete (sign-out, account switch). */
  cancelAll(): void;
}

export function createPendingDeletes(
  setTimer: (fn: () => void, ms: number) => unknown = (fn, ms) => setTimeout(fn, ms),
  clearTimer: (handle: unknown) => void = (h) => clearTimeout(h as ReturnType<typeof setTimeout>),
): PendingDeletes {
  const timers = new Map<string, unknown>();
  const cancel = (id: string) => {
    if (!timers.has(id)) return false;
    clearTimer(timers.get(id));
    timers.delete(id);
    return true;
  };
  return {
    schedule(id, send) {
      cancel(id);
      timers.set(
        id,
        setTimer(() => {
          timers.delete(id);
          send();
        }, UNDO_MS),
      );
    },
    cancel,
    has: (id) => timers.has(id),
    cancelAll() {
      for (const id of [...timers.keys()]) cancel(id);
    },
  };
}
