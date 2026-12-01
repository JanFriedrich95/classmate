<script lang="ts">
  import { cn } from "$lib/utils.js";
  import { termFilterChipLabel, type TermFilter } from "$lib/terms.js";

  /**
   * Segmented Control „Alle | HJ1 | HJ2“ für den Halbjahres-Filter der Klassen- und
   * Score-Ansichten. Wird nur gerendert, wenn die Halbjahres-Funktion global aktiv ist
   * (`enabled` — einmalig pro Seite über getTermSettings ermittelt). Zustand sitzungslokal,
   * Default „Alle“ (null); Umschalten ruft `onChange`, die Seite lädt ihre Daten mit dem
   * neuen term-Parameter neu.
   */
  let {
    enabled,
    term = $bindable<TermFilter | null>(null),
    onChange,
  }: {
    /** Nur sichtbar, wenn term_feature_enabled = 1. */
    enabled: boolean;
    /** Aktueller Filter: „hj1“ | „hj2“ | null („Alle“). */
    term?: TermFilter | null;
    /** Nach dem Umschalten — die Seite lädt class_overview / *_score_overview mit term neu. */
    onChange?: (term: TermFilter | null) => void;
  } = $props();

  const options: (TermFilter | null)[] = [null, "hj1", "hj2"];

  function select(value: TermFilter | null) {
    if (value === term) return;
    term = value;
    onChange?.(value);
  }
</script>

{#if enabled}
  <div
    class="inline-flex items-center rounded-md border bg-background p-0.5"
    role="group"
    aria-label="Halbjahr-Filter"
  >
    {#each options as option (option ?? "alle")}
      <button
        type="button"
        aria-pressed={term === option}
        class={cn(
          "rounded-[min(var(--radius-md),8px)] px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50",
          term === option
            ? "bg-primary text-primary-foreground"
            : "text-muted-foreground hover:bg-muted hover:text-foreground",
        )}
        onclick={() => select(option)}
      >
        {termFilterChipLabel(option)}
      </button>
    {/each}
  </div>
{/if}
