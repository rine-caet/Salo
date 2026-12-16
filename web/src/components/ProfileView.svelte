<script lang="ts">
  import { api, getServerUrl, setServerUrl } from '../lib/api';
  import { sendLocalTestNotification } from '../lib/notifications';
  import { salo } from '../lib/state.svelte';
  import type {
    AdminSettingsDto,
    InviteDto,
    NotificationSettingsDto,
    ProfileDto,
  } from '../lib/types';
  import { formatWeight } from '../lib/units';
  import ModalSheet from './ModalSheet.svelte';
  import MilestoneRows from './weight/MilestoneRows.svelte';

  let goalModalOpen = $state(false);
  let serverModalOpen = $state(false);
  let remindersModalOpen = $state(false);
  let notifSettings = $state<NotificationSettingsDto | null>(null);
  let remEnabled = $state(true);
  let remLeadDays = $state(7);
  let remNotifyHour = $state(9);
  let remTags = $state<string[]>(['urgent', 'important']);
  let remNtfyUrl = $state('');
  let savingReminders = $state(false);
  let testingReminders = $state(false);
  let invites = $state<InviteDto[]>([]);
  let adminSettings = $state<AdminSettingsDto | null>(null);
  let usdaKeyInput = $state('');
  let serverUrlDraft = $state(getServerUrl());

  const imperial = $derived(salo.profile?.unit_system === 'imperial');
  const sandstone = $derived(salo.preferences.light_mode === 'sandstone');

  async function toggleUnits() {
    if (!salo.profile) return;
    const next: ProfileDto = {
      ...salo.profile,
      unit_system: imperial ? 'metric' : 'imperial',
    };
    try {
      const res = await api.putProfile(next);
      salo.profile = res.profile;
      salo.targets = res.targets;
    } catch {
      salo.toast('Updating preferences requires server connection');
    }
  }

  async function toggleExerciseBudget() {
    if (!salo.profile) return;
    const next: ProfileDto = {
      ...salo.profile,
      include_exercise_in_budget: !salo.profile.include_exercise_in_budget,
    };
    try {
      const res = await api.putProfile(next);
      salo.profile = res.profile;
      salo.targets = res.targets;
      await salo.loadDiary(salo.activeDate);
    } catch {
      salo.toast('Updating goal rules requires server connection');
    }
  }

  async function openServerModal() {
    serverUrlDraft = getServerUrl();
    serverModalOpen = true;
    if (salo.user?.is_admin) {
      try {
        const [inv, settings] = await Promise.all([
          api.listInvites(),
          api.getAdminSettings(),
        ]);
        invites = inv;
        adminSettings = settings;
      } catch {
        invites = [];
      }
    }
  }

  async function saveUsdaKey() {
    try {
      adminSettings = await api.putAdminSettings(usdaKeyInput.trim() || null);
      usdaKeyInput = '';
      salo.toast(
        adminSettings.has_custom_usda_key ? 'Saved USDA API key' : 'Cleared custom USDA key',
      );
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

  function toggleNutritionOnly() {
    const next = !(salo.heroProfile?.nutrition_only_mode ?? false);
    salo.updateHeroSettingsLocal({ nutrition_only_mode: next });
    if (next) {
      salo.toast('Nutrition-only mode enabled');
    } else {
      salo.toast('Quests & Calendar enabled');
    }
  }

  async function openRemindersModal() {
    remindersModalOpen = true;
    try {
      const [settings] = await Promise.all([
        api.getNotificationSettings(),
        salo.tags.length === 0 ? salo.loadTags() : Promise.resolve(),
        salo.loadUpcomingReminders(),
      ]);
      notifSettings = settings;
      remEnabled = settings.enabled;
      remLeadDays = settings.lead_days;
      remNotifyHour = settings.notify_hour;
      remTags = [...settings.remind_tags];
      remNtfyUrl = settings.ntfy_url ?? '';
    } catch {
      salo.toast('Unable to load reminder settings');
    }
  }

  function toggleRemindTag(tagName: string) {
    const clean = tagName.trim().toLowerCase();
    if (remTags.some((t) => t.toLowerCase() === clean)) {
      remTags = remTags.filter((t) => t.toLowerCase() !== clean);
    } else {
      remTags = [...remTags, clean];
    }
  }

  async function saveReminderSettings() {
    if (savingReminders) return;
    savingReminders = true;
    try {
      const updated = await api.putNotificationSettings({
        enabled: remEnabled,
        lead_days: remLeadDays,
        notify_hour: remNotifyHour,
        remind_tags: remTags,
        ntfy_url: remNtfyUrl.trim() || null,
      });
      notifSettings = updated;
      await salo.loadUpcomingReminders();
      salo.toast('Reminder settings saved');
    } catch (err) {
      salo.toast(err instanceof Error ? err.message : 'Unable to save reminder settings');
    } finally {
      savingReminders = false;
    }
  }

  async function handleTestReminderAlert() {
    if (testingReminders) return;
    testingReminders = true;
    try {
      const [serverRes, localOk] = await Promise.all([
        api.sendTestNotification().catch(() => null),
        sendLocalTestNotification(),
      ]);
      if (serverRes?.delivered_via === 'ntfy' && localOk) {
        salo.toast('Sent both ntfy push & local device alert!');
      } else if (serverRes?.delivered_via === 'ntfy') {
        salo.toast('Sent test alert via ntfy!');
      } else if (localOk) {
        salo.toast('Sent local test notification!');
      } else {
        salo.toast('Allow notification permission to test alerts');
      }
    } finally {
      testingReminders = false;
    }
  }
</script>

<div class="salo-card flex items-center justify-between">
  <div class="flex items-center gap-3">
    <div
      class="grid h-11 w-11 place-items-center rounded-2xl text-lg font-extrabold text-white"
      style="background: linear-gradient(135deg, var(--accent), var(--green));"
    >
      {(salo.user?.username[0] ?? 'S').toUpperCase()}
    </div>
    <div>
      <div class="text-base font-bold">{salo.user?.username ?? 'User'}</div>
      <div class="text-xs text-[var(--text-muted)]">
        {Math.round(salo.targets?.target_kcal ?? 0).toLocaleString()} kcal/day · {salo.profile?.goal_type ?? 'maintain'}
      </div>
    </div>
  </div>
  <button type="button" class="salo-btn-secondary py-1.5 text-xs" onclick={() => salo.signOut()}>
    Sign Out
  </button>
</div>

<div class="salo-card py-1">
  <div class="flex items-center justify-between border-b border-[var(--border)]/50 py-3">
    <div>
      <div class="text-sm font-semibold">Sandstone (Light Theme)</div>
      <div class="text-xs text-[var(--text-dim)]">
        {sandstone ? 'Light palette active' : 'Light follows the time of day'}
      </div>
    </div>
    <button
      type="button"
      aria-label="Toggle Sandstone Light Theme"
      class="salo-switch {sandstone ? 'on' : ''}"
      onclick={() => void salo.savePreferences({ light_mode: sandstone ? 'auto' : 'sandstone' })}
    ></button>
  </div>

  <div class="flex items-center justify-between border-b border-[var(--border)]/50 py-3">
    <span class="text-sm font-semibold">Imperial Units (lb / oz)</span>
    <button
      type="button"
      aria-label="Toggle Imperial Units"
      class="salo-switch {imperial ? 'on' : ''}"
      onclick={toggleUnits}
    ></button>
  </div>

  <div class="flex items-center justify-between py-3">
    <div class="pr-3">
      <div class="text-sm font-semibold">Nutrition-Only Mode</div>
      <div class="text-xs text-[var(--text-dim)]">Hides Quests, Calendar &amp; RPG hero</div>
    </div>
    <button
      type="button"
      aria-label="Toggle Nutrition-Only Mode"
      class="salo-switch {salo.heroProfile?.nutrition_only_mode ? 'on' : ''}"
      onclick={toggleNutritionOnly}
    ></button>
  </div>
</div>

<MilestoneRows />

<div class="salo-card py-1">
  <button
    type="button"
    onclick={() => (goalModalOpen = true)}
    class="flex w-full items-center justify-between border-b border-[var(--border)]/50 py-3 text-left"
  >
    <div>
      <div class="text-sm font-semibold">My Calorie Goal &amp; Science</div>
      <div class="text-xs text-[var(--text-dim)]">BMR, TDEE, and exercise budget rules</div>
    </div>
    <span class="text-lg text-[var(--text-dim)]">&rsaquo;</span>
  </button>

  <button
    type="button"
    onclick={openServerModal}
    class="flex w-full items-center justify-between {salo.heroProfile?.nutrition_only_mode
      ? 'py-3'
      : 'border-b border-[var(--border)]/50 py-3'} text-left"
  >
    <div>
      <div class="text-sm font-semibold">Server &amp; Backup</div>
      <div class="text-xs text-[var(--text-dim)]">Sync status, family invites &amp; data export</div>
    </div>
    <span class="text-lg text-[var(--text-dim)]">&rsaquo;</span>
  </button>

  {#if !salo.heroProfile?.nutrition_only_mode}
    <button
      type="button"
      onclick={openRemindersModal}
      class="flex w-full items-center justify-between py-3 text-left"
    >
      <div>
        <div class="text-sm font-semibold">Quest Reminders (7-Day Alerts)</div>
        <div class="text-xs text-[var(--text-dim)]">
          Selectable tags, lead time, local alerts &amp; ntfy push
        </div>
      </div>
      <span class="text-lg text-[var(--text-dim)]">&rsaquo;</span>
    </button>
  {/if}
</div>

<!-- GOAL & SCIENCE SUB-PAGE -->
<ModalSheet open={goalModalOpen} title="My Calorie Goal & Science" onClose={() => (goalModalOpen = false)}>
  {#if salo.profile && salo.targets}
    <div class="salo-card space-y-2 text-sm">
      <div class="flex justify-between">
        <span class="text-[var(--text-muted)]">Stats</span>
        <strong>
          {salo.profile.age_years}y · {salo.profile.height_cm} cm · {formatWeight(salo.profile.current_weight_kg, imperial)}
        </strong>
      </div>
      <div class="flex justify-between">
        <span class="text-[var(--text-muted)]">BMR (Mifflin-St Jeor)</span>
        <strong>{Math.round(salo.targets.bmr_kcal).toLocaleString()} kcal</strong>
      </div>
      <div class="flex justify-between">
        <span class="text-[var(--text-muted)]">Maintenance (TDEE)</span>
        <strong>{Math.round(salo.targets.tdee_kcal).toLocaleString()} kcal</strong>
      </div>
      <div class="flex justify-between">
        <span class="text-[var(--text-muted)]">Goal Adjustment</span>
        <strong class="text-[var(--green)]">
          {salo.targets.daily_adjustment_kcal > 0 ? '+' : ''}{Math.round(salo.targets.daily_adjustment_kcal)} kcal/day
        </strong>
      </div>
      <div class="flex justify-between border-t border-[var(--border)] pt-2">
        <span class="text-[var(--text-muted)]">Daily Calorie Target</span>
        <strong class="text-[var(--accent)]">
          {Math.round(salo.targets.target_kcal).toLocaleString()} kcal
        </strong>
      </div>
      {#if salo.targets.safety_warning}
        <div class="rounded-xl bg-[var(--amber-soft)] p-2.5 text-xs text-[var(--amber)]">
          {salo.targets.safety_warning}
        </div>
      {/if}
    </div>

    <div class="salo-card py-1">
      <div class="flex items-center justify-between py-3">
        <div class="pr-3">
          <div class="text-sm font-semibold">Add Exercise to Budget</div>
          <div class="text-xs text-[var(--text-dim)]">
            Raises today's calorie limit when you work out
          </div>
        </div>
        <button
          type="button"
          aria-label="Toggle Exercise in Budget"
          class="salo-switch {salo.profile.include_exercise_in_budget ? 'on' : ''}"
          onclick={toggleExerciseBudget}
        ></button>
      </div>
    </div>
  {/if}
</ModalSheet>

<!-- SERVER & BACKUP SUB-PAGE -->
<ModalSheet open={serverModalOpen} title="Server & Backup" onClose={() => (serverModalOpen = false)}>
  <div class="space-y-3">
    <div class="salo-card space-y-2 text-sm">
      <div class="flex justify-between">
        <span class="text-[var(--text-muted)]">Connection</span>
        <strong class={salo.online ? 'text-[var(--green)]' : 'text-[var(--amber)]'}>
          {salo.online ? 'Connected' : 'Offline'}
        </strong>
      </div>
      <div class="flex justify-between">
        <span class="text-[var(--text-muted)]">Pending Sync Queue</span>
        <strong>{salo.queuedCount} item{salo.queuedCount === 1 ? '' : 's'}</strong>
      </div>
      {#if salo.queuedCount > 0}
        <button type="button" class="salo-btn-secondary w-full" onclick={() => salo.syncNow()}>
          Sync Now
        </button>
      {/if}
    </div>

    <div class="salo-card space-y-2">
      <label class="block text-xs text-[var(--text-dim)]" for="srv-url-edit">
        Server URL (blank = current origin)
      </label>
      <div class="flex gap-2">
        <input
          id="srv-url-edit"
          class="salo-input min-w-0 flex-1"
          bind:value={serverUrlDraft}
          placeholder="https://my-server.tailnet.ts.net"
        />
        <button
          type="button"
          class="salo-btn-secondary shrink-0"
          onclick={() => {
            setServerUrl(serverUrlDraft);
            salo.toast('Saved server URL');
          }}
        >
          Save
        </button>
      </div>
    </div>

    {#if salo.user?.is_admin}
      <div class="salo-card space-y-2.5">
        <div class="flex items-center justify-between">
          <div>
            <div class="text-sm font-bold">Nutrition API (USDA Key)</div>
            <div class="text-[11px] text-[var(--text-dim)]">
              {adminSettings?.has_custom_usda_key
                ? `Active (${adminSettings.usda_key_preview})`
                : 'Using built-in DEMO_KEY (30 req/hr)'}
            </div>
          </div>
        </div>
        <div class="flex gap-2">
          <input
            class="salo-input min-w-0 flex-1 text-xs"
            bind:value={usdaKeyInput}
            placeholder="Paste free USDA key (blank clears)"
          />
          <button type="button" class="salo-btn-secondary shrink-0 text-xs" onclick={saveUsdaKey}>
            Save
          </button>
        </div>
      </div>

      <div class="salo-card space-y-2.5">
        <div class="flex items-center justify-between">
          <div class="text-sm font-bold">Family Invite Codes</div>
          <button type="button" class="salo-btn-secondary py-1 text-xs" onclick={createInvite}>
            + Generate
          </button>
        </div>
        {#each invites as inv (inv.code)}
          <div class="flex items-center justify-between rounded-xl bg-[var(--bg-card-2)] px-3 py-2 text-xs">
            <div>
              <div class="font-mono font-bold">{inv.code}</div>
              <div class="text-[var(--text-dim)]">
                {inv.used_by ? 'Used' : 'Unused'}
              </div>
            </div>
            {#if !inv.used_by}
              <button type="button" class="text-[var(--accent)] font-semibold" onclick={() => copyCode(inv.code)}>
                Copy
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {/if}

    <div class="grid grid-cols-2 gap-2">
      <button type="button" class="salo-btn-secondary" onclick={() => api.downloadExport('json')}>
        Export JSON
      </button>
      <button type="button" class="salo-btn-secondary" onclick={() => api.downloadExport('csv')}>
        Export CSV
      </button>
    </div>
  </div>
</ModalSheet>

<!-- QUEST REMINDERS SUB-PAGE -->
<ModalSheet
  open={remindersModalOpen}
  title="Quest Reminders"
  onClose={() => (remindersModalOpen = false)}
>
  <div class="space-y-3">
    <div class="salo-card py-1">
      <div class="flex items-center justify-between py-3">
        <div>
          <div class="text-sm font-semibold">Enable Deadline Reminders</div>
          <div class="text-xs text-[var(--text-dim)]">
            Notify when tagged To-Dos are due soon
          </div>
        </div>
        <button
          type="button"
          aria-label="Toggle Quest Reminders"
          class="salo-switch {remEnabled ? 'on' : ''}"
          onclick={() => (remEnabled = !remEnabled)}
        ></button>
      </div>
    </div>

    <div class="salo-card space-y-3">
      <div>
        <span class="salo-label">Lead Time Before Deadline</span>
        <div class="flex flex-wrap gap-1.5">
          {#each [1, 3, 7, 14, 30] as d}
            <button
              type="button"
              onclick={() => (remLeadDays = d)}
              class="rounded-full border px-3 py-1.5 text-xs font-semibold transition {remLeadDays === d
                ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                : 'border-[var(--border)] bg-[var(--bg-input)] text-[var(--text-muted)]'}"
            >
              {d} day{d === 1 ? '' : 's'}
            </button>
          {/each}
        </div>
      </div>

      <div>
        <label class="salo-label" for="rem-hour">Daily Server Push Hour (UTC)</label>
        <select id="rem-hour" class="salo-select" bind:value={remNotifyHour}>
          {#each Array.from({ length: 24 }, (_, hr) => hr) as hr}
            <option value={hr}>{String(hr).padStart(2, '0')}:00 UTC</option>
          {/each}
        </select>
      </div>

      <div>
        <span class="salo-label">Trigger Tags</span>
        <div class="flex flex-wrap gap-1.5">
          {#each salo.tags as tag}
            {@const active = remTags.some((t) => t.toLowerCase() === tag.name.toLowerCase())}
            <button
              type="button"
              onclick={() => toggleRemindTag(tag.name)}
              class="rounded-full border px-2.5 py-1 text-xs font-semibold transition"
              style={active
                ? `border-color: ${tag.color_hex}; background: ${tag.color_hex}24; color: ${tag.color_hex};`
                : 'border-color: var(--border); background: var(--bg-input); color: var(--text-muted);'}
            >
              #{tag.name}
            </button>
          {/each}
        </div>
      </div>

      <div>
        <label class="salo-label" for="rem-ntfy">Self-Hosted ntfy Push URL (optional)</label>
        <input
          id="rem-ntfy"
          type="url"
          class="salo-input text-xs"
          bind:value={remNtfyUrl}
          placeholder="https://ntfy.sh/my-salo-alerts or http://192.168.x.x:8090/salo"
        />
        <p class="mt-1 text-[11px] text-[var(--text-dim)]">
          Server pushes to ntfy even while the app is closed. Device alerts also trigger locally on Android &amp; Desktop.
        </p>
      </div>

      <div class="flex gap-2 pt-1">
        <button
          type="button"
          disabled={savingReminders}
          onclick={saveReminderSettings}
          class="salo-btn-primary flex-1 py-2 text-xs disabled:opacity-50"
        >
          {savingReminders ? 'Saving...' : 'Save Settings'}
        </button>
        <button
          type="button"
          disabled={testingReminders}
          onclick={handleTestReminderAlert}
          class="salo-btn-secondary shrink-0 px-3 py-2 text-xs disabled:opacity-50"
        >
          {testingReminders ? '...' : 'Send Test Alert'}
        </button>
      </div>
    </div>

    {#if notifSettings || salo.upcomingReminders.length > 0}
      <div class="salo-card space-y-2">
        <div class="text-xs font-bold uppercase tracking-wider text-[var(--text-muted)]">
          Currently Matched Deadlines ({salo.upcomingReminders.length})
        </div>
        {#if salo.upcomingReminders.length === 0}
          <div class="text-xs text-[var(--text-dim)]">
            No incomplete tasks match your selected tags within {remLeadDays} day(s).
          </div>
        {:else}
          <div class="space-y-1.5">
            {#each salo.upcomingReminders as rem (rem.task_id)}
              <div class="flex items-center justify-between gap-2 rounded-xl bg-[var(--bg-card-2)] px-3 py-2 text-xs">
                <div class="min-w-0">
                  <div class="truncate font-semibold">{rem.title}</div>
                  <div class="text-[11px] text-[var(--text-dim)]">
                    {rem.due_date} · #{rem.matched_tags.join(' #')}
                  </div>
                </div>
                <span class="shrink-0 font-bold text-[var(--rose)]">
                  {rem.days_until_due === 0 ? 'Today' : `${rem.days_until_due}d`}
                </span>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>
</ModalSheet>
