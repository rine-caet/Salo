// Pure helpers for the bottom bar. No DOM.

/**
 * True while the on-screen keyboard is open: the visual viewport has shrunk below three
 * quarters of the window. The bar hides then, so it never covers a field or its buttons.
 */
export function navHidden(viewportHeight: number, windowHeight: number): boolean {
  return windowHeight > 0 && viewportHeight < windowHeight * 0.75;
}

const NON_TEXT_INPUTS = new Set(['checkbox', 'radio', 'button', 'submit', 'reset', 'range', 'color', 'file', 'image']);

/** True for an element that brings up the on-screen keyboard. */
export function isTextEntry(
  el: { tagName: string; type?: string; isContentEditable: boolean } | null,
): boolean {
  if (!el) return false;
  if (el.isContentEditable || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT') return true;
  return el.tagName === 'INPUT' && !NON_TEXT_INPUTS.has((el.type ?? '').toLowerCase());
}
