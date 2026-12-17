<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError } from '../../lib/api';
  import { sendLocalTestNotification } from '../../lib/notifications';
  import { salo } from '../../lib/state.svelte';
  import type { NotificationSettingsDto } from '../../lib/types';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import SettingRow from './SettingRow.svelte';
  import Switch from './Switch.svelte';

  type Draft = {
    enabled: boolean;
    lead_days: number;
    notify_hour: number;
    remind_tags: string[];
    ntfy_url: string;
  };

  const LEAD_DAYS = [1, 3, 7, 14, 30];
  const HOURS = Array.from({ length: 24 }, (_, hr) => hr);

  // Starts from what the store knows; the server's settings replace it once loaded.
  let rem = $state<Draft>({
    enabled: true,
    lead_days: salo.notifLeadDays,
    notify_hour: 9,
    remind_tags: [...salo.notifRemindTags],
    ntfy_url: '',
  });
  // The server allows any 0–30; keep an unlisted saved value selectable.
  const leadOptions = $derived(
    LEAD_DAYS.includes(rem.lead_days) ? LEAD_DAYS : [...LEAD_DAYS, rem.lead_days].sort((a, b) => a - b),
  );
  let loaded = $state(false);
  let testing = $state(false);
  let saves: Promise<unknown> = Promise.resolve();
  // Fields changed here before the server's copy arrived; that copy must not undo them.
  const touched = new Set<keyof Draft>();

  function fromDto(s: NotificationSettingsDto): Draft {
    return {
      enabled: s.enabled,
      lead_days: s.lead_days,
      notify_hour: s.notify_hour,
      remind_tags: [...s.remind_tags],
      ntfy_url: s.ntfy_url ?? '',
    };
  }

  /** Takes the server's settings the first time they arrive, keeping fields already changed here. */
  function adopt(server: NotificationSettingsDto) {
    if (loaded) return;
    const local = $state.snapshot(rem);
    const next = fromDto(server);
    for (const k of touched) Object.assign(next, { [k]: local[k] });
    rem = next;
    loaded = true;
  }

  onMount(async () => {
    try {
      const [settings] = await Promise.all([
        api.getNotificationSettings(),
        salo.tags.length === 0 ? salo.loadTags() : Promise.resolve(),
        salo.loadUpcomingReminders(),
      ]);
      adopt(settings);
    } catch {
      // offline: keep the local copy; a change says it needs the server
    }
  });

  /**
   * Shows the change at once and sends only the changed fields, one save at a time.
   * A failed save puts those fields back.
   */
  function change(patch: Partial<Draft>) {
    const keys = Object.keys(patch) as (keyof Draft)[];
    const before = $state.snapshot(rem);
    rem = { ...rem, ...patch };
    for (const k of keys) touched.add(k);
    saves = saves.then(async () => {
      try {
        adopt(await api.putNotificationSettings(patch));
        await salo.loadUpcomingReminders();
      } catch (err) {
        const back: Partial<Draft> = {};
        for (const k of keys) {
          Object.assign(back, { [k]: before[k] });
          touched.delete(k);
        }
        rem = { ...rem, ...back };
        salo.toast(err instanceof ApiError ? err.message : 'Saving reminders requires server connection');
      }
    });
  }

  function toggleTag(tagName: string) {
    const clean = tagName.trim().toLowerCase();
    const has = rem.remind_tags.some((t) => t.toLowerCase() === clean);
    change({
      remind_tags: has ? rem.remind_tags.filter((t) => t.toLowerCase() !== clean) : [...rem.remind_tags, clean],
    });
  }

  function setNtfyUrl(el: HTMLInputElement) {
    const url = el.value.trim();
    // An empty string clears the URL on the server (null would keep the old one).
    if (url !== rem.ntfy_url) change({ ntfy_url: url });
  }

  async function sendTest() {
    if (testing) return;
    testing = true;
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
      testing = false;
    }
  }
</script>

<section>
  <SectionHeading title="Reminders" />

  <div class="salo-card rows">
  <SettingRow label="Deadline reminders" hint="Notify when tagged to-dos are due soon">
    <Switch on={rem.enabled} label="Deadline reminders" onToggle={() => change({ enabled: !rem.enabled })} />
  </SettingRow>

  <SettingRow label="Lead time" hint="How early before the deadline" forId="rem-lead">
    <select
      id="rem-lead"
      class="salo-select pick"
      value={rem.lead_days}
      onchange={(e) => change({ lead_days: Number(e.currentTarget.value) })}
    >
      {#each leadOptions as d (d)}
        <option value={d}>{d} day{d === 1 ? '' : 's'}</option>
      {/each}
    </select>
  </SettingRow>

  <SettingRow label="Push hour" hint="When the server sends ntfy pushes" forId="rem-hour">
    <select
      id="rem-hour"
      class="salo-select pick"
      value={rem.notify_hour}
      onchange={(e) => change({ notify_hour: Number(e.currentTarget.value) })}
    >
      {#each HOURS as hr (hr)}
        <option value={hr}>{String(hr).padStart(2, '0')}:00 UTC</option>
      {/each}
    </select>
  </SettingRow>

  <SettingRow label="Trigger tags" stack>
    {#if salo.tags.length === 0}
      <p class="note">No tags yet. Tag a to-do in Plan to use it here.</p>
    {:else}
      <div class="tags">
        {#each salo.tags as tag (tag.id)}
          {@const on = rem.remind_tags.some((t) => t.toLowerCase() === tag.name.toLowerCase())}
          <button type="button" class="tag" class:on aria-pressed={on} onclick={() => toggleTag(tag.name)}>
            <span class="dot" style="background: {tag.color_hex}"></span>#{tag.name}
          </button>
        {/each}
      </div>
    {/if}
  </SettingRow>

  <SettingRow label="ntfy push URL (optional)" forId="rem-ntfy" stack>
    <div class="field">
      <input
        id="rem-ntfy"
        type="url"
        class="salo-input"
        placeholder="https://ntfy.sh/my-salo-alerts"
        value={rem.ntfy_url}
        onchange={(e) => setNtfyUrl(e.currentTarget)}
      />
      <p class="note">The server pushes to ntfy even while the app is closed. Device alerts also show on Android and desktop.</p>
    </div>
  </SettingRow>

  <SettingRow label="Test alert" hint="A push and a device notification">
    <button type="button" class="salo-btn-secondary act" disabled={testing} onclick={sendTest}>
      {testing ? 'Sending…' : 'Send test'}
    </button>
  </SettingRow>

  {#if loaded || salo.upcomingReminders.length > 0}
    <h3 class="sub">Matching deadlines <span class="count tabular">{salo.upcomingReminders.length}</span></h3>
    {#if salo.upcomingReminders.length === 0}
      <p class="note">No open to-dos with these tags are due in the next {rem.lead_days} day{rem.lead_days === 1 ? '' : 's'}.</p>
    {:else}
      {#each salo.upcomingReminders as r (r.task_id)}
        <div class="due">
          <div class="due-text">
            <span class="due-title">{r.title}</span>
            <span class="note">{r.due_date} · #{r.matched_tags.join(' #')}</span>
          </div>
          <span class="due-days tabular">{r.days_until_due === 0 ? 'Today' : `${r.days_until_due} d`}</span>
        </div>
      {/each}
    {/if}
  {/if}
  </div>
</section>

<style>
  .pick {
    width: 160px;
    max-width: 100%;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
  }

  .note {
    margin: 0;
    font-size: 13px;
    line-height: 1.4;
    color: var(--muted);
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .tag {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 44px;
    min-height: 36px;
    padding: 0 12px;
    border: 1px solid var(--hair-strong);
    border-radius: 999px;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-size: 13px;
    font-weight: 700;
    cursor: pointer;
    transition:
      transform var(--ease-snappy),
      background-color var(--ease-cozy),
      color var(--ease-cozy);
  }

  /* 36px pill, 44px hit area; the 8px gap keeps neighbouring hit areas apart. */
  .tag::after {
    content: '';
    position: absolute;
    inset: -5px -1px;
  }

  .tag:active {
    transform: scale(0.97);
  }

  .tag:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 1px;
  }

  .tag.on {
    background: var(--raised);
    color: var(--cream);
    box-shadow: var(--shadow-card);
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 999px;
    flex-shrink: 0;
  }

  .act {
    white-space: nowrap;
  }

  .sub {
    margin: 20px 0 4px;
    font-size: 14px;
    font-weight: 700;
    color: var(--muted);
  }

  .count {
    margin-left: 4px;
    font-family: var(--font-sans);
  }

  .due {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 52px;
    padding: 8px 0;
  }

  .due + .due {
    border-top: 1px solid var(--hair);
  }

  .due-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .due-title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 14px;
    font-weight: 700;
    color: var(--cream);
  }

  .due-days {
    flex-shrink: 0;
    font-size: 14px;
    font-weight: 800;
    color: var(--terra-ink);
  }
</style>
