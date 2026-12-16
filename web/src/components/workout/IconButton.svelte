<script lang="ts">
  // A round ghost button holding one icon: the routines' Move up, Move down and Remove exercise.
  // 36px to look at, 44px to tap. Other button attributes (disabled, onclick, data-*) pass through.
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon, { type IconName } from '../ui/Icon.svelte';

  let {
    icon,
    label,
    upward = false,
    ...rest
  }: {
    icon: IconName;
    label: string;
    /** Turns the icon a quarter left: `chevron-right` then points up. */
    upward?: boolean;
  } & Omit<HTMLButtonAttributes, 'class' | 'type' | 'aria-label'> = $props();
</script>

<button type="button" class="salo-btn-secondary icon-btn" aria-label={label} {...rest}>
  <span class="glyph" class:upward><Icon name={icon} size={18} /></span>
</button>

<style>
  /* The 8px gap callers leave between these keeps neighbouring hit areas apart. */
  .icon-btn {
    position: relative;
    display: grid;
    flex-shrink: 0;
    place-items: center;
    width: 36px;
    height: 36px;
    padding: 0;
  }

  .icon-btn::after {
    content: '';
    position: absolute;
    inset: -5px;
  }

  .icon-btn:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .glyph {
    display: grid;
  }

  .glyph.upward {
    transform: rotate(-90deg);
  }
</style>
