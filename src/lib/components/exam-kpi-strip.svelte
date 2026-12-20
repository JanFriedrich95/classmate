<script lang="ts">
  import type { GradingScheme } from "$lib/ipc";
  import type { GradeKpis } from "$lib/exam-kpis.js";
  import { scoreColorTextClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import * as Tooltip from "$lib/components/ui/tooltip/index.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import { cn } from "$lib/utils.js";
  import { formatDe, formatPercentDe } from "$lib/utils/format.js";
  import InfoIcon from "@lucide/svelte/icons/info";

  /**
   * Kompakter KPI-Streifen für Leistungen OHNE Aufgaben (input_mode 'direct' und
   * 'average'): fünf Kennzahlen in einem einzeiligen, umbrechenden Streifen in voller
   * Breite. Im Gegensatz zu ExamStatisticsCards (sieben Karten in einem gestreckten
   * Zweispalten-Grid für berechnete Leistungen) ohne die punktebasierten Karten
   * „Note bei 50 %" und „Maximalpunktzahl". Gleiche Datenquelle (kpis aus
   * computeGradeKpis der Route), gleiche Format- und Tooltip-Helfer — nur anderes
   * Layout und Kartenauswahl. Die Karte „Erfassungsfortschritt" darf minimal breiter
   * sein (Fortschrittsbalken). Ladezustand als kompakte Skeleton-Karten.
   */
  let {
    kpis,
    scheme,
    loading,
  }: {
    /** KPI-Block aus computeGradeKpis (Noten der Leistung + Schema); null während des Ladens. */
    kpis: GradeKpis | null;
    /** Aktives Notenschema der Klasse (Farbskala). */
    scheme: GradingScheme | null;
    loading: boolean;
  } = $props();

  const DASH = "–";

  /** Textfarbe eines Notenwerts gemäß Schema (colorGrades aus), null = keine Färbung.
   *  Spiegel von kpiColor in exam-statistics-cards.svelte. */
  function kpiColor(value: number | null): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorTextClass(value, scheme);
  }

  interface StripCard {
    label: string;
    value: string;
    valueClass?: string | null;
    tooltip?: string;
    progress?: { recorded: number; total: number };
  }

  const cards = $derived.by((): StripCard[] => {
    const k = kpis;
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
        label: "Erfassungsfortschritt",
        value: k ? `${k.recorded}/${k.total}` : DASH,
        progress: k ? { recorded: k.recorded, total: k.total } : undefined,
      },
    ];
  });

  /** Standard-Karte vs. die minimal breitere Fortschritts-Karte (letzte). */
  function cardClass(isLast: boolean): string {
    return cn(
      "rounded-md border bg-background px-2.5 py-1.5",
      isLast ? "min-w-44 flex-[1.5_1_0]" : "min-w-36 flex-1",
    );
  }
</script>

{#if loading || kpis === null}
  <div class="flex flex-wrap gap-2" aria-label="Kennzahlen werden geladen">
    {#each Array(5) as _, i (i)}
      <div class={cardClass(i === 4)}>
        <Skeleton class="h-3 w-2/3" />
        <Skeleton class="mt-1 h-4 w-1/2" />
      </div>
    {/each}
  </div>
{:else}
  <div class="flex flex-wrap gap-2" aria-label="Kennzahlen der Leistung">
    {#each cards as card, i (card.label)}
      <div class={cardClass(i === cards.length - 1)}>
        <div class="flex items-center gap-1 text-[11px] leading-tight text-muted-foreground">
          <span>{card.label}</span>
          {#if card.tooltip}
            <Tooltip.Root>
              <Tooltip.Trigger
                type="button"
                aria-label={`Erklärung: ${card.label}`}
                class="inline-flex cursor-help items-center rounded-sm hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
              >
                <InfoIcon class="size-3" />
              </Tooltip.Trigger>
              <Tooltip.Content side="top" class="max-w-xs whitespace-pre-line text-left">
                {card.tooltip}
              </Tooltip.Content>
            </Tooltip.Root>
          {/if}
        </div>
        <div class={cn("mt-0.5 text-sm font-semibold tabular-nums", card.valueClass)}>{card.value}</div>
        {#if card.progress}
          {@const p = card.progress}
          <div
            class="mt-1 h-1 w-full overflow-hidden rounded-full bg-muted"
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
