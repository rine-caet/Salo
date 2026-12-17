<!-- Filter chips: narrow a list. One is pressed at a time. -->
<script lang="ts">
  let {
    options,
    value,
    onChange,
    ariaLabel,
  }: {
    options: { value: string; label: string }[];
    value: string;
    onChange: (v: string) => void;
    ariaLabel: string;
  } = $props();
</script>

<div class="chips" role="group" aria-label={ariaLabel}>
  {#each options as o (o.value)}
    <button type="button" class="salo-chip" aria-pressed={o.value === value} onclick={() => onChange(o.value)}>
      {o.label}
    </button>
  {/each}
</div>

<style>
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--s-2);
    margin-bottom: var(--s-2);
  }
</style>
