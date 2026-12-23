import {
  Html5Qrcode,
  Html5QrcodeScannerState,
  type Html5QrcodeCameraScanConfig,
} from 'html5-qrcode';
import { cameraError } from './errors';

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

function isCameraFallbackError(err: unknown): boolean {
  if (err && typeof err === 'object' && 'name' in err) {
    const name = String((err as { name?: unknown }).name ?? '');
    if (name === 'OverconstrainedError' || name === 'NotFoundError') {
      return true;
    }
  }
  const msg = extractErrorMessage(err, '').toLowerCase();
  return (
    msg.includes('overconstrained') ||
    msg.includes('notfounderror') ||
    msg.includes('requested device not found')
  );
}
function setNativeScanMode(active: boolean, onNativeActive?: (active: boolean) => void): void {
  if (typeof document !== 'undefined') {
    document.documentElement.classList.toggle('salo-native-scan', active);
  }
  onNativeActive?.(active);
}

function getResponsiveQrbox(viewfinderWidth: number, viewfinderHeight: number) {
  const width = Math.min(
    viewfinderWidth,
    Math.max(50, Math.min(260, Math.floor(viewfinderWidth * 0.8))),
  );
  const height = Math.min(
    viewfinderHeight,
    Math.max(50, Math.min(140, Math.floor(viewfinderHeight * 0.5))),
  );
  return { width, height };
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
        onError('Salo isn’t allowed to use the camera. Tap Open settings to allow it, or type the barcode below.', true);
        return { stop: async () => {} };
      }
    } catch (err) {
      onError(cameraError(err).message, true);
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
          onError('No barcode found. Hold it inside the frame and try again.');
        }
      })
      .catch((err) => {
        if (finished || cancelled) return;
        finished = true;
        setNativeScanMode(false, onNativeActive);
        const msg = extractErrorMessage(err, '');
        if (msg.toLowerCase().includes('cancel')) return;
        const plain = cameraError(err);
        onError(plain.message, plain.needsSettings);
      });

    return { stop: stopNative };
  }

  if (
    typeof window === 'undefined' ||
    !window.isSecureContext ||
    typeof navigator === 'undefined' ||
    !navigator.mediaDevices?.getUserMedia
  ) {
    onError(
      'In a browser the camera works only on a secure (https) address. Type the barcode below, or use the Android app.',
    );
    return { stop: async () => {} };
  }

  let scanner: Html5Qrcode | null = null;
  let stopped = false;
  let running = false;

  const safeStop = async () => {
    if (stopped) return;
    stopped = true;
    const activeScanner = scanner;
    if (!activeScanner) return;

    let shouldStop = running;
    try {
      const state = activeScanner.getState();
      shouldStop =
        shouldStop ||
        state === Html5QrcodeScannerState.SCANNING ||
        state === Html5QrcodeScannerState.PAUSED;
    } catch {
      // ignore state query errors
    }

    if (shouldStop) {
      try {
        await activeScanner.stop();
      } catch {
        // ignore if already stopped
      }
    }
    running = false;

    try {
      activeScanner.clear();
    } catch {
      // ignore cleanup errors
    }
  };

  try {
    if (typeof document === 'undefined' || !document.getElementById(elementId)) {
      throw new Error('Scanner viewport element is not ready.');
    }

    try {
      scanner = new Html5Qrcode(elementId);
    } catch {
      scanner = new Html5Qrcode(elementId, {
        verbose: false,
        useBarCodeDetectorIfSupported: false,
      });
    }

    const scanConfig: Html5QrcodeCameraScanConfig = {
      fps: 10,
      qrbox: getResponsiveQrbox,
    };

    const onDecodeSuccess = (decodedText: string) => {
      const clean = decodedText.trim();
      if (clean) {
        void safeStop().then(() => onDetected(clean));
      }
    };

    const onDecodeMiss = () => {
      // Ignore frame-level decode misses while camera is scanning
    };

    try {
      await scanner.start(
        { facingMode: 'environment' },
        scanConfig,
        onDecodeSuccess,
        onDecodeMiss,
      );
    } catch (primaryErr) {
      if (!isCameraFallbackError(primaryErr)) {
        throw primaryErr;
      }
      const cameras = await Html5Qrcode.getCameras();
      if (cameras.length === 0) {
        throw new Error('No camera devices found in this browser.');
      }
      const preferred =
        cameras.find((cam) => /back|rear|environment/i.test(cam.label)) ?? cameras[0];
      await scanner.start(preferred.id, scanConfig, onDecodeSuccess, onDecodeMiss);
    }

    if (stopped) {
      running = true;
      await safeStop();
    } else {
      running = true;
    }
  } catch (err) {
    await safeStop();
    // The browser asks for the camera itself: there is no app settings page to open here.
    onError(cameraError(err).message);
  }

  return { stop: safeStop };
}
