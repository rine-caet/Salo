// Pure rules of the outbox (the queued offline ops): whose op is whose, which op a sync
// error names, the record of refused ops, and what the sync banner says. No imports, no DOM.

/** What the outbox stamps on an op: the user it was queued for. */
export interface Owned {
  user_id?: string | null;
}

/**
 * An op belongs to the user stamped on it. An unstamped op (queued by 0.1.x, or before anyone
 * signed in) belongs to whoever syncs next; that sync stamps it with their id.
 */
export function ownedBy(op: Owned, userId: string | null): boolean {
  return op.user_id == null || op.user_id === userId;
}

/**
 * The queued ops a new op with `replaceKey` supersedes: the user's ops carrying the same key
 * (one journal save per day waits in the outbox, the latest). Ops without a key are never removed.
 */
export function supersededIds(
  queue: readonly (Owned & { id?: number; replace_key?: string })[],
  replaceKey: string,
  userId: string | null,
): number[] {
  return queue
    .filter((op) => op.id !== undefined && op.replace_key === replaceKey && ownedBy(op, userId))
    .map((op) => op.id as number);
}

export interface BatchOutcome<T> {
  /**
   * Ops the server refused, each with its error. `ambiguous` marks an op that only may have
   * been refused: an old-format error named an id that more than one op of the batch carries.
   */
  rejected: { op: T; error: string; ambiguous?: boolean }[];
  /** Errors that name no op of the batch. */
  unmatched: string[];
}

const INVALID = ': invalid operation: ';

/**
 * Matches the server's per-op `errors` to the ops sent. A current server names every op by
 * its position (`op[3]: …`), which is exact. Older servers named an op they could not read by
 * its string `id` (`<id>: invalid operation: …`); ops often share an id (a create and an
 * update of one habit), so that form only narrows it down. Errors come in batch order, so the
 * op lies between the ops named by the nearest position errors around it. One op with the id
 * there is the refused one; several are all recorded as possibly refused rather than guessed.
 * Every op is recorded at most once.
 */
export function sortBatchOutcome<T extends { payload: Record<string, unknown> }>(
  sent: readonly T[],
  errors: readonly string[],
): BatchOutcome<T> {
  const out: BatchOutcome<T> = { rejected: [], unmatched: [] };
  // The op each position error names, or -1 for an error of another form.
  const named = errors.map((error) => {
    const m = /^op\[(\d+)\]: /.exec(error);
    const i = m ? Number(m[1]) : -1;
    return i < sent.length ? i : -1;
  });
  const recorded = new Set<number>();
  errors.forEach((error, k) => {
    if (named[k] >= 0) {
      if (recorded.has(named[k])) out.unmatched.push(error);
      else {
        recorded.add(named[k]);
        out.rejected.push({ op: sent[named[k]], error });
      }
      return;
    }
    const at = error.indexOf(INVALID);
    if (/^op\[\d+\]: /.test(error) || at <= 0) {
      out.unmatched.push(error);
      return;
    }
    const label = error.slice(0, at);
    let lo = -1;
    for (let j = k - 1; j >= 0 && lo < 0; j--) lo = named[j];
    let hi = sent.length;
    for (let j = k + 1; j < errors.length && hi === sent.length; j++) if (named[j] >= 0) hi = named[j];
    const candidates: number[] = [];
    for (let i = lo + 1; i < hi; i++) if (sent[i].payload.id === label) candidates.push(i);
    const fresh = candidates.filter((i) => !recorded.has(i));
    if (candidates.length === 0 || fresh.length === 0) {
      out.unmatched.push(error);
      return;
    }
    const ambiguous = candidates.length > 1;
    for (const i of fresh) {
      recorded.add(i);
      out.rejected.push(ambiguous ? { op: sent[i], error, ambiguous } : { op: sent[i], error });
    }
  });
  return out;
}

/** One op the server refused, kept on the device in the `sync_rejected` record. */
export interface RejectedOp {
  /** The op type, or null for an error that named no op of its batch. */
  op: string | null;
  payload: Record<string, unknown> | null;
  /** The server's error text. */
  error: string;
  /** The error may name another op of its batch with the same id (an older server's form). */
  ambiguous?: boolean;
  user_id: string;
  /** When the op was queued (null for an unmatched error). */
  queued_at: string | null;
  rejected_at: string;
}

/** The `sync_rejected` record keeps this many of the newest entries. */
export const REJECTED_KEEP = 200;

export function appendRejected(
  list: readonly RejectedOp[],
  more: readonly RejectedOp[],
  keep = REJECTED_KEEP,
): RejectedOp[] {
  return [...list, ...more].slice(-keep);
}

/** How long a queue may wait online before the banner says "Syncing…". */
export const SLOW_SYNC_MS = 2000;

export interface OutboxState {
  online: boolean;
  /** Changes waiting in the outbox. */
  queued: number;
  syncing: boolean;
  /** The last flush failed (and nothing has succeeded since). */
  failed: boolean;
  /** The queue has been waiting online for SLOW_SYNC_MS or longer. */
  slow: boolean;
}

/**
 * The sync banner: nothing for the moment a write waits online; a calm "Syncing…" once the
 * wait is slow; "Not synced" after a failed flush; "Offline" while offline. `action` offers
 * "Sync now".
 */
export function outboxStatus(s: OutboxState): { text: string; action: boolean } | null {
  if (s.online && s.queued === 0) return null;
  const waiting = s.queued > 0 ? ` · ${s.queued} change${s.queued === 1 ? '' : 's'} waiting` : '';
  if (s.syncing && (!s.online || s.failed)) return { text: `Syncing…${waiting}`, action: false };
  if (!s.online) return { text: `Offline${waiting}`, action: true };
  if (s.failed) return { text: `Not synced${waiting}`, action: true };
  if (s.slow) return { text: `Syncing…${waiting}`, action: false };
  return null;
}

/**
 * Fetches a server copy and hands it to `apply` only if it is still current when it arrives:
 * the session still lasts, no local edit was counted while the request was out, and nothing
 * waits in the outbox. A change made meanwhile is newer than the copy, so the screen keeps it.
 * With ops already waiting, nothing is fetched. Returns whether the copy was applied; a failed
 * fetch rejects.
 */
export async function loadServerCopy<T>(deps: {
  fetch: () => Promise<T>;
  /** The session check taken when the load started. */
  live: () => boolean;
  /** A counter of local edits, bumped as each one is made. */
  edits: () => number;
  /** Ops waiting in the outbox. */
  queued: () => Promise<number>;
  apply: (copy: T) => void | Promise<void>;
}): Promise<boolean> {
  const editsBefore = deps.edits();
  if ((await deps.queued()) > 0) return false;
  const copy = await deps.fetch();
  if (!deps.live() || deps.edits() !== editsBefore || (await deps.queued()) > 0) return false;
  await deps.apply(copy);
  return true;
}

/**
 * One flush at a time. A caller for the user whose flush is running waits for it; when ops
 * were queued meanwhile (its `remaining` > 0) the caller runs the next flush for them instead of
 * returning the earlier result, so a change made during a slow sync is sent. When the running
 * flush fails, its callers fail too (the queue is as it was). A caller for another user waits
 * for the running flush to end first.
 */
export function createFlushRunner<R extends { remaining: number }>(
  run: (userId: string) => Promise<R>,
): (userId: string) => Promise<R> {
  let inFlight: { userId: string; promise: Promise<R> } | null = null;
  return async (userId) => {
    while (inFlight) {
      const current = inFlight;
      if (current.userId !== userId) {
        await current.promise.catch(() => undefined);
        continue;
      }
      const res = await current.promise;
      if (res.remaining === 0) return res;
      // Another caller may have started the next flush already: join that one.
      if (inFlight && inFlight !== current) continue;
      break;
    }
    const promise = run(userId);
    const entry = { userId, promise };
    inFlight = entry;
    const done = () => {
      if (inFlight === entry) inFlight = null;
    };
    promise.then(done, done);
    return promise;
  };
}
