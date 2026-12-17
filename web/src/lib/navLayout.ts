// Pure helpers for the bottom bar. No DOM.

/**
 * True while the on-screen keyboard is open: the visual viewport has shrunk below three
 * quarters of the window. The bar hides then, so it never covers a field or its buttons.
 */
export function navHidden(viewportHeight: number, windowHeight: number): boolean {
  return windowHeight > 0 && viewportHeight < windowHeight * 0.75;
}
