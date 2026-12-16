<script lang="ts">
  // Blocking screen for a server below the API level this app needs (spec section 16).
  import { getServerUrl, isNativeApp } from '../lib/api';
  import { SERVER_TOO_OLD_MESSAGE } from '../lib/serverVersion';
  import { salo } from '../lib/state.svelte';

  // The native app always has a server address to change. The web app has one only when it was
  // set by hand (Settings or sign-in); otherwise it talks to the server that served the page.
  const canChangeServer = isNativeApp() || getServerUrl() !== '';
  let checking = $state(false);

  async function retry() {
    checking = true;
    try {
      if (await salo.recheckServer()) return;
      salo.toast(salo.online ? 'The server still needs an update' : 'Can’t reach the server');
    } finally {
      checking = false;
    }
  }
</script>

<div class="entry">
  <div class="inner">
    <h1>{SERVER_TOO_OLD_MESSAGE}</h1>
    <p class="version tabular">Server version {salo.serverVersion ?? 'unknown'}</p>

    <div class="actions">
      <button type="button" class="salo-btn-primary wide" disabled={checking} onclick={retry}>
        {checking ? 'Checking…' : 'Retry'}
      </button>
      {#if canChangeServer}
        <button
          type="button"
          class="salo-btn-secondary wide"
          onclick={() => (salo.needsServerSetup = true)}
        >
          Change server
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  /* Its own scroller: margin auto centres the column and never cuts off its top. */
  .entry {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 24px 16px;
  }

  .inner {
    width: 100%;
    max-width: 400px;
    margin: auto;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 700;
    line-height: 1.3;
    color: var(--cream);
  }

  .version {
    margin: 8px 0 24px;
    font-size: 14px;
    font-weight: 600;
    color: var(--muted);
  }

  .actions {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .wide {
    width: 100%;
    min-height: 44px;
  }
</style>
