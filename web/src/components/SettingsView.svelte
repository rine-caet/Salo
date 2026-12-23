<script lang="ts">
  import { salo } from '../lib/state.svelte';
  import { flushWaiting } from '../lib/stores/undo';
  import AdminSection from './settings/AdminSection.svelte';
  import AppearanceSection from './settings/AppearanceSection.svelte';
  import PasswordSheet from './settings/PasswordSheet.svelte';
  import BodySection from './settings/BodySection.svelte';
  import RemindersSection from './settings/RemindersSection.svelte';
  import ServerSection from './settings/ServerSection.svelte';
  import SettingRow from './settings/SettingRow.svelte';
  import Switch from './settings/Switch.svelte';
  import TargetsSection from './settings/TargetsSection.svelte';
  import Icon from './ui/Icon.svelte';
  import SectionHeading from './ui/SectionHeading.svelte';

  // Every control saves when it changes; the page has no save button and no sage button.

  // Changes still waiting when Sign out was tapped (offline, say): the next tap discards them.
  let unsynced = $state(0);
  let signingOut = $state(false);
  let passwordOpen = $state(false);
  const confirming = $derived(unsynced > 0 && salo.queuedCount > 0);

  async function signOut() {
    if (signingOut) return;
    signingOut = true;
    try {
      // Deletes still in their Undo window queue now, so they go out with this account's token.
      flushWaiting();
      const res = await salo.signOut({ discardUnsynced: confirming });
      if (!res.signedOut) unsynced = res.unsynced;
    } finally {
      signingOut = false;
    }
  }

  function toggleHpPenalty() {
    if (!salo.heroProfile) return;
    const next = !salo.heroProfile.enable_hp_penalty;
    salo.updateHeroSettingsLocal({ enable_hp_penalty: next });
    salo.toast(next ? 'HP penalties enabled' : 'HP penalties paused');
  }
</script>

<div class="settings">
  {#if !salo.nutritionOnly}
    <button type="button" class="back" aria-label="Back to Profile" onclick={() => salo.setTab('hero')}>
      <Icon name="chevron-left" size={20} />
      <span>Settings</span>
    </button>
  {:else}
    <h1 class="title">Settings</h1>
  {/if}

  <AppearanceSection />
  <BodySection />
  <TargetsSection />

  {#if !salo.nutritionOnly}
    <section>
      <SectionHeading title="Game" />
      <div class="salo-card rows">
        <SettingRow label="HP damage from negative habits" hint="Scoring a negative habit costs 5 HP">
          <Switch
            on={salo.heroProfile?.enable_hp_penalty ?? false}
            label="HP damage from negative habits"
            disabled={!salo.heroProfile}
            onToggle={toggleHpPenalty}
          />
        </SettingRow>
      </div>
    </section>
  {/if}

  <!-- Deadline reminders are for quests, which nutrition-only mode hides (as before). -->
  {#if !salo.nutritionOnly}
    <RemindersSection />
  {/if}

  <ServerSection />

  <section>
    <SectionHeading title="Account" />
    <div class="salo-card rows">
      <SettingRow
        label={salo.user?.username ?? 'Signed in'}
        hint={confirming
          ? `${salo.queuedCount} change${salo.queuedCount === 1 ? '' : 's'} not synced; signing out discards ${salo.queuedCount === 1 ? 'it' : 'them'}`
          : salo.user?.is_admin
            ? 'Admin'
            : 'Signed in'}
      >
        <button type="button" class="salo-btn-secondary act" disabled={signingOut} onclick={signOut}>
          {confirming ? 'Sign out anyway' : 'Sign out'}
        </button>
      </SettingRow>
      <SettingRow
        label="Password"
        hint={salo.online ? 'Your other devices will need to sign in again within an hour' : 'Needs your Salo server: you’re offline'}
      >
        <button type="button" class="salo-btn-secondary act" disabled={!salo.online} onclick={() => (passwordOpen = true)}>
          Change
        </button>
      </SettingRow>
    </div>
  </section>

  <PasswordSheet open={passwordOpen} onClose={() => (passwordOpen = false)} />

  {#if salo.user?.is_admin}
    <AdminSection />
  {/if}
</div>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: var(--s-5);
    max-width: 640px;
    margin: 0 auto;
  }

  .settings :global(.rows) {
    padding: 0 var(--s-4);
  }

  .back {
    display: inline-flex;
    align-items: center;
    gap: var(--s-2);
    align-self: flex-start;
    min-width: 44px;
    min-height: 44px;
    padding: 0 var(--s-2) 0 0;
    border: 0;
    background: none;
    color: var(--cream);
    font-family: var(--font-display);
    font-size: var(--t-lg);
    font-weight: 700;
    cursor: pointer;
  }

  .title {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--t-lg);
    font-weight: 700;
  }

  .act {
    white-space: nowrap;
  }
</style>
