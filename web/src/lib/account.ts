// Pure: password rules and invite states for the account and admin screens. No imports.

/** The server's rule (registration and password change): at least 8 characters. */
export const MIN_PASSWORD_CHARS = 8;

/** What is wrong with a new password and its repeat, or null when both are fine. */
export function passwordProblem(password: string, repeat: string): string | null {
  // Characters, as the server counts them, not UTF-16 units.
  if ([...password].length < MIN_PASSWORD_CHARS) return `Use at least ${MIN_PASSWORD_CHARS} characters.`;
  if (password !== repeat) return 'The two passwords are not the same.';
  return null;
}

/** An invite code's state for the admin list; only an unused, unexpired code is worth sharing. */
export function inviteStatus(
  inv: { used_by: string | null; expires_at: string },
  nowMs: number,
): { label: string; usable: boolean } {
  if (inv.used_by) return { label: 'Used', usable: false };
  const expires = Date.parse(inv.expires_at);
  if (Number.isFinite(expires) && expires <= nowMs) return { label: 'Expired', usable: false };
  return { label: 'Not used yet', usable: true };
}
