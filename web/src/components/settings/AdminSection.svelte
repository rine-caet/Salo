<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { salo } from '../../lib/state.svelte';
  import type { AdminSettingsDto, InviteDto } from '../../lib/types';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import SettingRow from './SettingRow.svelte';

  let invites = $state<InviteDto[]>([]);
  let adminSettings = $state<AdminSettingsDto | null>(null);
  let usdaKeyInput = $state('');

  onMount(async () => {
    try {
      const [inv, settings] = await Promise.all([api.listInvites(), api.getAdminSettings()]);
      invites = inv;
      adminSettings = settings;
    } catch {
      invites = [];
    }
  });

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
    <div class="invite">
      <div class="invite-text">
        <span class="code tabular">{inv.code}</span>
        <span class="note">{inv.used_by ? 'Used' : 'Unused'}</span>
      </div>
      {#if !inv.used_by}
        <button type="button" class="salo-btn-secondary act" onclick={() => copyCode(inv.code)}>Copy</button>
      {/if}
    </div>
  {/each}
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

  .code {
    overflow: hidden;
    text-overflow: ellipsis;
    font-size: 14px;
    font-weight: 800;
    color: var(--cream);
  }
</style>
