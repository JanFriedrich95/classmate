<script lang="ts">
  import { currentToast, currentToastKind, dismissToast } from "$lib/toast.svelte.js";
  import { cn } from "$lib/utils.js";
  import XIcon from "@lucide/svelte/icons/x";

  const message = $derived(currentToast());
  const kind = $derived(currentToastKind());
</script>

{#if message !== null}
  <div
    role={kind === "error" ? "alert" : "status"}
    class={cn(
      "fixed right-4 bottom-4 z-[100] flex max-w-sm items-start gap-2 rounded-md border bg-background px-3 py-2 text-sm",
      kind === "error"
        ? "border-destructive/40 text-destructive"
        : "border-primary/40 text-foreground",
    )}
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
