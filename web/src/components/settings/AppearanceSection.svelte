<script lang="ts">
  import { navTabs, phaseLabel } from '../../lib/appearance';
  import { lightFor, minuteOfDay, phaseAt, PHASES, type LightMode, type Phase, type Theme } from '../../lib/light';
  import { salo } from '../../lib/state.svelte';
  import Icon from '../ui/Icon.svelte';
  import SectionHeading from '../ui/SectionHeading.svelte';
  import SegmentedChoice from '../ui/SegmentedChoice.svelte';
  import SettingRow from './SettingRow.svelte';
  import Switch from './Switch.svelte';

  const THEMES: { value: Theme; label: string }[] = [
    { value: 'walnut', label: 'Walnut' },
    { value: 'mossy', label: 'Mossy cabin' },
    { value: 'sandstone', label: 'Sandstone' },
  ];
  const MODES: { value: LightMode; label: string }[] = [
    { value: 'auto', label: 'Sun' },
    { value: 'morning', label: 'Morning' },
    { value: 'midday', label: 'Midday' },
    { value: 'golden', label: 'Golden' },
    { value: 'night', label: 'Night' },
  ];
  const FIXED: Partial<Record<LightMode, Phase>> = {
    morning: 'morning',
    midday: 'midday',
    golden: 'golden',
    night: 'night',
  };

  // The preview follows the clock in Auto, so it keeps its own minute.
  let minute = $state(minuteOfDay(new Date()));
  $effect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const tick = () => {
      minute = minuteOfDay(new Date());
      timer = setTimeout(tick, 60_000 - (Date.now() % 60_000) + 50);
    };
    timer = setTimeout(tick, 60_000 - (Date.now() % 60_000) + 50);
    return () => clearTimeout(timer);
  });

  const mode = $derived(salo.preferences.light_mode);
  const theme = $derived(salo.preferences.theme);
  // The phase whose light shows now: the chosen one, or the clock's under Sun.
  const showing = $derived<Phase | null>(mode === 'auto' ? phaseAt(minute) : (FIXED[mode] ?? null));
  const caption = $derived(mode === 'auto' ? 'Follows the sun through the day' : 'Stays the same all day');
  const previewStyle = $derived(
    Object.entries(lightFor(mode, minute, theme))
      .map(([k, v]) => `${k}: ${v}`)
      .join('; '),
  );
  const previewTabs = $derived(navTabs(salo.nutritionOnly));
</script>

<section>
  <SectionHeading title="Appearance" />

  <div class="mode">
    <span class="salo-label">Theme</span>
    <SegmentedChoice
      options={THEMES}
      value={theme}
      ariaLabel="Theme"
      onChange={(v) => void salo.savePreferences({ theme: v as Theme })}
    />
    <span class="salo-label">Light</span>
    <SegmentedChoice
      options={MODES}
      value={mode}
      perRow={3}
      ariaLabel="Light mode"
      onChange={(v) => void salo.savePreferences({ light_mode: v as LightMode })}
    />
    <p class="caption">{caption}</p>
    <ul class="phases">
      {#each PHASES as p (p)}
        <li class="tabular" class:now={p === showing}>{phaseLabel(p)}</li>
      {/each}
    </ul>
  </div>

  <!-- The page's one card: a small nav strip and a row in the chosen mode. -->
  <div
    class="salo-card preview"
    data-theme={theme}
    style={previewStyle}
    aria-hidden="true"
  >
    <div class="pv-nav" style="--cols: {previewTabs.length + 1}">
      {#each previewTabs.slice(0, 3) as t (t)}
        <span class="pv-cell" class:on={t === 'diet'}><Icon name={t} size={18} active={t === 'diet'} /></span>
      {/each}
      <span class="pv-plus"><Icon name="plus" size={12} /></span>
      {#each previewTabs.slice(3) as t (t)}
        <span class="pv-cell"><Icon name={t} size={18} /></span>
      {/each}
    </div>
    <div class="pv-row">
      <div class="pv-text">
        <span class="pv-name">Overnight oats</span>
        <span class="pv-meta">Breakfast · 1 serv</span>
      </div>
      <span class="pv-num tabular">420</span>
    </div>
  </div>

  <div class="salo-card rows">
    <SettingRow label="Window light" hint="Soft light shapes behind the app; colours still follow the time">
      <Switch
        on={salo.preferences.window_light}
        label="Window light"
        onToggle={() => void salo.savePreferences({ window_light: !salo.preferences.window_light })}
      />
    </SettingRow>
  </div>
</section>

<style>
  .mode {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .caption {
    margin: 0;
    font-size: 13px;
    color: var(--muted);
  }

  .phases {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 4px 12px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 13px;
    color: var(--muted);
  }

  .phases li {
    white-space: nowrap;
  }

  .phases .now {
    font-weight: 800;
    color: var(--cream);
  }

  .preview {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 16px 0 8px;
    padding: 12px;
    color: var(--cream);
  }

  .pv-nav {
    display: grid;
    grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
    align-items: center;
    padding: 4px;
    border: 1px solid var(--hair);
    border-radius: var(--r-well);
    background: var(--canvas);
  }

  .pv-cell {
    display: grid;
    place-items: center;
    height: 28px;
    border-radius: 999px;
    color: var(--muted);
  }

  .pv-cell.on {
    color: var(--amber-ink);
    background: var(--amber-soft);
  }

  .pv-plus {
    display: grid;
    place-items: center;
    height: 24px;
    margin: 0 4px;
    border-radius: 999px;
    background: var(--sage-btn);
    color: var(--on-sage);
  }

  .pv-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 0 4px;
  }

  .pv-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .pv-name {
    font-size: 14px;
    font-weight: 700;
  }

  .pv-meta {
    font-size: 13px;
    color: var(--muted);
  }

  .pv-num {
    font-size: 16px;
    font-weight: 800;
  }
</style>
