<script lang="ts">
  import { api, getServerUrl, setServerUrl } from '../lib/api';
  import { salo } from '../lib/state.svelte';

  let mode = $state<'login' | 'register'>(salo.hasUsers ? 'login' : 'register');
  let username = $state('');
  let password = $state('');
  let inviteCode = $state('');
  let serverUrl = $state(getServerUrl());
  let showServerConfig = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function submit(e: Event) {
    e.preventDefault();
    error = null;
    busy = true;
    try {
      setServerUrl(serverUrl);
      if (mode === 'register') {
        await api.register(username.trim(), password, salo.hasUsers ? inviteCode.trim() : undefined);
        salo.hasUsers = true;
      } else {
        await api.login(username.trim(), password);
      }
      await salo.loadAfterAuth();
    } catch (err) {
      error = err instanceof Error ? err.message : 'Unable to connect to server';
    } finally {
      busy = false;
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
    <h1 class="text-2xl font-extrabold tracking-tight">Salo</h1>
    <p class="mt-1 text-sm text-[var(--text-muted)]">
      {salo.hasUsers ? 'Sign in to your private diary' : 'Create your first admin account'}
    </p>
  </div>

  <form onsubmit={submit} class="salo-card space-y-3">
    {#if error}
      <div
        class="rounded-xl border border-rose-500/30 bg-[var(--rose-soft)] px-3 py-2 text-xs font-semibold text-[var(--rose)]"
      >
        {error}
      </div>
    {/if}

    <div>
      <label class="mb-1 block text-xs text-[var(--text-muted)]" for="auth-user">Username</label>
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

    <div>
      <label class="mb-1 block text-xs text-[var(--text-muted)]" for="auth-pass">Password</label>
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

    {#if mode === 'register' && salo.hasUsers}
      <div>
        <label class="mb-1 block text-xs text-[var(--text-muted)]" for="auth-invite">
          Invite Code
        </label>
        <input
          id="auth-invite"
          class="salo-input uppercase"
          bind:value={inviteCode}
          required
          placeholder="SALO-XXXX-XXXX"
        />
      </div>
    {/if}

    <button type="submit" class="salo-btn-primary mt-1 w-full" disabled={busy}>
      {busy
        ? 'Connecting...'
        : mode === 'register'
          ? salo.hasUsers
            ? 'Join Server'
            : 'Create Admin Account'
          : 'Sign In'}
    </button>
  </form>

  {#if salo.hasUsers}
    <button
      type="button"
      onclick={() => {
        mode = mode === 'login' ? 'register' : 'login';
        error = null;
      }}
      class="mt-2 text-center text-xs font-semibold text-[var(--accent)]"
    >
      {mode === 'login' ? 'Have an invite code? Create account' : 'Already have an account? Sign in'}
    </button>
  {/if}

  <div class="mt-6 text-center">
    {#if getServerUrl()}
      <div class="inline-flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--bg-card)] px-3 py-1 text-xs">
        <span class="truncate max-w-[210px] text-[var(--text-muted)]">{getServerUrl()}</span>
        <button
          type="button"
          onclick={() => (salo.needsServerSetup = true)}
          class="font-semibold text-[var(--accent)]"
        >
          Change
        </button>
      </div>
    {:else}
      <button
        type="button"
        onclick={() => (showServerConfig = !showServerConfig)}
        class="text-xs text-[var(--text-dim)]"
      >
        {showServerConfig ? 'Hide server address' : 'Server connection settings'}
      </button>
      {#if showServerConfig}
        <div class="salo-card mt-2 text-left">
          <label class="mb-1 block text-xs text-[var(--text-muted)]" for="auth-server-url">
            Server URL (leave blank if opened directly from your server)
          </label>
          <input
            id="auth-server-url"
            class="salo-input"
            bind:value={serverUrl}
            placeholder="https://my-server.tailnet.ts.net"
          />
        </div>
      {/if}
    {/if}
  </div>
</div>
