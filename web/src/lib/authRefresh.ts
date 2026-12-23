// Pure: the access-token refresh, one at a time, and when a failed one ends the session.
// No imports, no DOM.

export type RefreshOutcome = 'refreshed' | 'rotated-elsewhere' | 'expired' | 'failed';

/**
 * What a refresh reply means. `status` is null when no reply came (offline). Only a refusal
 * (401/403) of the token that is still stored ends the session: another tab may have rotated
 * it meanwhile (its new tokens are good), and a restarting (502), busy (429) or unreachable
 * server leaves the session for a later try.
 */
export function refreshOutcome(
  status: number | null,
  sent: string,
  storedNow: string | null,
): RefreshOutcome {
  if (status !== null && status >= 200 && status < 300) return 'refreshed';
  // Signed out in another tab meanwhile.
  if (storedNow === null) return 'expired';
  if (storedNow !== sent) return 'rotated-elsewhere';
  if (status === 401 || status === 403) return 'expired';
  return 'failed';
}

export interface RefresherDeps {
  readRefreshToken(): string | null;
  /** Posts the refresh token; rejects when no reply came. */
  post(token: string): Promise<{ status: number; json(): Promise<unknown> }>;
  /** Stores the new tokens (the reply's body). */
  save(body: unknown): void;
  /** Forgets the stored session. */
  clear(): void;
  /** The session has ended: the app returns to sign-in. */
  onExpired(): void;
}

/**
 * Returns the refresh function: true when the stored access token is fresh again (refreshed
 * here or by another tab) and the request can be retried. Calls made while one runs share it.
 */
export function createRefresher(deps: RefresherDeps): () => Promise<boolean> {
  let inFlight: Promise<boolean> | null = null;

  async function run(sent: string): Promise<boolean> {
    let status: number | null = null;
    let body: unknown = null;
    try {
      const resp = await deps.post(sent);
      status = resp.status;
      if (status >= 200 && status < 300) body = await resp.json();
    } catch {
      // no reply, or an unreadable one: try again later
      if (status !== null && status >= 200 && status < 300) return false;
      status = null;
    }
    const outcome = refreshOutcome(status, sent, deps.readRefreshToken());
    if (outcome === 'refreshed') {
      deps.save(body);
      return true;
    }
    if (outcome === 'rotated-elsewhere') return true;
    if (outcome === 'expired') {
      deps.clear();
      deps.onExpired();
    }
    return false;
  }

  return () => {
    if (inFlight) return inFlight;
    const sent = deps.readRefreshToken();
    if (!sent) return Promise.resolve(false);
    const p = run(sent);
    inFlight = p;
    const done = () => {
      if (inFlight === p) inFlight = null;
    };
    p.then(done, done);
    return p;
  };
}
