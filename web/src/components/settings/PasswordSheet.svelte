<script lang="ts">
  // Settings › Account › Password: the current password, then the new one twice. Needs the
  // server; other devices are signed out once it changes.
  import { untrack } from 'svelte';
  import { api } from '../../lib/api';
  import { passwordProblem } from '../../lib/account';
  import { friendlyError } from '../../lib/errors';
  import { salo } from '../../lib/state.svelte';
  import ModalSheet from '../ModalSheet.svelte';

  let { open, onClose }: { open: boolean; onClose: () => void } = $props();

  const uid = $props.id();
  let current = $state('');
  let next = $state('');
  let again = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);

  // Each opening starts empty.
  $effect(() => {
    if (!open) return;
    untrack(() => {
      current = '';
      next = '';
      again = '';
      error = null;
      busy = false;
    });
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    error = null;
    if (!current) {
      error = 'Enter your current password.';
      return;
    }
    const problem = passwordProblem(next, again);
    if (problem) {
      error = problem;
      return;
    }
    busy = true;
    try {
      await api.changePassword(current, next);
      onClose();
      salo.toast('Password changed. Your other devices will ask you to sign in again within an hour.');
    } catch (err) {
      error = friendlyError(err, 'Couldn’t change the password. Try again.');
    } finally {
      busy = false;
    }
  }
</script>

<ModalSheet {open} title="Change password" {onClose}>
  <form class="form" onsubmit={submit} novalidate>
    {#if !salo.online}
      <p class="note">This needs your Salo server, and this device is offline right now.</p>
    {/if}
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    <div class="field">
      <label class="salo-label" for="{uid}-current">Current password</label>
      <input
        id="{uid}-current"
        type="password"
        class="salo-input"
        bind:value={current}
        autocomplete="current-password"
      />
    </div>
    <div class="field">
      <label class="salo-label" for="{uid}-new">New password</label>
      <input
        id="{uid}-new"
        type="password"
        class="salo-input"
        bind:value={next}
        autocomplete="new-password"
        placeholder="At least 8 characters"
      />
    </div>
    <div class="field">
      <label class="salo-label" for="{uid}-again">New password again</label>
      <input
        id="{uid}-again"
        type="password"
        class="salo-input"
        bind:value={again}
        autocomplete="new-password"
      />
    </div>
    <button type="submit" class="salo-btn-primary save" disabled={busy}>
      {busy ? 'Changing…' : 'Change password'}
    </button>
  </form>
</ModalSheet>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .note {
    margin: 0;
    font-size: 13px;
    line-height: 1.4;
    color: var(--muted);
  }

  /* No fill: terra ink on a soft terra fill drops under 4.5:1 in Sandstone. */
  .error {
    margin: 0;
    padding: 10px 12px;
    border: 1px solid color-mix(in srgb, var(--terra) 45%, transparent);
    border-radius: var(--r-well);
    color: var(--terra-ink);
    font-size: 13px;
    font-weight: 600;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .save {
    width: 100%;
  }
</style>
