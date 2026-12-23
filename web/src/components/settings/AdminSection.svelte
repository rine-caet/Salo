<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { inviteStatus } from '../../lib/account';
  import { friendlyError } from '../../lib/errors';
  import { salo } from '../../lib/state.svelte';
  import type { AdminSettingsDto, AdminUserDto, InviteDto } from '../../lib/types';
  import ModalSheet from '../ModalSheet.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import SettingRow from './SettingRow.svelte';

  const NEEDS_SERVER = 'Needs your Salo server: you’re offline';

  let invites = $state<InviteDto[]>([]);
  let adminSettings = $state<AdminSettingsDto | null>(null);
  let usdaKeyInput = $state('');
  let members = $state<AdminUserDto[] | null>(null);
  let membersFailed = $state(false);
  // Read once per opening of Settings; an invite expires while the page is open only rarely.
  const now = Date.now();

  /** The member whose password is being reset, and the temporary one once the server made it. */
  let resetFor = $state<AdminUserDto | null>(null);
  let temporary = $state<string | null>(null);
  let resetting = $state(false);
  let resetError = $state<string | null>(null);

  onMount(async () => {
    void loadMembers();
    try {
      const [inv, settings] = await Promise.all([api.listInvites(), api.getAdminSettings()]);
      invites = inv;
      adminSettings = settings;
    } catch {
      invites = [];
    }
  });

  async function loadMembers() {
    try {
      members = await api.listUsers();
      membersFailed = false;
    } catch {
      membersFailed = true;
    }
  }

  function joined(iso: string): string {
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return '';
    return `Joined ${d.toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: 'numeric' })}`;
  }

  function askReset(m: AdminUserDto) {
    resetFor = m;
    temporary = null;
    resetError = null;
    resetting = false;
  }

  function closeReset() {
    resetFor = null;
    temporary = null;
  }

  async function reset() {
    if (!resetFor || resetting) return;
    resetting = true;
    resetError = null;
    try {
      temporary = (await api.resetUserPassword(resetFor.id)).temporary_password;
    } catch (err) {
      resetError = friendlyError(err, 'Couldn’t reset the password. Try again.');
    } finally {
      resetting = false;
    }
  }

  async function saveUsdaKey() {
    try {
      adminSettings = await api.putAdminSettings(usdaKeyInput.trim() || null);
      usdaKeyInput = '';
      salo.toast(adminSettings.has_custom_usda_key ? 'Saved USDA API key' : 'Cleared custom USDA key');
    } catch {
      salo.toast('Failed to update USDA key');
    }
  }

  async function createInvite() {
    try {
      const inv = await api.createInvite();
      invites = [inv, ...invites];
      salo.toast(`Invite code ${inv.code} created`);
    } catch {
      salo.toast('Unable to create invite code');
    }
  }

  function copyCode(code: string) {
    void navigator.clipboard?.writeText(code);
    salo.toast(`Copied ${code}`);
  }

  function copyTemporary() {
    if (!temporary) return;
    void navigator.clipboard?.writeText(temporary);
    salo.toast('Copied the temporary password');
  }
</script>

<section>
  <SectionHeading title="Admin" />

  <div class="salo-card rows">
  <SettingRow label="USDA API key" forId="admin-usda" stack>
    <div class="field">
      <p class="note">
        {adminSettings?.has_custom_usda_key
          ? `Active (${adminSettings.usda_key_preview})`
          : 'Using the built-in DEMO_KEY (30 requests an hour)'}
      </p>
      <div class="inline">
        <input
          id="admin-usda"
          class="salo-input"
          bind:value={usdaKeyInput}
          placeholder="Paste a free USDA key (blank clears)"
          autocomplete="off"
        />
        <button type="button" class="salo-btn-secondary act" onclick={saveUsdaKey}>Save</button>
      </div>
    </div>
  </SettingRow>

  <SettingRow label="Family invite codes" hint="Each code lets one person sign up">
    <button type="button" class="salo-btn-secondary act" onclick={createInvite}>Generate</button>
  </SettingRow>
  {#each invites as inv (inv.code)}
    {@const status = inviteStatus(inv, now)}
    <div class="invite">
      <div class="invite-text">
        <span class="code tabular" class:spent={!status.usable}>{inv.code}</span>
        <span class="note">{status.label}</span>
      </div>
      {#if status.usable}
        <button type="button" class="salo-btn-secondary act" onclick={() => copyCode(inv.code)}>Copy</button>
      {/if}
    </div>
  {/each}

  <SettingRow
    label="Members"
    hint={membersFailed
      ? salo.online
        ? 'Couldn’t load the members'
        : NEEDS_SERVER
      : 'Everyone with an account on this server'}
  >
    {#if membersFailed}
      <button type="button" class="salo-btn-secondary act" onclick={loadMembers}>Try again</button>
    {/if}
  </SettingRow>
  {#each members ?? [] as m (m.id)}
    <div class="invite">
      <div class="invite-text">
        <span class="member">{m.username}{m.id === salo.user?.id ? ' (you)' : ''}</span>
        <span class="note">{m.is_admin ? 'Admin · ' : ''}{joined(m.created_at)}</span>
      </div>
      {#if m.id !== salo.user?.id}
        <button type="button" class="salo-btn-secondary act" onclick={() => askReset(m)}>Reset password</button>
      {/if}
    </div>
  {/each}
  </div>
</section>

<ModalSheet open={resetFor !== null} title="Reset password" onClose={closeReset}>
  {#if resetFor}
    <div class="reset">
      {#if temporary}
        <p class="body">
          {resetFor.username}’s temporary password is below. Give it to them; they sign in with it
          and can pick their own in Settings.
        </p>
        <p class="temp tabular">{temporary}</p>
        <p class="note">Salo won’t show it again once you close this.</p>
        <button type="button" class="salo-btn-secondary wide" onclick={copyTemporary}>Copy</button>
        <button type="button" class="salo-btn-primary wide" onclick={closeReset}>Done</button>
      {:else}
        <p class="body">
          Salo makes a temporary password for {resetFor.username} and signs them out on every
          device within an hour. Changes their devices haven’t synced yet stay there until they sign
          in again.
        </p>
        {#if !salo.online}
          <p class="note">This needs your Salo server, and this device is offline right now.</p>
        {/if}
        {#if resetError}
          <p class="error" role="alert">{resetError}</p>
        {/if}
        <button type="button" class="salo-btn-primary wide" disabled={resetting} onclick={reset}>
          {resetting ? 'Resetting…' : 'Make a temporary password'}
        </button>
        <button type="button" class="salo-btn-secondary wide" onclick={closeReset}>Cancel</button>
      {/if}
    </div>
  {/if}
</ModalSheet>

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

  .invite {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 52px;
    padding: 8px 0;
    border-top: 1px solid var(--hair);
  }

  .invite-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .code,
  .member {
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 800;
    color: var(--cream);
  }

  .member {
    white-space: nowrap;
  }

  .code.spent {
    color: var(--muted);
    text-decoration: line-through;
  }

  .reset {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .body {
    margin: 0;
    font-size: 14px;
    line-height: 1.5;
    color: var(--cream);
  }

  .temp {
    margin: 0;
    padding: 12px;
    border: 1px solid var(--hair-strong);
    border-radius: var(--r-well);
    font-size: 20px;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-align: center;
    color: var(--cream);
    overflow-wrap: anywhere;
    user-select: all;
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
  }

  .wide {
    width: 100%;
  }
</style>
