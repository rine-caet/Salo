<script lang="ts">
  // Interim Workout tab. Plan 5 replaces it with routines and sessions.
  import SectionHeading from './ui/SectionHeading.svelte';

  let { onLogCardio }: { onLogCardio: () => void } = $props();
</script>

<section class="workout">
  <SectionHeading title="Workout" />
  <p class="note">Routines and sessions arrive in the next update.</p>
  <button type="button" class="salo-btn-primary cta" onclick={onLogCardio}>Log cardio</button>
</section>

<style>
  .workout {
    padding-top: 8px;
  }

  .note {
    margin: 0 0 16px;
    font-size: 14px;
    color: var(--muted);
  }

  .cta {
    width: 100%;
    max-width: 360px;
    min-height: 44px;
  }
</style>
