<script lang="ts">
  import type { ExamStatistics } from "$lib/ipc";
  import * as Tooltip from "$lib/components/ui/tooltip/index.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import { cn } from "$lib/utils.js";
  import { formatDe, formatPercentDe } from "$lib/utils/format.js";
  import InfoIcon from "@lucide/svelte/icons/info";

  /**
   * KPI-Karten für die Leistungs-Detailansicht: sieben Kennzahlen aus
   * getExamStatistics(examId) in einem kompakten ZWEISPALTIGEN Mini-Grid;
   * die Karte „Erfassungsfortschritt“ (letzte) spannt über beide Spalten.
   * Kompakte Kartenvariante (reduzierte Polsterung, kleinerer Wert-Font), aber
   * Label, Wert, Formatierung, Info-Icons und Tooltips unverändert.
   * Das Grid füllt die Höhe des umgebenden Blocks (h-full, auto-rows-fr), damit die
   * KPI-Spalte genauso hoch ist wie die Notenspiegel-Card daneben.
   * Reihenfolge konstant. overall_solution_rate wird bewusst nicht dargestellt.
   * Die Daten kommen als Props von der Route (dort parallel zu task_statistics
   * geladen — kein eigener Ladezustand hier). Fehlende Werte erscheinen als „–“;
   * Ladezustand als Skeleton-Karten, Fehlerzustand als dezenter Hinweistext.
   */
  let {
    stats,
    loading,
    error,
  }: { stats: ExamStatistics | null; loading: boolean; error: string | null } = $props();

  const DASH = "–";

  interface CardDef {
    label: string;
    value: string;
    tooltip?: string;
    progress?: { recorded: number; total: number };
  }

  const cards = $derived.by((): CardDef[] => {
    const s = stats;
    return [
      {
        label: "Notendurchschnitt",
        value: s?.grade_average != null ? formatDe(s.grade_average, 2) : DASH,
        tooltip: "Arithmetisches Mittel aller erfassten Noten.",
      },
      {
        label: "Median der Noten",
        value: s?.grade_median != null ? formatDe(s.grade_median, 2) : DASH,
        tooltip:
          "Mittlerer Wert der sortierten Noten. Eine Hälfte der Klasse liegt darüber, die andere darunter. Unempfindlich gegenüber Ausreißern.",
      },
      {
        label: "Bestehensquote",
        value: s?.pass_rate != null ? formatPercentDe(s.pass_rate) : DASH,
        tooltip: "Anteil der Schüler auf oder unter der Bestehensgrenze des Notenschlüssels.",
      },
      {
        label: "Standardabweichung",
        value: s?.grade_std_dev != null ? formatDe(s.grade_std_dev, 2) : DASH,
        tooltip:
          "Zeigt, wie stark die Noten um den Durchschnitt streuen. Klein: die Klasse liegt eng beieinander. Groß: die Leistungen gehen weit auseinander.",
      },
      {
        label: "Note bei 50 %",
        value: s?.grade_at_half_points != null ? formatDe(s.grade_at_half_points, 2) : DASH,
        tooltip: "Note, die exakt die Hälfte der Maximalpunkte ergibt.",
      },
      {
        label: "Maximalpunktzahl",
        value: s?.max_points != null ? `${Math.round(s.max_points)} P` : DASH,
      },
      {
        label: "Erfassungsfortschritt",
        value: s ? `${s.progress.recorded}/${s.progress.total}` : DASH,
        progress: s?.progress,
      },
    ];
  });
</script>

{#if loading}
  <div class="grid h-full auto-rows-fr grid-cols-2 gap-2" aria-label="Kennzahlen werden geladen">
    {#each Array(7) as _, i (i)}
      <div class={cn("rounded-md border bg-background p-2.5", i === 6 && "col-span-2")}>
        <Skeleton class="h-3 w-2/3" />
        <Skeleton class="mt-1.5 h-5 w-1/2" />
      </div>
    {/each}
  </div>
{:else if error}
  <p class="text-sm text-muted-foreground">Kennzahlen konnten nicht geladen werden.</p>
{:else}
  <div class="grid h-full auto-rows-fr grid-cols-2 gap-2" aria-label="Kennzahlen der Leistung">
    {#each cards as card, i (card.label)}
      <!-- Letzte Karte (Erfassungsfortschritt) über beide Spalten (volle Grid-Breite). -->
      <div class={cn("rounded-md border bg-background p-2.5", i === cards.length - 1 && "col-span-2")}>
        <div class="flex items-center gap-1 text-xs text-muted-foreground">
          <span>{card.label}</span>
          {#if card.tooltip}
            <Tooltip.Root>
              <Tooltip.Trigger
                type="button"
                aria-label={`Erklärung: ${card.label}`}
                class="inline-flex cursor-help items-center rounded-sm hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
              >
                <InfoIcon class="size-3.5" />
              </Tooltip.Trigger>
              <Tooltip.Content side="top" class="max-w-xs whitespace-pre-line text-left">
                {card.tooltip}
              </Tooltip.Content>
            </Tooltip.Root>
          {/if}
        </div>
        <div class="mt-0.5 text-base font-semibold tabular-nums">{card.value}</div>
        {#if card.progress}
          {@const p = card.progress}
          <div
            class="mt-1.5 h-1 w-full overflow-hidden rounded-full bg-muted"
            role="progressbar"
            aria-valuenow={p.recorded}
            aria-valuemin={0}
            aria-valuemax={p.total}
            aria-label="Erfassungsfortschritt"
          >
            <div
              class="h-full bg-primary"
              style:width={p.total > 0 ? `${(p.recorded / p.total) * 100}%` : "0%"}
            ></div>
          </div>
        {/if}
      </div>
    {/each}
  </div>
{/if}
