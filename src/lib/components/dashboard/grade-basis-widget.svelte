<script lang="ts">
  import type { DashboardClass, GradeBasis } from "$lib/ipc";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";

  /**
   * Kompakte sekundäre Darstellung der Notenbasis je Klasse als horizontaler
   * Zusammensetzungs-Balken (KA · mündlich · Heft · sonstige, Breite proportional
   * zum Anteil an der Gesamtnotenzahl der Klasse) im Zeitfenster des Halbjahres.
   * Keine eigene Sektionskarte mehr: ein schlichter Streifen unterhalb der
   * Klassenliste. Warnhinweis (einzige Regel): mündliche Noten < Schülerzahl der
   * Klasse -> kleines amber Badge „mündlich dünn“ am Zeilenende. Rendert NULL, wenn
   * keine Klasse irgendeine Note im Fenster hat. Über das Anpassen-Menü (Key
   * „grade-basis") weiterhin ein-/ausblendbar.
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

  /** Die vier Balken-Segmente in fester Reihenfolge (KA zuerst). */
  const SEGMENTS = [
    { key: "exam_grade_count", short: "KA", long: "Klassenarbeitsnoten", className: "bg-accent" },
    {
      key: "muendlich_count",
      short: "mündlich",
      long: "mündliche Noten",
      className: "bg-amber-500 dark:bg-amber-400",
    },
    {
      key: "heft_count",
      short: "Heft",
      long: "Heftnoten",
      className: "bg-emerald-500 dark:bg-emerald-400",
    },
    { key: "sonstige_count", short: "sonstige", long: "sonstige Noten", className: "bg-muted-foreground" },
  ] as const;

  interface RowSegment {
    short: string;
    count: number;
    /** Breite in Prozent am Balken (0-Segmente werden gar nicht erst erzeugt). */
    percent: number;
    className: string;
  }

  interface Row {
    class_id: number;
    name: string;
    total: number;
    segments: RowSegment[];
    /** Mündliche Noten < Schülerzahl -> amber Badge am Zeilenende (nur bei Noten). */
    thinMouth: boolean;
    /** title-Tooltip mit absoluten Zahlen inkl. Null-Anteilen. */
    tooltip: string;
    /** aria-label der Zeile: Zusammensetzung als Text. */
    ariaLabel: string;
  }

  const rows = $derived(
    basis.map((b): Row => {
      const total = b.exam_grade_count + b.muendlich_count + b.heft_count + b.sonstige_count;
      const counts: Record<(typeof SEGMENTS)[number]["key"], number> = {
        exam_grade_count: b.exam_grade_count,
        muendlich_count: b.muendlich_count,
        heft_count: b.heft_count,
        sonstige_count: b.sonstige_count,
      };
      const segments: RowSegment[] = SEGMENTS.filter((s) => counts[s.key] > 0).map((s) => ({
        short: s.short,
        count: counts[s.key],
        percent: (counts[s.key] / total) * 100,
        className: s.className,
      }));
      const name = classes.find((c) => c.class_id === b.class_id)?.name ?? `Klasse ${b.class_id}`;
      return {
        class_id: b.class_id,
        name,
        total,
        segments,
        thinMouth: total > 0 && b.muendlich_count < b.student_count,
        tooltip: `${b.exam_grade_count} KA · ${b.muendlich_count} mündlich · ${b.heft_count} Heft · ${b.sonstige_count} sonstige`,
        ariaLabel: `${name}: ${b.exam_grade_count} Klassenarbeitsnoten, ${b.muendlich_count} mündliche, ${b.heft_count} Heft, ${b.sonstige_count} sonstige`,
      };
    }),
  );

  /** Leerer Bestand ODER alle Klassen ohne jede Note im Fenster -> NULL. */
  const hidden = $derived(rows.length === 0 || rows.every((r) => r.total === 0));

  const windowLabel = $derived(label ?? "gesamten Bestand");
</script>

{#if loading}
  <Skeleton class="h-10" aria-label="Notenbasis lädt" />
{:else if !hidden}
  <div class="rounded-md border bg-background px-3 py-2" aria-label="Notenbasis je Klasse">
    <p class="mb-1 text-[11px] font-semibold uppercase tracking-wide text-muted-foreground">
      Notenbasis · {windowLabel}
    </p>
    <ul class="mb-1.5 flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground">
      {#each SEGMENTS as seg (seg.key)}
        <li class="flex items-center gap-1">
          <span class="size-2 shrink-0 rounded-full {seg.className}" aria-hidden="true"></span>
          {seg.short}
        </li>
      {/each}
    </ul>
    <ul class="flex flex-col gap-0.5">
      {#each rows as row (row.class_id)}
        <li class="flex items-center gap-2 rounded-sm px-1.5 py-0.5 text-xs" title={row.tooltip}>
          <span class="w-16 shrink-0 truncate font-medium whitespace-nowrap">{row.name}</span>
          {#if row.total > 0}
            <span
              class="flex h-2.5 min-w-0 flex-1 overflow-hidden rounded-full"
              role="img"
              aria-label={row.ariaLabel}
            >
              {#each row.segments as seg (seg.short)}
                <span class="h-full {seg.className}" style:width={`${seg.percent}%`}></span>
              {/each}
            </span>
            <span class="shrink-0 text-muted-foreground tabular-nums">{row.total}</span>
          {:else}
            <span class="min-w-0 flex-1 text-muted-foreground">keine Noten</span>
          {/if}
          {#if row.thinMouth}
            <span
              class="shrink-0 rounded border border-amber-500/50 bg-amber-500/10 px-1.5 py-px text-[10px] font-medium text-amber-700 dark:text-amber-400"
              >mündlich dünn</span
            >
          {/if}
        </li>
      {/each}
    </ul>
  </div>
{/if}
