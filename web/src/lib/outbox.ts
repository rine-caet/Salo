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

export interface BatchOutcome<T> {
  /** Ops the server refused, each with its error. */
  rejected: { op: T; error: string }[];
  /** Errors that name no op of the batch. */
  unmatched: string[];
}

const INVALID = ': invalid operation: ';

/**
 * Matches the server's per-op `errors` to the ops sent, in order. The server names an op by
 * its index (`op[3]: …`) or, for an op it could not read that has a string `id`, by that id
 * (`<id>: invalid operation: …`). Errors come in batch order, so an id names the first op with
 * that id after the previous error's op. Every op is named at most once.
 */
export function sortBatchOutcome<T extends { payload: Record<string, unknown> }>(
  sent: readonly T[],
  errors: readonly string[],
): BatchOutcome<T> {
  const out: BatchOutcome<T> = { rejected: [], unmatched: [] };
  const taken = new Set<number>();
  let last = -1;
  for (const error of errors) {
    let idx = -1;
    const byIndex = /^op\[(\d+)\]: /.exec(error);
    if (byIndex) {
      const i = Number(byIndex[1]);
      if (i < sent.length && !taken.has(i)) idx = i;
    } else if (error.indexOf(INVALID) > 0) {
      const label = error.slice(0, error.indexOf(INVALID));
      for (let i = last + 1; i < sent.length; i++) {
        if (!taken.has(i) && sent[i].payload.id === label) {
          idx = i;
          break;
        }
      }
    }
    if (idx < 0) {
      out.unmatched.push(error);
      continue;
    }
    taken.add(idx);
    last = idx;
    out.rejected.push({ op: sent[idx], error });
  }
  return out;
}

/** One op the server refused, kept on the device in the `sync_rejected` record. */
export interface RejectedOp {
  /** The op type, or null for an error that named no op of its batch. */
  op: string | null;
  payload: Record<string, unknown> | null;
  /** The server's error text. */
  error: string;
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
