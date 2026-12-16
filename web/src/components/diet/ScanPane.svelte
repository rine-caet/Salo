<script lang="ts">
  // The logger's Scan mode. The camera is the existing BarcodeScannerModal, mounted by the
  // logger beside its sheet; a detected code comes back through `lookup`.
  import { ApiError } from '../../lib/api';
  import { pantry, readFailure } from '../../lib/stores/pantry.svelte';
  import { salo } from '../../lib/state.svelte';
  import type { FoodDto } from '../../lib/types';
  import Icon from '../ui/Icon.svelte';

  let {
    onScan,
    onPick,
    onQuickAdd,
    onNewFood,
  }: {
    onScan: () => void;
    onPick: (food: FoodDto) => void;
    onQuickAdd: () => void;
    /** `barcode` is set only when the server said it has no such product. */
    onNewFood: (barcode: string | null) => void;
  } = $props();

  let looking = $state(false);
  /** The last code nothing was found for. */
  let missing = $state<string | null>(null);
  /**
   * Whether the server answered 404 for it. Only then does the new item take the barcode: after a
   * network failure the server may hold the product already, and barcodes are unique.
   */
  let notFound = $state(false);

  /** Server lookup, then this device's cache; nothing found offers Quick add or a new item. */
  export async function lookup(code: string) {
    const clean = code.trim();
    if (!clean || looking) return;
    looking = true;
    missing = null;
    notFound = false;
    // An answer that lands after sign-out or an account switch is dropped.
    const live = salo.captureSession();
    try {
      const found = await pantry.lookupBarcode(clean);
      if (live()) onPick(found);
    } catch (err) {
      const cached = await pantry.cachedBarcode(clean);
      if (!live()) return;
      if (cached) {
        onPick(cached);
        return;
      }
      missing = clean;
      notFound = err instanceof ApiError && err.status === 404;
      // A 404 is the muted line below; anything else is worth a toast.
      if (!notFound) salo.toast(readFailure(err, 'Barcode lookup'));
    } finally {
      looking = false;
    }
  }
</script>

<div class="pane">
  <div class="intro">
    <span class="badge"><Icon name="scan" size={26} /></span>
    <p>Scan a product's barcode to find it and its nutrition.</p>
  </div>

  {#if looking}
    <p class="muted">Searching…</p>
  {:else if missing}
    <p class="muted">No product for <span class="tabular">{missing}</span></p>
    <div class="choices">
      <button type="button" class="salo-btn-secondary pill" onclick={onQuickAdd}>Quick add</button>
      <button
        type="button"
        class="salo-btn-secondary pill"
        onclick={() => onNewFood(notFound ? missing : null)}
      >
        New pantry item
      </button>
    </div>
  {/if}

  <button type="button" class="salo-btn-primary scan" disabled={looking} onclick={onScan}>
    <Icon name="scan" size={18} />
    Scan barcode
  </button>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .intro {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 4px 2px;
  }

  .badge {
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 999px;
    background: var(--well);
    color: var(--muted);
  }

  .intro p {
    margin: 0;
    font-size: 14px;
    color: var(--muted);
  }

  .muted {
    margin: 0;
    font-size: 14px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: -4px;
  }

  .pill {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    padding: 0 16px;
    white-space: nowrap;
  }

  .scan {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 100%;
    min-height: 44px;
  }
</style>
