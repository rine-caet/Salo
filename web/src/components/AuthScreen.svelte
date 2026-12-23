<script lang="ts">
  import { api, getServerUrl, normalizeServerUrl, setServerUrl } from '../lib/api';
  import { untrack } from 'svelte';
  import { passwordProblem } from '../lib/account';
  import { friendlyError } from '../lib/errors';
  import { salo } from '../lib/state.svelte';

  let {
    initialMode,
    onBack,
    notice = null,
  }: {
    /** The welcome page's choice: Sign in opens login; Join and Set up open registration. */
    initialMode: 'login' | 'register';
    /** Back to the welcome page. */
    onBack: () => void;
    /** A note above the form (the session ended). */
    notice?: string | null;
  } = $props();

  // Each welcome choice mounts this screen afresh, so its first mode is all that is needed.
  let mode = $state<'login' | 'register'>(untrack(() => initialMode));
  // A server with no accounts has nobody to sign in: its first account is made here.
  $effect(() => {
    if (!salo.hasUsers) mode = 'register';
  });
  let username = $state('');
  let password = $state('');
  let passwordAgain = $state('');
  let inviteCode = $state('');
  let serverUrl = $state(getServerUrl());
  let showServerConfig = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function submit(e: Event) {
    e.preventDefault();
    error = null;
    if (mode === 'register') {
      const problem = passwordProblem(password, passwordAgain);
      if (problem) {
        error = problem;
        return;
      }
    }
    busy = true;
    try {
      const serverChanged = normalizeServerUrl(serverUrl) !== getServerUrl();
      setServerUrl(serverUrl);
      if (serverChanged) {
        // A new address gets the start-up version check; a too-old server swaps in the gate.
        await salo.checkHealth();
        if (salo.serverTooOld) return;
      }
      if (mode === 'register') {
        await api.register(username.trim(), password, salo.hasUsers ? inviteCode.trim() : undefined);
        salo.hasUsers = true;
      } else {
        await api.login(username.trim(), password);
      }
      await salo.loadAfterAuth();
    } catch (err) {
      error = friendlyError(
        err,
        mode === 'register' ? 'Couldn’t create the account. Check the fields and try again.' : 'Couldn’t sign in. Try again.',
      );
    } finally {
      busy = false;
    }
  }
</script>

<div class="entry">
  <div class="inner">
    <button type="button" class="text-btn back" onclick={onBack}>Back</button>
    <header class="head">
      <h1>{salo.hasUsers ? 'Salo' : 'Set up Salo'}</h1>
      <p class="sub">
        {!salo.hasUsers
          ? 'Create your first admin account'
          : mode === 'register'
            ? 'Join with your invite code'
            : 'Sign in to your private diary'}
      </p>
    </header>

    {#if notice}
      <p class="notice" role="status">{notice}</p>
    {/if}

    <form onsubmit={submit} class="salo-card form">
      {#if error}
        <div class="error" role="alert">{error}</div>
      {/if}

      {#if mode === 'register' && salo.hasUsers}
        <div class="field">
          <label class="salo-label" for="auth-invite">Invite code</label>
          <input
            id="auth-invite"
            class="salo-input code"
            bind:value={inviteCode}
            required
            placeholder="SALO-XXXX-XXXX"
          />
        </div>
      {/if}
      <div class="field">
        <label class="salo-label" for="auth-user">Username</label>
        <input
          id="auth-user"
          class="salo-input"
          bind:value={username}
          autocomplete="username"
          required
          minlength={3}
          placeholder="e.g. rine"
        />
      </div>

      <div class="field">
        <label class="salo-label" for="auth-pass">Password</label>
        <input
          id="auth-pass"
          type="password"
          class="salo-input"
          bind:value={password}
          autocomplete={mode === 'login' ? 'current-password' : 'new-password'}
          required
          minlength={8}
          placeholder="At least 8 characters"
        />
      </div>

      {#if mode === 'register'}
        <div class="field">
          <label class="salo-label" for="auth-pass-again">Password again</label>
          <input
            id="auth-pass-again"
            type="password"
            class="salo-input"
            bind:value={passwordAgain}
            autocomplete="new-password"
            required
            placeholder="The same password"
          />
        </div>
      {/if}

      <button type="submit" class="salo-btn-primary submit" disabled={busy}>
        {busy
          ? 'Connecting…'
          : mode === 'register'
            ? salo.hasUsers
              ? 'Join server'
              : 'Create admin account'
            : 'Sign in'}
      </button>
    </form>

    {#if salo.hasUsers}
      <button
        type="button"
        class="text-btn switch"
        onclick={() => {
          mode = mode === 'login' ? 'register' : 'login';
          error = null;
        }}
      >
        {mode === 'login' ? 'Have an invite code? Create account' : 'Already have an account? Sign in'}
      </button>
    {/if}

    <div class="server">
      {#if getServerUrl()}
        <div class="server-pill">
          <span class="server-url">{getServerUrl()}</span>
          <button type="button" class="text-btn" onclick={() => (salo.needsServerSetup = true)}>
            Change
          </button>
        </div>
      {:else}
        <button
          type="button"
          class="text-btn quiet"
          onclick={() => (showServerConfig = !showServerConfig)}
        >
          {showServerConfig ? 'Hide server address' : 'Server connection settings'}
        </button>
        {#if showServerConfig}
          <div class="field server-field">
            <label class="salo-label" for="auth-server-url">Server URL</label>
            <input
              id="auth-server-url"
              class="salo-input"
              bind:value={serverUrl}
              placeholder="https://my-server.tailnet.ts.net"
            />
            <p class="note">Leave blank if you opened Salo from your server.</p>
          </div>
        {/if}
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
  }

  .head {
    margin-bottom: 20px;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-size: 26px;
    font-weight: 700;
    line-height: 1.25;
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

  .code {
    text-transform: uppercase;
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

  .submit {
    width: 100%;
  }

  .notice {
    margin: 0 0 14px;
    padding: 10px 12px;
    border: 1px solid var(--hair-strong);
    border-radius: var(--r-well);
    color: var(--cream);
    font-size: 13.5px;
    line-height: 1.45;
  }

  /* Quiet text actions: ink shade, 44px tall hit area. */
  .text-btn {
    flex-shrink: 0;
    min-height: 44px;
    padding: 0 8px;
    border: none;
    background: transparent;
    color: var(--sage-ink);
    font: inherit;
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .text-btn:active {
    transform: scale(0.97);
  }

  .text-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
    border-radius: 999px;
  }

  .text-btn.quiet {
    color: var(--muted);
  }

  .switch {
    display: block;
    margin: 8px auto 0;
  }

  .back {
    margin: 0 0 4px -8px;
  }

  .server {
    margin-top: 16px;
    text-align: center;
  }

  .server-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 100%;
    padding-left: 14px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    font-size: 13px;
  }

  .server-url {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
  }

  .server-field {
    margin-top: 8px;
    text-align: left;
  }

  .note {
    margin: 0;
    font-size: 13px;
    line-height: 1.4;
    color: var(--muted);
  }
</style>
