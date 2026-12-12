import { Html5Qrcode } from 'html5-qrcode';

export interface ActiveScannerHandle {
  stop: () => Promise<void>;
}

interface TauriInternals {
  invoke?: (cmd: string, args?: unknown) => Promise<unknown>;
}

function getTauriInvoke(): ((cmd: string, args?: unknown) => Promise<unknown>) | null {
  if (typeof window === 'undefined') return null;
  const w = window as unknown as { __TAURI_INTERNALS__?: TauriInternals };
  return typeof w.__TAURI_INTERNALS__?.invoke === 'function' ? w.__TAURI_INTERNALS__.invoke : null;
}

export function isNativeTauriScanner(): boolean {
  if (!getTauriInvoke()) return false;
  if (typeof navigator === 'undefined') return true;
  return /android|iphone|ipad|ipod/i.test(navigator.userAgent);
}

function extractErrorMessage(err: unknown, fallback: string): string {
  if (typeof err === 'string' && err.trim()) return err.trim();
  if (err instanceof Error && err.message.trim()) return err.message.trim();
  if (err && typeof err === 'object' && 'message' in err) {
    const msg = (err as { message?: unknown }).message;
    if (typeof msg === 'string' && msg.trim()) return msg.trim();
  }
  return fallback;
}

function setNativeScanMode(active: boolean, onNativeActive?: (active: boolean) => void): void {
  if (typeof document !== 'undefined') {
    document.documentElement.classList.toggle('salo-native-scan', active);
  }
  onNativeActive?.(active);
}

export async function openScannerAppSettings(): Promise<void> {
  const invoke = getTauriInvoke();
  if (!invoke) return;
  try {
    await invoke('plugin:barcode-scanner|open_app_settings');
  } catch {
    // ignore if unavailable
  }
}

/**
 * Starts barcode scanning using the native Tauri plugin when running on Android/iOS,
 * falling back to rear-camera WebRTC scanning via `html5-qrcode` in browsers/PWA.
 */
export async function startBarcodeScan(
  elementId: string,
  onDetected: (barcode: string) => void,
  onError: (message: string, needsSettings?: boolean) => void,
  onNativeActive?: (active: boolean) => void,
): Promise<ActiveScannerHandle> {
  const invoke = getTauriInvoke();

  if (invoke && isNativeTauriScanner()) {
    try {
      const checkRes = (await invoke('plugin:barcode-scanner|check_permissions')) as {
        camera?: string;
      } | null;
      let camState = checkRes?.camera ?? 'prompt';

      if (camState !== 'granted') {
        const reqRes = (await invoke('plugin:barcode-scanner|request_permissions')) as {
          camera?: string;
        } | null;
        camState = reqRes?.camera ?? camState;
      }

      if (camState !== 'granted') {
        onError(
          'Camera permission denied. Tap "Open App Settings" to allow Camera access for Salo.',
          true,
        );
        return { stop: async () => {} };
      }
    } catch (err) {
      onError(extractErrorMessage(err, 'Could not request camera permission.'), true);
      return { stop: async () => {} };
    }

    let cancelled = false;
    let finished = false;

    setNativeScanMode(true, onNativeActive);

    const stopNative = async () => {
      if (finished) {
        setNativeScanMode(false, onNativeActive);
        return;
      }
      cancelled = true;
      finished = true;
      setNativeScanMode(false, onNativeActive);
      try {
        await invoke('plugin:barcode-scanner|cancel');
      } catch {
        // ignore if already dismantled
      }
    };

    void invoke('plugin:barcode-scanner|scan', {
      windowed: true,
      cameraDirection: 'back',
      formats: ['EAN_13', 'EAN_8', 'UPC_A', 'UPC_E', 'CODE_128', 'CODE_39'],
    })
      .then(async (raw) => {
        if (finished || cancelled) return;
        finished = true;
        setNativeScanMode(false, onNativeActive);
        const result = raw as { content?: string } | null;
        const clean = result?.content?.trim();
        if (clean) {
          try {
            await invoke('plugin:barcode-scanner|vibrate');
          } catch {
            // vibrate optional
          }
          onDetected(clean);
        } else {
          onError('No barcode content detected. Try aligning the barcode inside the frame.');
        }
      })
      .catch((err) => {
        if (finished || cancelled) return;
        finished = true;
        setNativeScanMode(false, onNativeActive);
        const msg = extractErrorMessage(err, 'Native camera scanner failed.');
        if (msg.toLowerCase().includes('cancel')) return;
        const needsSettings = msg.toLowerCase().includes('permission');
        onError(msg, needsSettings);
      });

    return { stop: stopNative };
  }

  const scanner = new Html5Qrcode(elementId);
  let stopped = false;

  const safeStop = async () => {
    if (stopped) return;
    stopped = true;
    try {
      await scanner.stop();
    } catch {
      // ignore if never started
    }
    try {
      scanner.clear();
    } catch {
      // ignore
    }
  };

  try {
    await scanner.start(
      { facingMode: 'environment' },
      { fps: 10, qrbox: { width: 250, height: 130 } },
      (decodedText) => {
        const clean = decodedText.trim();
        if (clean) {
          void safeStop().then(() => onDetected(clean));
        }
      },
      () => {
        // Ignore frame-level decode misses while camera is scanning
      },
    );
  } catch (err) {
    await safeStop();
    onError(
      extractErrorMessage(
        err,
        'Camera unavailable. Make sure camera permission is allowed over HTTPS.',
      ),
    );
  }

  return { stop: safeStop };
}
