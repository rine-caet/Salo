<script lang="ts">
  // (+) > Workout: today's session, cardio, or a change to today (rest day or another routine).
  import ModalSheet from '../ModalSheet.svelte';
  import Icon, { type IconName } from '../ui/Icon.svelte';

  export type WorkoutAddChoice = 'session' | 'cardio' | 'change-day';

  let {
    open,
    onClose,
    onPick,
  }: {
    open: boolean;
    onClose: () => void;
    onPick: (choice: WorkoutAddChoice) => void;
  } = $props();

  const CHOICES: { value: WorkoutAddChoice; label: string; hint: string; icon: IconName }[] = [
    { value: 'session', label: 'Today’s session', hint: 'Start or carry on with today’s routine', icon: 'workout' },
    { value: 'cardio', label: 'Cardio', hint: 'A walk, run, ride or swim', icon: 'timer' },
    { value: 'change-day', label: 'Change today', hint: 'A rest day, or another routine', icon: 'plan' },
  ];
</script>

<ModalSheet {open} title="Workout" {onClose}>
  <div class="choices">
    {#each CHOICES as c (c.value)}
      <button type="button" class="salo-card choice" onclick={() => onPick(c.value)}>
        <span class="glyph"><Icon name={c.icon} size={22} /></span>
        <span class="text">
          <span class="label">{c.label}</span>
          <span class="hint">{c.hint}</span>
        </span>
        <Icon name="chevron-right" size={18} />
      </button>
    {/each}
  </div>
</ModalSheet>

<style>
  .choices {
    display: flex;
    flex-direction: column;
    gap: var(--s-3);
  }

  .choice {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    width: 100%;
    min-height: 64px;
    margin: 0;
    padding: var(--s-3) var(--s-4);
    font: inherit;
    color: var(--cream);
    text-align: left;
    cursor: pointer;
    transition: transform var(--ease-snappy);
  }

  .choice:active {
    transform: scale(0.98);
  }

  .choice:focus-visible {
    outline: 2px solid var(--sage-ink);
    outline-offset: 2px;
  }

  .glyph {
    display: grid;
    place-items: center;
    flex-shrink: 0;
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .label {
    font-family: var(--font-display);
    font-size: var(--t-md);
    font-weight: 700;
  }

  .hint {
    font-size: var(--t-xs);
    font-weight: 600;
    color: var(--muted);
  }

  @media (prefers-reduced-motion: reduce) {
    .choice {
      transition: none;
    }
  }
</style>
