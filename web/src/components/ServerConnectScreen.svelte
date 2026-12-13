<script lang="ts">
  import { getServerUrl } from '../lib/api';
  import { salo } from '../lib/state.svelte';

  let urlInput = $state(getServerUrl());
  let testing = $state(false);
  let error = $state<string | null>(null);

  async function submit(e: Event) {
    e.preventDefault();
    error = null;
    testing = true;
    try {
      await salo.connectServer(urlInput);
    } catch (err) {
      error =
        err instanceof Error
          ? `${err.message}. Check that salo-server is running with SALO_HOST=0.0.0.0 and firewall allows port 8080.`
          : 'Could not reach Salo server';
    } finally {
      testing = false;
    }
  }
</script>

<div class="flex flex-1 flex-col justify-center px-5 py-8">
  <div class="mb-7 text-center">
    <div
      class="mx-auto mb-3 grid h-14 w-14 place-items-center rounded-2xl text-2xl font-extrabold text-white"
      style="background: linear-gradient(135deg, var(--accent), var(--green));"
    >
      S
    </div>
    <h1 class="text-2xl font-extrabold tracking-tight">Connect to Your Salo Server</h1>
    <p class="mt-1 text-xs text-[var(--text-muted)]">
      Enter your laptop or home server address to sync your private diary.
    </p>
  </div>

  <form onsubmit={submit} class="salo-card space-y-3">
    {#if error}
      <div
        class="rounded-xl border border-rose-500/30 bg-[var(--rose-soft)] px-3 py-2 text-xs text-[var(--rose)]"
      >
        {error}
      </div>
    {/if}

    <div>
      <label class="mb-1 block text-xs text-[var(--text-muted)]" for="connect-srv-url">
        Server Address
      </label>
      <input
        id="connect-srv-url"
        class="salo-input"
        bind:value={urlInput}
        placeholder="192.168.1.42:8080 or https://salo.ts.net"
        autocapitalize="off"
        autocorrect="off"
        required
      />
    </div>

    <div class="rounded-xl bg-[var(--bg-card-2)] p-3 text-[11.5px] leading-relaxed text-[var(--text-muted)]">
      <div><strong>Same Wi-Fi:</strong> <span class="font-mono">http://&lt;PC-IP&gt;:8080</span></div>
      <div><strong>Tailscale / Tunnel:</strong> <span class="font-mono">https://&lt;host&gt;.ts.net</span></div>
    </div>

    <button type="submit" class="salo-btn-primary w-full" disabled={testing}>
      {testing ? 'Testing Connection...' : 'Connect'}
    </button>
  </form>
</div>
