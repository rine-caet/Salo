// Pure: plain words for network, server and camera errors. No imports, no DOM.

export const UNREACHABLE_MSG =
  'Can’t reach your Salo server. Check the address, and that this device is on the same network or Tailscale.';
const NOT_SALO_MSG = 'Something answered at this address, but it isn’t a Salo server. Check the address and port.';
const SERVER_PROBLEM_MSG = 'Your Salo server had a problem. Try again in a moment.';
const TOO_MANY_MSG = 'Too many tries. Wait a minute, then try again.';

function sentence(msg: string): string {
  const t = msg.trim();
  if (!t) return t;
  const first = t[0].toUpperCase() + t.slice(1);
  return /[.!?]$/.test(first) ? first : `${first}.`;
}

/**
 * A message for an error from a server call, in plain words. Network failures (fetch's
 * TypeError, a timeout), server faults (5xx), rate limits and non-Salo replies get fixed
 * wording; a server's own message is kept, in sentence case; a bare "Request failed (422)"
 * gives `fallback`. Other app errors (an empty address, a too-old server) keep their message.
 */
export function friendlyError(err: unknown, fallback: string): string {
  if (err instanceof TypeError) return UNREACHABLE_MSG;
  if (err instanceof SyntaxError) return NOT_SALO_MSG;
  if (err && typeof err === 'object' && 'name' in err) {
    const name = String((err as { name?: unknown }).name);
    if (name === 'TimeoutError' || name === 'AbortError' || name === 'NetworkError') return UNREACHABLE_MSG;
  }
  if (!(err instanceof Error)) return fallback;
  const status = (err as { status?: unknown }).status;
  if (typeof status === 'number' && status > 0) {
    if (status >= 500) return SERVER_PROBLEM_MSG;
    if (status === 429) return TOO_MANY_MSG;
    if (/^Server responded with HTTP \d+$/.test(err.message)) return NOT_SALO_MSG;
    if (/^Request failed \(\d+\)$/.test(err.message) || !err.message.trim()) return fallback;
    return sentence(err.message);
  }
  return err.message.trim() || fallback;
}

/** A camera error in plain words; `needsSettings` when the fix is a permission. */
export function cameraError(err: unknown): { message: string; needsSettings: boolean } {
  const name =
    err && typeof err === 'object' && 'name' in err ? String((err as { name?: unknown }).name) : '';
  const raw =
    typeof err === 'string'
      ? err
      : err && typeof err === 'object' && 'message' in err
        ? String((err as { message?: unknown }).message ?? '')
        : '';
  const text = `${name} ${raw}`.toLowerCase();
  if (/notallowed|permission|denied|securityerror/.test(text)) {
    return {
      message:
        'Salo isn’t allowed to use the camera. Allow it in the browser or phone settings, or type the barcode below.',
      needsSettings: true,
    };
  }
  if (/notfound|overconstrained|no camera|device not found/.test(text)) {
    return { message: 'No camera found on this device. Type the barcode below instead.', needsSettings: false };
  }
  if (/notreadable|trackstart|could not start video|in use/.test(text)) {
    return {
      message: 'The camera is busy in another app. Close that app, then try again.',
      needsSettings: false,
    };
  }
  return { message: 'The camera didn’t start. Try again, or type the barcode below.', needsSettings: false };
}
