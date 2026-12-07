<script lang="ts">
  import { currentToast, dismissToast } from "$lib/toast.svelte.js";
  import XIcon from "@lucide/svelte/icons/x";

  const message = $derived(currentToast());
</script>

{#if message !== null}
  <div
    role="alert"
    class="fixed right-4 bottom-4 z-[100] flex max-w-sm items-start gap-2 rounded-md border border-destructive/40 bg-background px-3 py-2 text-sm text-destructive"
  >
    <span class="flex-1">{message}</span>
    <button
      type="button"
      class="inline-flex size-5 shrink-0 items-center justify-center rounded-sm text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
      aria-label="Meldung schließen"
      onclick={dismissToast}
    >
      <XIcon class="size-3.5" />
    </button>
  </div>
{/if}
