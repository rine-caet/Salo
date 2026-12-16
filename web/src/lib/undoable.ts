// Pure deferred commits with Undo: a delete hides at once and commits after the Undo window,
// unless it is undone first. No imports, no DOM; the timers are passed in.

export interface Timers {
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
}

export function createUndoQueue(timers: Timers, ms = 5000) {
  const waiting = new Map<number, { commit: () => void; handle: unknown }>();
  let seq = 0;

  /** Runs one waiting commit, once; false when it already ran or was undone. */
  function run(id: number): boolean {
    const job = waiting.get(id);
    if (!job) return false;
    waiting.delete(id);
    timers.clear(job.handle);
    job.commit();
    return true;
  }

  return {
    /** Commits after the window unless undone; returns the undo, a no-op once committed. */
    schedule(commit: () => void, revert: () => void): () => void {
      seq += 1;
      const id = seq;
      const handle = timers.set(() => run(id), ms);
      waiting.set(id, { commit, handle });
      return () => {
        const job = waiting.get(id);
        if (!job) return;
        waiting.delete(id);
        timers.clear(job.handle);
        revert();
      };
    },

    /** Commits everything still waiting, now (the page is going away). */
    flush(): void {
      for (const id of [...waiting.keys()]) run(id);
    },

    /** Forgets everything still waiting, without committing or reverting (the session ended). */
    discard(): void {
      for (const job of waiting.values()) timers.clear(job.handle);
      waiting.clear();
    },

    pending(): number {
      return waiting.size;
    },
  };
}
