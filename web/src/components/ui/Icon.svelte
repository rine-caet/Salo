<script lang="ts" module>
  export type IconName =
    | 'home'
    | 'lock'
    | 'workout'
    | 'diet'
    | 'weight'
    | 'plan'
    | 'journal'
    | 'water'
    | 'hero'
    | 'profile'
    | 'gears'
    | 'settings'
    | 'plus'
    | 'chevron-left'
    | 'chevron-right'
    | 'chevron-down'
    | 'edit'
    | 'check'
    | 'close'
    | 'scan'
    | 'timer'
    | 'expand'
    | 'trash'
    | 'search'
    | 'sync';
</script>

<script lang="ts">
  let {
    name,
    size = 22,
    active = false,
  }: {
    name: IconName;
    size?: number;
    active?: boolean;
  } = $props();
</script>

<!-- Duotone set: 2.25px stroke, round caps and joins. Parts with class "df" take a
     translucent currentColor fill when `active`. -->
<svg
  class="icon"
  class:active
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2.25"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  {#if name === 'workout'}
    <rect class="df" x="5" y="7" width="3.5" height="10" rx="1.75" />
    <rect class="df" x="15.5" y="7" width="3.5" height="10" rx="1.75" />
    <path d="M2.5 10v4M21.5 10v4M8.5 12h7" />
  {:else if name === 'diet'}
    <path class="df" d="M4 12h16a8 8 0 0 1-16 0Z" />
    <path d="M12 12c0-4 2.5-7 6-7-1 3.5-2.5 6-6 7Z" />
  {:else if name === 'weight'}
    <rect class="df" x="3.5" y="4.5" width="17" height="15" rx="4" />
    <path d="M8 12.5a4 4 0 0 1 8 0" />
  {:else if name === 'plan'}
    <rect class="df" x="3.5" y="5" width="17" height="15.5" rx="3" />
    <path d="M3.5 10h17M8 3v4M16 3v4" />
    <path d="M8 14h2M14 14h2M8 17h2" />
  {:else if name === 'journal'}
    <path class="df" d="M5 4.5h10.5a3 3 0 0 1 3 3v12H8a3 3 0 0 1-3-3z" />
    <path d="M5 16.5a3 3 0 0 1 3-3h10.5M9 8h6M9 10.5h4" />
  {:else if name === 'lock'}
    <rect class="df" x="5.5" y="10.5" width="13" height="9.5" rx="2" />
    <path d="M8.5 10.5V8a3.5 3.5 0 0 1 7 0v2.5M12 14.2v2.2" />
  {:else if name === 'home'}
    <path class="df" d="M5.5 10.2 12 4.8l6.5 5.4v8.3a1.5 1.5 0 0 1-1.5 1.5H7a1.5 1.5 0 0 1-1.5-1.5Z" />
    <path d="M3.5 11.5 12 4.2l8.5 7.3M10 20v-4.5h4V20" />
  {:else if name === 'water'}
    <path class="df" d="M12 3.5c3.2 3.8 6 7.3 6 10.6a6 6 0 0 1-12 0c0-3.3 2.8-6.8 6-10.6Z" />
    <path d="M9.4 14.6a2.6 2.6 0 0 0 2.6 2.6" />
  {:else if name === 'profile'}
    <circle class="df" cx="12" cy="8.5" r="4" />
    <path d="M4.5 20.5c1-4 4-6 7.5-6s6.5 2 7.5 6" />
  {:else if name === 'gears'}
    <circle class="df" cx="9" cy="10" r="3" />
    <path d="M9 3.5v2M9 14.5v2M2.5 10h2M13.5 10h2M4.4 5.4l1.4 1.4M12.2 13.2l1.4 1.4M4.4 14.6l1.4-1.4M12.2 6.8l1.4-1.4" />
    <circle class="df" cx="17" cy="17" r="2" />
    <path d="M17 13v1.5M17 19.5V21M13 17h1.5M19.5 17H21" />
  {:else if name === 'hero'}
    <path class="df" d="M12 21s7.5-3.5 7.5-9.5V6L12 3 4.5 6v5.5C4.5 17.5 12 21 12 21Z" />
  {:else if name === 'settings'}
    <path d="M4 7h16M4 12h16M4 17h16" />
    <circle class="df" cx="9" cy="7" r="2.5" />
    <circle class="df" cx="15" cy="12" r="2.5" />
  {:else if name === 'plus'}
    <path d="M12 5v14M5 12h14" stroke-width="3" />
  {:else if name === 'chevron-left'}
    <path d="m14.5 5.5-6.5 6.5 6.5 6.5" />
  {:else if name === 'chevron-right'}
    <path d="m9.5 5.5 6.5 6.5-6.5 6.5" />
  {:else if name === 'chevron-down'}
    <path d="m5.5 9.5 6.5 6.5 6.5-6.5" />
  {:else if name === 'edit'}
    <path class="df" d="M4 20l1-4.5L16.5 4a2.1 2.1 0 0 1 3 3L8 18.5 4 20Z" />
    <path d="m14.5 6 3 3" />
  {:else if name === 'check'}
    <path d="m5 12.5 4.5 4.5L19 7.5" />
  {:else if name === 'close'}
    <path d="M6 6l12 12M18 6 6 18" />
  {:else if name === 'scan'}
    <path d="M4 8V6.5A2.5 2.5 0 0 1 6.5 4H8M16 4h1.5A2.5 2.5 0 0 1 20 6.5V8M20 16v1.5a2.5 2.5 0 0 1-2.5 2.5H16M8 20H6.5A2.5 2.5 0 0 1 4 17.5V16" />
    <path d="M7.5 12h9" />
  {:else if name === 'timer'}
    <circle class="df" cx="12" cy="13.5" r="7.5" />
    <path d="M12 13.5V9.5M9.5 3h5" />
  {:else if name === 'expand'}
    <path d="M14 4h6v6M10 20H4v-6M20 4l-7 7M4 20l7-7" />
  {:else if name === 'trash'}
    <path class="df" d="M6.5 8h11l-.8 10.2a2 2 0 0 1-2 1.8H9.3a2 2 0 0 1-2-1.8L6.5 8Z" />
    <path d="M4.5 8h15M9.5 8V5.5A1.5 1.5 0 0 1 11 4h2a1.5 1.5 0 0 1 1.5 1.5V8" />
  {:else if name === 'search'}
    <circle class="df" cx="10.5" cy="10.5" r="6.5" />
    <path d="m15.5 15.5 4.5 4.5" />
  {:else if name === 'sync'}
    <path d="M20 11a8 8 0 0 0-14-4.5L4 9M4 4v5h5M4 13a8 8 0 0 0 14 4.5L20 15M20 20v-5h-5" />
  {/if}
</svg>

<style>
  .icon {
    display: block;
    flex-shrink: 0;
  }
  .df {
    fill: currentColor;
    fill-opacity: 0;
    transition: fill-opacity var(--ease-snappy);
  }
  .active .df {
    fill-opacity: 0.18;
  }
</style>
