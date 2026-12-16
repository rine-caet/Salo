// Pure: where Tab goes inside a modal sheet. No imports, no DOM.

/**
 * The index of the focusable element Tab (or Shift+Tab with `shift`) should move to so focus
 * stays inside the sheet, or null when the browser's own move already does. `current` is the
 * focused element's index among the `count` focusable ones, or -1 when focus is elsewhere.
 * With nothing focusable, -1: keep focus on the sheet itself.
 */
export function trapTab(count: number, current: number, shift: boolean): number | null {
  if (count === 0) return -1;
  if (current < 0) return shift ? count - 1 : 0;
  if (shift && current === 0) return count - 1;
  if (!shift && current === count - 1) return 0;
  return null;
}

// Skipped by Tab: disabled controls and anything with tabindex -1 (a roving group's others).
const REACHABLE = ':not([tabindex="-1"]):not([disabled])';

/** What Tab can reach inside a sheet, as a CSS selector. */
export const FOCUSABLE = ['a[href]', 'button', 'input:not([type="hidden"])', 'select', 'textarea', '[tabindex]']
  .map((s) => s + REACHABLE)
  .join(', ');
