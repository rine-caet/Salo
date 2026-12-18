// The server API level this app needs (spec section 16). Pure: no imports.

export const REQUIRED_API_LEVEL = 6;

export const SERVER_TOO_OLD_MESSAGE = 'Your Salo server is older than this app — update the server';

/** True for a health response from a server this app cannot use. 0.1.x servers send no level. */
export function isServerTooOld(h: { api_level?: number | null }): boolean {
  return typeof h.api_level !== 'number' || h.api_level < REQUIRED_API_LEVEL;
}

/**
 * Whether a sync may send ops: not to a server too old for this app, and not before its level
 * is known (an app that started offline asks the server's health first).
 */
export function syncGate(apiLevel: number | null, tooOld: boolean): 'go' | 'check' | 'stop' {
  if (tooOld) return 'stop';
  return apiLevel === null ? 'check' : 'go';
}

/** Thrown when connecting to a server that is too old; carries the version it reported. */
export class ServerTooOldError extends Error {
  readonly version: string;

  constructor(version: string) {
    super(SERVER_TOO_OLD_MESSAGE);
    this.name = 'ServerTooOldError';
    this.version = version;
  }
}
