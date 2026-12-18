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
      <svg class="art" viewBox="0 0 240 230" aria-hidden="true">
        <defs>
          <clipPath id="welcome-glass">
            <path d="M37 214V98a83 83 0 0 1 166 0v116z" />
          </clipPath>
          <linearGradient id="welcome-sky" x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stop-color="var(--amber-soft)" />
            <stop offset="1" stop-color="var(--sage-soft)" />
          </linearGradient>
        </defs>
        <g clip-path="url(#welcome-glass)">
          <rect x="32" y="10" width="176" height="210" fill="url(#welcome-sky)" />
          <circle cx="160" cy="70" r="19" fill="var(--amber)" />
          <path d="M32 214v-30c40-22 136-22 176 0v30z" fill="var(--sage)" opacity="0.7" />
        </g>
        <path class="wood" d="M37 214V98a83 83 0 0 1 166 0v116z" fill="none" stroke-width="10" />
        <path class="wood" d="M120 15v199M37 106h166" stroke-width="8" />
        <rect class="sill" x="8" y="212" width="224" height="14" rx="6" />
        <g transform="translate(172 154)">
          <path d="M27 34c-2-10 2-20 12-24-1 10-5 18-12 24z" fill="var(--sage)" />
          <path d="M27 34c1-9-3-17-12-21 0 9 4 16 12 21z" fill="var(--sage-ink)" />
          <path d="M13 34h28l-4 24H17z" fill="var(--terra)" />
          <rect x="11" y="31" width="32" height="6" rx="3" fill="var(--terra-ink)" />
        </g>
      </svg>
      <h1>Salo</h1>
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

  .art {
    display: block;
    width: 168px;
    height: auto;
    margin: 0 auto var(--s-3);
  }

  .wood {
    stroke: var(--terra-ink);
    stroke-linecap: round;
  }

  .sill {
    fill: var(--terra-ink);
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
