<script lang="ts">
  import { api, ApiError, getServerUrl, isNativeApp, setServerUrl } from '../../lib/api';
  import { salo } from '../../lib/state.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import SettingRow from './SettingRow.svelte';

  const native = isNativeApp();
  let serverUrlDraft = $state(getServerUrl());

  const serverLabel = $derived(
    salo.serverVersion === null
      ? 'Unknown'
      : `${salo.serverVersion} · API ${salo.serverApiLevel ?? '—'}`,
  );

  function saveServerUrl() {
    const url = serverUrlDraft.trim();
    // The native app has no page address to fall back on.
    if (native && !url) {
      salo.toast('Enter a server address');
      return;
    }
    setServerUrl(url);
    serverUrlDraft = getServerUrl();
    salo.toast('Saved server URL');
    void salo.checkHealth();
  }

  async function syncNow() {
    const hadQueued = salo.queuedCount > 0;
    await salo.syncNow();
    if (!salo.online) salo.toast('Syncing needs your Salo server, and it can’t be reached');
    else if (!hadQueued) salo.toast('Everything is synced');
  }

  async function exportData(format: 'json' | 'csv') {
    try {
      await api.downloadExport(format);
    } catch (err) {
      salo.toast(err instanceof ApiError ? 'Export failed. Try again.' : 'Export needs your Salo server, and it can’t be reached');
    }
  }
</script>

<section>
  <SectionHeading title="Server & sync" />

  <div class="salo-card rows">
  <SettingRow label="Server URL" forId="srv-url" stack>
    <div class="field">
      <div class="inline">
        <input
          id="srv-url"
          class="salo-input"
          bind:value={serverUrlDraft}
          placeholder="https://my-server.tailnet.ts.net"
          autocomplete="url"
        />
        <button type="button" class="salo-btn-secondary act" onclick={saveServerUrl}>Save</button>
      </div>
      <p class="note">
        A LAN or Tailscale address{native ? '' : '. Leave blank to use this page’s address'}.
      </p>
    </div>
  </SettingRow>

  <SettingRow label="Connection">
    <span class="value" class:ok={salo.online} class:off={!salo.online}>
      {salo.online ? 'Connected' : 'Offline'}
    </span>
  </SettingRow>

  <SettingRow label="Server" hint="Version and API level">
    <span class="value tabular" class:off={salo.serverVersion === null}>{serverLabel}</span>
  </SettingRow>

  <SettingRow label="Pending changes" hint="Saved here, waiting for the server">
    <span class="value tabular">{salo.queuedCount}</span>
    <button type="button" class="salo-btn-secondary act" disabled={salo.syncing} onclick={syncNow}>
      {salo.syncing ? 'Syncing…' : 'Sync now'}
    </button>
  </SettingRow>

  {#if salo.syncRejectedCount > 0}
    <SettingRow label="Couldn’t sync" hint="Changes the server refused, kept on this device">
      <span class="value tabular">{salo.syncRejectedCount}</span>
      <button type="button" class="salo-btn-secondary act" onclick={() => void salo.clearSyncRejected()}>
        Clear
      </button>
    </SettingRow>
  {/if}

  <SettingRow label="Export" hint="Everything as JSON, the diary as CSV">
    <button type="button" class="salo-btn-secondary act" onclick={() => exportData('json')}>JSON</button>
    <button type="button" class="salo-btn-secondary act" onclick={() => exportData('csv')}>CSV</button>
  </SettingRow>
  </div>
</section>

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
  }

  .inline {
    display: flex;
    gap: 8px;
  }

  .note {
    margin: 0;
    font-size: 13px;
    line-height: 1.4;
    color: var(--muted);
  }

  .act {
    flex-shrink: 0;
    min-width: 44px;
    white-space: nowrap;
  }

  .value {
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
    text-align: right;
    white-space: nowrap;
  }

  .ok {
    color: var(--sage-ink);
  }

  .off {
    color: var(--muted);
  }
</style>
