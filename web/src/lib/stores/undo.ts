// The app's one Undo queue, on real timers. Anything still waiting commits when the page is
// hidden or unloaded, so closing the app inside the Undo window never loses a delete.

import { salo } from '../state.svelte';
import { createUndoQueue } from '../undoable';

export const undoQueue = createUndoQueue({
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
});

/**
 * Commits every waiting delete now and drops the toast's Undo. Sign-out calls it first, so the
 * deletes ride the last flush with the old token.
 */
export function flushWaiting() {
  if (undoQueue.pending() === 0) return;
  undoQueue.flush();
  // The toast's Undo can no longer act on what just committed.
  if (salo.toastUndo) salo.clearToast();
}

// A delete still waiting when the session ends never commits into the next one.
salo.onUserReset(() => undoQueue.discard());

if (typeof window !== 'undefined') {
  window.addEventListener('pagehide', flushWaiting);
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden') flushWaiting();
  });
}
