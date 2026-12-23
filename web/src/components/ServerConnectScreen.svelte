<script lang="ts">
  import { getServerUrl } from '../lib/api';
  import { friendlyError, UNREACHABLE_MSG } from '../lib/errors';
  import { ServerTooOldError } from '../lib/serverVersion';
  import { salo } from '../lib/state.svelte';

  /** Back to the welcome page, when it led here. */
  let { onBack }: { onBack?: () => void } = $props();

  let urlInput = $state(getServerUrl());
  let testing = $state(false);
  let error = $state<string | null>(null);
  let errorNote = $state<string | null>(null);

  async function submit(e: Event) {
    e.preventDefault();
    error = null;
    errorNote = null;
    testing = true;
    try {
      await salo.connectServer(urlInput);
    } catch (err) {
      if (err instanceof ServerTooOldError) {
        error = err.message;
        errorNote = `Server version ${err.version}`;
      } else {
        error = friendlyError(err, 'Couldn’t connect to this address.');
        // For whoever runs the server; the household member passes it on.
        if (error === UNREACHABLE_MSG) {
          errorNote = 'Running the server yourself? Start it with SALO_HOST=0.0.0.0 and allow port 8080 in the firewall.';
        }
      }
    } finally {
      testing = false;
    }
  }
</script>

<div class="entry">
  <div class="inner">
    {#if onBack}
      <button type="button" class="text-btn back" onclick={onBack}>Back</button>
    {/if}
    <header class="head">
      <h1>Your household's Salo address</h1>
      <p class="sub">Ask the person who set it up.</p>
    </header>

    <form onsubmit={submit} class="salo-card form">
      {#if error}
        <div class="error" role="alert">
          {error}
          {#if errorNote}<span class="error-note tabular">{errorNote}</span>{/if}
        </div>
      {/if}

      <div class="field">
        <label class="salo-label" for="connect-srv-url">Server address</label>
        <input
          id="connect-srv-url"
          class="salo-input"
          bind:value={urlInput}
          placeholder="192.168.1.42:8080 or https://salo.ts.net"
          autocapitalize="off"
          autocorrect="off"
          required
        />
        <ul class="hints">
          <li><span class="hint-name">Same Wi-Fi:</span> http://&lt;PC-IP&gt;:8080</li>
          <li><span class="hint-name">Tailscale or tunnel:</span> https://&lt;host&gt;.ts.net</li>
        </ul>
      </div>

      <button type="submit" class="salo-btn-primary submit" disabled={testing}>
        {testing ? 'Testing connection…' : 'Connect'}
      </button>
    </form>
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
  }

  .head {
    margin-bottom: 20px;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-size: 22px;
    font-weight: 700;
    line-height: 1.3;
    color: var(--cream);
  }

  .sub {
    margin: 6px 0 0;
    font-size: 14px;
    line-height: 1.4;
    color: var(--muted);
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: 14px;
    margin-bottom: 0;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .hints {
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
    line-height: 1.5;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  .hint-name {
    font-weight: 700;
    color: var(--cream);
  }

  /* No fill: terra ink on a soft terra fill drops under 4.5:1 in Sandstone. */
  .error {
    padding: 10px 12px;
    border: 1px solid color-mix(in srgb, var(--terra) 45%, transparent);
    border-radius: var(--r-well);
    color: var(--terra-ink);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .error-note {
    display: block;
    margin-top: 4px;
    font-weight: 600;
    color: var(--muted);
  }

  .submit {
    width: 100%;
  }

  /* As AuthScreen's Back: a quiet text action with a 44px tall hit area. */
  .text-btn {
    min-height: 44px;
    margin: 0 0 4px -8px;
    padding: 0 8px;
    border: none;
    background: transparent;
    color: var(--sage-ink);
    font: inherit;
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
  }

  .text-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
    border-radius: 999px;
  }
</style>
