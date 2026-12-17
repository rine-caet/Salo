<script lang="ts">
  import { lightFor, LIGHT_VAR_NAMES, minuteOfDay, type LightMode, type Theme } from '../../lib/light';

  let {
    mode,
    theme,
    windowLight,
    target,
  }: {
    mode: LightMode;
    theme: Theme;
    windowLight: boolean;
    /** The element that receives the light variables (the shell). Defaults to :root. */
    target?: HTMLElement;
  } = $props();

  // Writes the light variables now and again at every minute boundary.
  $effect(() => {
    const el = target ?? document.documentElement;
    let timer: ReturnType<typeof setTimeout> | undefined;

    const apply = () => {
      const vars = lightFor(mode, minuteOfDay(new Date()), theme);
      for (const name of LIGHT_VAR_NAMES) el.style.setProperty(name, vars[name]);
    };
    const schedule = () => {
      timer = setTimeout(() => {
        apply();
        schedule();
      }, 60_000 - (Date.now() % 60_000) + 50);
    };
    // Timers are throttled while the tab is hidden; catch up when it comes back.
    const onVisible = () => {
      if (!document.hidden) apply();
    };

    apply();
    schedule();
    document.addEventListener('visibilitychange', onVisible);
    return () => {
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', onVisible);
      for (const name of LIGHT_VAR_NAMES) el.style.removeProperty(name);
    };
  });
</script>

{#if windowLight}
  <div class="light" aria-hidden="true">
    <div class="glow"></div>
    <div class="panes">
      <div class="shaft"></div>
    </div>
    <div class="lamp"></div>
  </div>
{/if}

<style>
  .light {
    position: fixed;
    inset: 0;
    z-index: 0;
    overflow: hidden;
    pointer-events: none;
  }

  .glow,
  .lamp,
  .panes {
    position: absolute;
    inset: 0;
  }

  .glow {
    background: radial-gradient(ellipse 95% 55% at var(--sx) var(--sy), var(--sun), transparent 70%);
  }

  /* The window is fixed at the top of a phone-width column; its shaft hangs from it and
     only slants and lengthens with the sun (light.ts), so it never jumps around. */
  .panes {
    width: min(100%, 480px);
    margin: 0 auto;
  }

  .shaft {
    position: absolute;
    top: -30px;
    left: calc(50% - 120px);
    width: 240px;
    height: var(--shaft-h);
    opacity: var(--shaft-o);
    transform-origin: top center;
    transform: skewX(var(--skew));
    filter: blur(5px);
    background: linear-gradient(180deg, var(--sun), transparent 88%);
    -webkit-mask-image:
      linear-gradient(90deg, black 45%, transparent 45% 53%, black 53%),
      linear-gradient(180deg, black 34%, transparent 34% 40%, black 40%);
    -webkit-mask-composite: source-in;
    mask-image:
      linear-gradient(90deg, black 45%, transparent 45% 53%, black 53%),
      linear-gradient(180deg, black 34%, transparent 34% 40%, black 40%);
    mask-composite: intersect;
  }

  .lamp {
    background: radial-gradient(circle at 6% 104%, var(--lamp), transparent 58%);
  }
</style>
