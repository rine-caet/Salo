<script lang="ts">
  import { onDestroy } from 'svelte';
  import {
    isNativeTauriScanner,
    openScannerAppSettings,
    startBarcodeScan,
    type ActiveScannerHandle,
  } from '../lib/scanner';
  import ModalSheet from './ModalSheet.svelte';

  let {
    open,
    onClose,
    onDetected,
  }: {
    open: boolean;
    onClose: () => void;
    onDetected: (barcode: string) => void;
  } = $props();

  let manualCode = $state('');
  let scannerErr = $state<string | null>(null);
  let needsSettings = $state(false);
  let nativeActive = $state(false);
  let manualOnly = $state(false);
  let handle: ActiveScannerHandle | null = null;
  let scanSession = 0;

  async function stopActiveHandle() {
    scanSession += 1;
    nativeActive = false;
    if (handle) {
      const active = handle;
      handle = null;
      await active.stop();
    }
  }

  async function launchCamera() {
    await stopActiveHandle();
    const mySession = scanSession;
    manualOnly = false;
    scannerErr = null;
    needsSettings = false;

    const newHandle = await startBarcodeScan(
      'salo-barcode-reader',
      (code) => {
        if (scanSession !== mySession) return;
        nativeActive = false;
        handle = null;
        onDetected(code);
        onClose();
      },
      (msg, requireSettings = false) => {
        if (scanSession !== mySession) return;
        nativeActive = false;
        scannerErr = msg;
        needsSettings = requireSettings;
      },
      (isActive) => {
        if (scanSession === mySession) {
          nativeActive = isActive;
        }
      },
    );

    if (scanSession === mySession) {
      handle = newHandle;
    } else {
      await newHandle.stop();
    }
  }

  $effect(() => {
    if (open) {
      manualOnly = false;
      const timer = setTimeout(() => {
        void launchCamera();
      }, 80);

      return () => {
        clearTimeout(timer);
        void stopActiveHandle();
      };
    } else {
      void stopActiveHandle();
    }
  });

  onDestroy(() => {
    void stopActiveHandle();
  });

  async function switchToManual() {
    manualOnly = true;
    await stopActiveHandle();
  }

  async function handleClose() {
    await stopActiveHandle();
    onClose();
  }

  function submitManual(e: Event) {
    e.preventDefault();
    const clean = manualCode.trim();
    if (!clean) return;
    void stopActiveHandle();
    onDetected(clean);
    manualCode = '';
    onClose();
  }
</script>

{#if open && nativeActive}
  <div
    class="salo-native-viewfinder fixed inset-0 z-[60] flex flex-col justify-between bg-transparent px-5 pt-[calc(env(safe-area-inset-top,0px)+14px)] pb-[calc(env(safe-area-inset-bottom,0px)+18px)]"
    role="dialog"
    aria-modal="true"
  >
    <div class="flex items-center justify-between gap-3">
      <div class="rounded-full bg-black/65 px-3.5 py-1.5 text-xs font-semibold text-white backdrop-blur-xs">
        Align food barcode inside box
      </div>
      <button
        type="button"
        onclick={() => void handleClose()}
        class="grid h-9 w-9 place-items-center rounded-full bg-black/65 text-lg font-bold text-white backdrop-blur-xs"
        aria-label="Close scanner"
      >
        &times;
      </button>
    </div>

    <div class="flex flex-1 items-center justify-center">
      <div
        class="relative h-44 w-72 rounded-2xl border-2 border-white/85"
        style="box-shadow: 0 0 0 9999px rgba(0, 0, 0, 0.36);"
      >
        <div class="absolute inset-x-4 top-1/2 h-0.5 -translate-y-1/2 bg-[var(--accent)] opacity-80"></div>
      </div>
    </div>

    <div class="mx-auto flex w-full max-w-[360px] gap-2.5">
      <button
        type="button"
        onclick={() => void switchToManual()}
        class="flex-1 rounded-xl border border-white/25 bg-black/70 px-4 py-3 text-sm font-semibold text-white backdrop-blur-xs"
      >
        Type Manually
      </button>
      <button
        type="button"
        onclick={() => void handleClose()}
        class="rounded-xl bg-[var(--accent)] px-5 py-3 text-sm font-bold text-[var(--on-accent)]"
      >
        Cancel
      </button>
    </div>
  </div>
{/if}

<ModalSheet open={open && !nativeActive} title="Scan Barcode" onClose={() => void handleClose()}>
  <div class="space-y-3">
    {#if !isNativeTauriScanner() && !manualOnly}
      <div
        id="salo-barcode-reader"
        class="min-h-[210px] overflow-hidden rounded-2xl border border-[var(--border)] bg-black/60"
      ></div>
    {:else}
      <div id="salo-barcode-reader" class="hidden"></div>
    {/if}

    {#if scannerErr}
      <div class="space-y-2 rounded-xl bg-[var(--amber-soft)] px-3 py-2.5 text-xs text-[var(--amber)]">
        <div>{scannerErr}</div>
        <div class="flex flex-wrap gap-2">
          <button
            type="button"
            onclick={() => void launchCamera()}
            class="min-h-[44px] rounded-lg border border-[var(--amber)]/40 bg-[var(--bg-card)] px-3 py-1 text-xs font-semibold text-[var(--text)]"
          >
            Try again
          </button>
          {#if needsSettings}
            <button
              type="button"
              onclick={() => void openScannerAppSettings()}
              class="min-h-[44px] rounded-lg bg-[var(--accent)] px-3 py-1 text-xs font-semibold text-[var(--on-accent)]"
            >
              Open settings
            </button>
          {/if}
        </div>
      </div>
    {:else if manualOnly || isNativeTauriScanner()}
      <div class="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--bg-card-2)] px-3 py-2.5 text-xs text-[var(--text-muted)]">
        <span>{manualOnly ? 'Camera paused for manual entry.' : 'Starting camera scanner...'}</span>
        <button
          type="button"
          onclick={() => void launchCamera()}
          class="font-semibold text-[var(--accent)]"
        >
          Open Camera
        </button>
      </div>
    {/if}

    <form onsubmit={submitManual} class="flex gap-2">
      <input
        class="salo-input min-w-0 flex-1"
        bind:value={manualCode}
        placeholder="Or type barcode number..."
        inputmode="numeric"
      />
      <button type="submit" class="salo-btn-secondary shrink-0">Lookup</button>
    </form>
  </div>
</ModalSheet>
