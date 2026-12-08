<script lang="ts">
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { cn } from "$lib/utils.js";
  import type { NameDisplayMode } from "$lib/utils/student-name.js";

  /** Wählbare Namensformate für Anzeige und Sortierung (persistiert über appSettings). */
  const options: { value: NameDisplayMode; label: string }[] = [
    { value: "firstLast", label: "Vorname Nachname" },
    { value: "lastFirst", label: "Nachname, Vorname" },
  ];

  const nameMode = $derived<NameDisplayMode>(appSettings.nameDisplayMode);
</script>

<div
  class="inline-flex items-center rounded-md border bg-background p-0.5"
  role="group"
  aria-label="Namensformat"
>
  {#each options as option (option.value)}
    <button
      type="button"
      aria-pressed={nameMode === option.value}
      class={cn(
        "rounded-[min(var(--radius-md),8px)] px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50",
        nameMode === option.value
          ? "bg-primary text-primary-foreground"
          : "text-muted-foreground hover:bg-muted hover:text-foreground",
      )}
      onclick={() => (appSettings.nameDisplayMode = option.value)}
    >
      {option.label}
    </button>
  {/each}
</div>
