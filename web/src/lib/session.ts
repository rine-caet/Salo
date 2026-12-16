// Pure: the session epoch and the reset hooks behind `salo.onUserReset`. No imports, no DOM.

/**
 * Counts sign-outs and account switches. Async work captures the session when it starts and
 * checks it before writing its result, so an answer that lands after sign-out is dropped.
 */
export interface SessionEpoch {
  readonly value: number;
  /** Ends the current session: every earlier `capture()` check turns false. */
  bump(): void;
  /** A check that stays true while the session it was taken in lasts. */
  capture(): () => boolean;
}

export function createSessionEpoch(): SessionEpoch {
  let value = 0;
  return {
    get value() {
      return value;
    },
    bump() {
      value += 1;
    },
    capture() {
      const at = value;
      return () => at === value;
    },
  };
}

export type ResetHook = () => void | Promise<void>;

/** The hooks run when the signed-in user's local data is cleared. */
export function createResetHooks() {
  const hooks = new Set<ResetHook>();
  return {
    /** Adds a hook; the returned function removes it again. */
    add(fn: ResetHook): () => void {
      hooks.add(fn);
      return () => {
        hooks.delete(fn);
      };
    },
    /** Runs every hook and waits for them all; a hook that throws does not stop the others. */
    async run(): Promise<void> {
      await Promise.allSettled([...hooks].map(async (fn) => fn()));
    },
  };
}
