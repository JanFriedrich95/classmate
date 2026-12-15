<script lang="ts">
  import type { GradingScheme } from "$lib/ipc";
  import type { GradeKpis } from "$lib/exam-kpis.js";
  import { formatSchemeValue } from "$lib/grading-model.js";
  import { scoreColorTextClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import * as Tooltip from "$lib/components/ui/tooltip/index.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import { cn } from "$lib/utils.js";
  import { formatDe, formatPercentDe } from "$lib/utils/format.js";
  import InfoIcon from "@lucide/svelte/icons/info";

  /**
   * KPI-Karten für die Leistungs-Detailansicht: sieben Kennzahlen in einem kompakten
   * ZWEISPALTIGEN Mini-Grid; die Karte „Erfassungsfortschritt“ (letzte) spannt über beide
   * Spalten. Die Werte kommen als Props von der Route — dort schema-agnostisch aus den
   * vorhandenen Noten (overview.rows bzw. grades-Liste) berechnet (computeGradeKpis), nie
   * aus einem hartkodierten 1-6-/0,25-Modell. Fehlende Werte erscheinen als „–“.
   * Notenwert-Karten (Ø, Median, Note bei 50 %) werden über scoreColorTextClass mit dem
   * aktiven Schema eingefärbt (nur wenn colorGrades aktiv ist).
   * Ladezustand als Skeleton-Karten. overall_solution_rate wird bewusst nicht dargestellt.
   */
  let {
    kpis,
    scheme,
    maxPoints,
    gradeAtHalfPoints,
    loading,
  }: {
    /** KPI-Block aus computeGradeKpis (Noten der Leistung + Schema); null während des Ladens. */
    kpis: GradeKpis | null;
    /** Aktives Notenschema der Klasse (Formatierung + Farbskala). */
    scheme: GradingScheme | null;
    /** Summe der Aufgaben-Maxima (Anzeige „Maximalpunktzahl“); null ohne Aufgaben. */
    maxPoints: number | null;
    /** „Note bei 50 %“ aus der Punkte-Übersicht; null ohne Punktesystem. */
    gradeAtHalfPoints: number | null;
    loading: boolean;
  } = $props();

  const DASH = "–";

  /** Textfarbe eines Notenwerts gemäß Schema (colorGrades aus), null = keine Färbung. */
  function kpiColor(value: number | null): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorTextClass(value, scheme);
  }

  interface CardDef {
    label: string;
    value: string;
    valueClass?: string | null;
    tooltip?: string;
    progress?: { recorded: number; total: number };
  }

  const cards = $derived.by((): CardDef[] => {
    const k = kpis;
    const kind = scheme?.kind ?? "grade";
    return [
      {
        label: "Notendurchschnitt",
        value: k?.average != null ? formatDe(k.average, 2) : DASH,
        valueClass: kpiColor(k?.average ?? null),
        tooltip: "Arithmetisches Mittel aller erfassten Noten.",
      },
      {
        label: "Median der Noten",
        value: k?.median != null ? formatDe(k.median, 2) : DASH,
        valueClass: kpiColor(k?.median ?? null),
        tooltip:
          "Mittlerer Wert der sortierten Noten. Eine Hälfte der Klasse liegt darüber, die andere darunter. Unempfindlich gegenüber Ausreißern.",
      },
      {
        label: "Bestehensquote",
        value: k?.passRate != null ? formatPercentDe(k.passRate) : DASH,
        tooltip: "Anteil der Schüler, die an der Bestehensgrenze des Notenschemas bestehen.",
      },
      {
        label: "Standardabweichung",
        value: k?.stdDev != null ? formatDe(k.stdDev, 2) : DASH,
        tooltip:
          "Zeigt, wie stark die Noten um den Durchschnitt streuen. Klein: die Klasse liegt eng beieinander. Groß: die Leistungen gehen weit auseinander.",
      },
      {
        label: "Note bei 50 %",
        value: gradeAtHalfPoints != null ? formatSchemeValue(kind, gradeAtHalfPoints) : DASH,
        valueClass: kpiColor(gradeAtHalfPoints),
        tooltip: "Notenwert, der exakt die Hälfte der erreichbaren Punkte ergibt.",
      },
      {
        label: "Maximalpunktzahl",
        value: maxPoints != null ? `${Math.round(maxPoints)} P` : DASH,
      },
      {
        label: "Erfassungsfortschritt",
        value: k ? `${k.recorded}/${k.total}` : DASH,
        progress: k ? { recorded: k.recorded, total: k.total } : undefined,
      },
    ];
  });
</script>

{#if loading || kpis === null}
  <div class="grid h-full auto-rows-fr grid-cols-2 gap-2" aria-label="Kennzahlen werden geladen">
    {#each Array(7) as _, i (i)}
      <div class={cn("rounded-md border bg-background p-2.5", i === 6 && "col-span-2")}>
        <Skeleton class="h-3 w-2/3" />
        <Skeleton class="mt-1.5 h-5 w-1/2" />
      </div>
    {/each}
  </div>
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
        <div class={cn("mt-0.5 text-base font-semibold tabular-nums", card.valueClass)}>{card.value}</div>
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
