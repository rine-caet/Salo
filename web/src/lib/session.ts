// Pure: the session epoch, the reset hooks behind `salo.onUserReset`, and the order of
// sign-out. No imports, no DOM.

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

/** What `signOutSteps` does, supplied by the store. */
export interface SignOutDeps {
  /** The signed-in user, or null when no one is. */
  userId: string | null;
  discardUnsynced: boolean;
  /** False when the server is too old to take ops. */
  canFlush: boolean;
  /** Sends the user's waiting ops with the current token; rejects when the batch fails. */
  flush(): Promise<{ rejected: number }>;
  /** The user's ops still waiting. */
  queued(): Promise<number>;
  /** Bumps the session epoch and stops sync timers. */
  endSession(): void;
  runResetHooks(): Promise<void>;
  /** Ends the token on the server and forgets it here. */
  logout(): Promise<void>;
  /** Clears the device caches and the store's state. */
  clearLocal(): Promise<void>;
  /** Deletes the user's waiting ops. */
  dropQueued(): Promise<number>;
}

/**
 * Sign-out, in order:
 * 1. One flush with the old token. Changes still waiting (offline, say) stop the sign-out
 *    unless `discardUnsynced`, so the caller can ask first.
 * 2. The session ends (late answers are dropped) and the reset hooks run. A hook may commit
 *    pending work, such as an Undo-window delete, through the outbox.
 * 3. One more flush while the token is still valid, for what the hooks queued.
 * 4. Logout, then the device caches and the store's state are cleared.
 * 5. Only with `discardUnsynced` are the user's waiting ops deleted. Otherwise what is left
 *    (offline, or queued after the last flush) stays in the outbox, stamped to the user, and
 *    goes out at their next sign-in.
 * `rejected` counts the refusals of both flushes, to announce once the clear is done.
 */
export async function signOutSteps(
  d: SignOutDeps,
): Promise<{ signedOut: boolean; unsynced: number; rejected: number }> {
  let rejected = 0;
  let unsynced = 0;
  const flush = async () => {
    if (!d.userId || !d.canFlush) return;
    try {
      rejected += (await d.flush()).rejected;
    } catch {
      // offline or refused as a whole: the ops stay queued
    }
  };
  if (d.userId) {
    await flush();
    unsynced = await d.queued();
    if (unsynced > 0 && !d.discardUnsynced) return { signedOut: false, unsynced, rejected };
  }
  d.endSession();
  await d.runResetHooks();
  await flush();
  await d.logout();
  await d.clearLocal();
  if (d.userId && d.discardUnsynced) await d.dropQueued();
  return { signedOut: true, unsynced, rejected };
}
