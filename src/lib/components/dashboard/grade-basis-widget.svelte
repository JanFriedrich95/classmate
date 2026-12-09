<script lang="ts">
  import type { DashboardClass, GradeBasis } from "$lib/ipc";
  import { cn } from "$lib/utils.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";

  /**
   * Kompakte sekundäre Darstellung der Notenbasis je Klasse („3 KA · 2 mündlich · 1 Heft“,
   * bzw. „keine Noten“) im Zeitfenster des Halbjahres. Keine eigene Sektionskarte mehr:
   * ein schlichter Streifen unterhalb der Klassenliste. Hervorhebung (einzige Regel):
   * mündliche Noten < Schülerzahl der Klasse -> Zeile dezent amber. Rendert NULL, wenn
   * keine Klasse irgendeine Note im Fenster hat. Über das Anpassen-Menü (Key „grade-basis")
   * weiterhin ein-/ausblendbar.
   */
  let {
    basis,
    classes,
    label,
    loading = false,
  }: {
    basis: GradeBasis[];
    /** Klassenliste nur für die Namensauflösung (gleiche Reihenfolge wie basis). */
    classes: DashboardClass[];
    /** „Halbjahr 1“/„Halbjahr 2“ aus today abgeleitet, null = gesamter Bestand. */
    label: string | null;
    loading?: boolean;
  } = $props();

  interface Row {
    class_id: number;
    name: string;
    /** „3 KA · 2 mündlich · 1 Heft“ — nur Segmente mit count > 0, KA zuerst. */
    parts: { count: number; label: string }[];
    /** Mündliche Noten < Schülerzahl -> dezente Amber-Hervorhebung. */
    highlight: boolean;
  }

  const rows = $derived(
    basis.map((b) => {
      const parts = [
        ...(b.exam_grade_count > 0 ? [{ count: b.exam_grade_count, label: "KA" }] : []),
        { count: b.muendlich_count, label: "mündlich" },
        { count: b.heft_count, label: "Heft" },
        { count: b.sonstige_count, label: "Sonstige" },
      ].filter((p) => p.count > 0);
      return {
        class_id: b.class_id,
        name: classes.find((c) => c.class_id === b.class_id)?.name ?? `Klasse ${b.class_id}`,
        parts,
        highlight: b.muendlich_count < b.student_count,
      };
    }),
  );

  /** Leerer Bestand ODER alle Klassen ohne jede Note im Fenster -> NULL. */
  const hidden = $derived(rows.length === 0 || rows.every((r) => r.parts.length === 0));

  const windowLabel = $derived(label ?? "gesamten Bestand");
</script>

{#if loading}
  <Skeleton class="h-10" aria-label="Notenbasis lädt" />
{:else if !hidden}
  <div class="rounded-md border bg-background px-3 py-2" aria-label="Notenbasis je Klasse">
    <p class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
      Notenbasis · {windowLabel}
    </p>
    <ul class="flex flex-col gap-0.5">
      {#each rows as row (row.class_id)}
        <li
          class={cn(
            "flex items-baseline gap-2 rounded-sm px-1.5 py-0.5 text-xs",
            // Hell UND Dark lesbar: transluzente Amber-Fläche wie das Fehlend-Marking
            // der Klassen-Detailseite.
            row.highlight && "bg-amber-500/10 text-amber-700 dark:text-amber-400",
          )}
          title={`Einzelnoten im ${windowLabel}`}
        >
          <span class="font-medium whitespace-nowrap">{row.name}</span>
          <span class="text-muted-foreground">—</span>
          <span class="whitespace-nowrap tabular-nums">
            {#each row.parts as part, i (part.label)}
              {#if i > 0}<span class="text-muted-foreground"> · </span>{/if}
              <span class="font-semibold tabular-nums">{part.count}</span>
              <span class="text-muted-foreground"> {part.label}</span>
            {:else}
              <span class="text-muted-foreground">keine Noten</span>
            {/each}
          </span>
        </li>
      {/each}
    </ul>
  </div>
{/if}
