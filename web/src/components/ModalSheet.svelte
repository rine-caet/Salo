<script lang="ts">
  import type { Snippet } from 'svelte';

  let {
    open,
    title,
    onClose,
    children,
  }: {
    open: boolean;
    title: string;
    onClose: () => void;
    children: Snippet;
  } = $props();
</script>

{#if open}
  <div
    class="fixed inset-0 z-50 flex items-end justify-center bg-black/70 backdrop-blur-xs"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    onclick={(e) => {
      if (e.target === e.currentTarget) onClose();
    }}
    onkeydown={(e) => {
      if (e.key === 'Escape') onClose();
    }}
  >
    <div
      class="flex max-h-[88dvh] w-full max-w-[430px] flex-col overflow-hidden rounded-t-3xl border-t border-[var(--border)] bg-[var(--bg-app)] p-4 pb-6"
    >
      <div class="mb-3 flex items-center justify-between">
        <h2 class="text-base font-bold">{title}</h2>
        <button
          type="button"
          onclick={onClose}
          class="grid h-8 w-8 place-items-center rounded-full border border-[var(--border)] bg-[var(--bg-card)] text-lg text-[var(--text)]"
          aria-label="Close"
        >
          &times;
        </button>
      </div>
      <div class="flex-1 overflow-y-auto pr-0.5">
        {@render children()}
      </div>
    </div>
  </div>
{/if}
