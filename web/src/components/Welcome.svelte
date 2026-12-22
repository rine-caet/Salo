<script lang="ts">
  // The welcome page (spec 6.5), shown whenever nobody is signed in: what Salo is, then one way
  // in. On a server with accounts that is joining with an invite code or signing in; on a server
  // with none yet, setting it up. The forms stay on AuthScreen.
  import type { WelcomeChoice } from '../lib/welcome';
  import Icon from './ui/Icon.svelte';

  let { newServer, onChoose }: { newServer: boolean; onChoose: (c: WelcomeChoice) => void } = $props();

  const FEATURES = [
    { icon: 'diet', text: 'Log meals and water in a few taps' },
    { icon: 'plan', text: 'Plan your training week and quests' },
    { icon: 'hero', text: 'Level up a little hero as you go' },
  ] as const;
</script>

<div class="entry">
  <div class="inner">
    <header class="head">
      <div class="brand">
        <img class="logo" src="/icon.svg" alt="" width="52" height="52" />
        <h1>Salo</h1>
      </div>
      <p class="sub">A cozy corner for your food, training and small daily habits.</p>
    </header>

    <div class="salo-card about">
      <ul class="features">
        {#each FEATURES as f (f.text)}
          <li><span class="ico"><Icon name={f.icon} size={20} /></span>{f.text}</li>
        {/each}
      </ul>
      <p class="private">
        <span class="ico"><Icon name="lock" size={18} /></span>
        Private to your household. No ads, nothing to pay for.
      </p>
    </div>

    <div class="actions">
      {#if newServer}
        <button type="button" class="salo-btn-primary wide" onclick={() => onChoose('set-up')}>Set up Salo</button>
        <p class="hint">You'll be the admin and can invite others.</p>
      {:else}
        <button type="button" class="salo-btn-primary wide" onclick={() => onChoose('join')}>
          Join with an invite code
        </button>
        <p class="hint">Ask the person who set up Salo for a code.</p>
        <button type="button" class="salo-btn-secondary wide" onclick={() => onChoose('sign-in')}>Sign in</button>
      {/if}
    </div>
  </div>
</div>

<style>
  /* Its own scroller, as the other gates: margin auto centres the column and never cuts off its top. */
  .entry {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--s-5) var(--s-4);
  }

  .inner {
    width: 100%;
    max-width: 400px;
    margin: auto;
  }

  .head {
    margin-bottom: var(--s-4);
    text-align: center;
  }

  /* The logo beside the name, as in docs/brand's lockup. */
  .brand {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: var(--s-3);
  }

  /* The tile's corner (24/108 of its width) with the theme's hairline, so it holds on dark themes. */
  .logo {
    display: block;
    flex-shrink: 0;
    border-radius: 11.5px;
    box-shadow: 0 0 0 1px var(--hair);
  }

  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: var(--t-xl);
    font-weight: 700;
    line-height: 1.25;
    color: var(--cream);
  }

  .sub {
    margin: var(--s-1) 0 0;
    font-size: var(--t-sm);
    line-height: 1.4;
    color: var(--muted);
  }

  .about {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }

  .features {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .features li,
  .private {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    margin: 0;
    font-size: var(--t-sm);
    font-weight: 700;
    line-height: 1.4;
  }

  .private {
    padding-top: var(--s-3);
    border-top: 1px solid var(--hair);
    color: var(--muted);
  }

  .ico {
    display: inline-flex;
    flex-shrink: 0;
    color: var(--sage-ink);
  }

  .private .ico {
    color: var(--muted);
  }

  .actions {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    margin-top: var(--s-4);
  }

  .wide {
    width: 100%;
  }

  .hint {
    margin: 0 0 var(--s-2);
    font-size: var(--t-xs);
    line-height: 1.4;
    text-align: center;
    color: var(--muted);
  }
</style>
