<script lang="ts">
  import { salo } from '../lib/state.svelte';
  import { flushWaiting } from '../lib/stores/undo';
  import AdminSection from './settings/AdminSection.svelte';
  import AppearanceSection from './settings/AppearanceSection.svelte';
  import BodySection from './settings/BodySection.svelte';
  import RemindersSection from './settings/RemindersSection.svelte';
  import ServerSection from './settings/ServerSection.svelte';
  import SettingRow from './settings/SettingRow.svelte';
  import Switch from './settings/Switch.svelte';
  import TargetsSection from './settings/TargetsSection.svelte';
  import SectionHeading from './ui/SectionHeading.svelte';

  // Every control saves when it changes; the page has no save button and no sage button.

  function toggleNutritionOnly() {
    const next = !salo.nutritionOnly;
    salo.updateHeroSettingsLocal({ nutrition_only_mode: next });
    salo.toast(next ? 'Nutrition-only mode enabled' : 'Plan and Hero are back');
  }

  // Changes still waiting when Sign out was tapped (offline, say): the next tap discards them.
  let unsynced = $state(0);
  let signingOut = $state(false);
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
  <AppearanceSection />
  <TargetsSection />
  <BodySection />

  <section>
    <SectionHeading title="Hero" />
    <SettingRow label="Nutrition-only mode" hint="Hides Plan and Hero">
      <Switch
        on={salo.nutritionOnly}
        label="Nutrition-only mode"
        disabled={!salo.heroProfile}
        onToggle={toggleNutritionOnly}
      />
    </SettingRow>
    {#if !salo.nutritionOnly}
      <SettingRow label="HP damage from negative habits" hint="Scoring a negative habit costs 5 HP">
        <Switch
          on={salo.heroProfile?.enable_hp_penalty ?? false}
          label="HP damage from negative habits"
          disabled={!salo.heroProfile}
          onToggle={toggleHpPenalty}
        />
      </SettingRow>
    {/if}
  </section>

  <!-- Deadline reminders are for quests, which nutrition-only mode hides (as before). -->
  {#if !salo.nutritionOnly}
    <RemindersSection />
  {/if}

  <ServerSection />

  {#if salo.user?.is_admin}
    <AdminSection />
  {/if}

  <section>
    <SectionHeading title="Account" />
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
  </section>
</div>

<style>
  .settings {
    display: flex;
    flex-direction: column;
    gap: 28px;
    max-width: 640px;
    margin: 0 auto;
  }

  .act {
    white-space: nowrap;
  }
</style>
