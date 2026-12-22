// Opens a link outside Salo: the system browser in the Tauri apps (tauri-plugin-opener), a new
// tab in a browser. The app's own window never navigates. Only http, https and mailto open.
const SAFE = new Set(['http:', 'https:', 'mailto:']);

type Invoke = (cmd: string, args?: unknown) => Promise<unknown>;

export function openExternal(url: string): void {
  if (typeof window === 'undefined') return;
  let protocol: string;
  try {
    protocol = new URL(url).protocol;
  } catch {
    return;
  }
  if (!SAFE.has(protocol)) return;
  const invoke = (window as unknown as { __TAURI_INTERNALS__?: { invoke?: Invoke } }).__TAURI_INTERNALS__?.invoke;
  if (typeof invoke === 'function') {
    void invoke('plugin:opener|open_url', { url }).catch(() => {});
  } else {
    window.open(url, '_blank', 'noopener,noreferrer');
  }
}
