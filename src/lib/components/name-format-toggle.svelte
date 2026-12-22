<script lang="ts">
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { cn } from "$lib/utils.js";
  import type { NameDisplayMode } from "$lib/utils/student-name.js";

  /** Wählbare Namensformate für Anzeige und Sortierung (persistiert über appSettings).
   *  Gekürzte Labels halten den Toggle schmal; die vollen Formate stehen in title/
   *  aria-label (Intuitivität über Tooltip und Screenreader). */
  const options: { value: NameDisplayMode; label: string; title: string }[] = [
    { value: "firstLast", label: "Vor … Nach", title: "Vorname zuerst: Vorname Nachname" },
    { value: "lastFirst", label: "Nach … Vor", title: "Nachname zuerst: Nachname, Vorname" },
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
      aria-label={option.title}
      title={option.title}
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
