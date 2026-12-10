<script lang="ts">
  import { errorMessage, getExamStatistics, type ExamStatistics } from "$lib/ipc";
  import * as Tooltip from "$lib/components/ui/tooltip/index.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import InfoIcon from "@lucide/svelte/icons/info";

  /**
   * KPI-Kartenreihe für die Leistungs-Detailansicht: sieben Kennzahlen aus
   * getExamStatistics(examId) in einem automatisch umbrechenden Grid
   * (4 Spalten auf breitem Fenster, 2 auf schmalem). Reihenfolge konstant.
   * overall_solution_rate wird bewusst nicht dargestellt.
   * Fehlende Werte erscheinen als „–“; Ladezustand als Skeleton-Karten,
   * Fehlerzustand als dezenter Hinweistext.
   */
  let { examId }: { examId: number } = $props();

  let stats = $state<ExamStatistics | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);

  // Staleness-Guard: nur die zuletzt gestartete Ladung darf State schreiben.
  let loadSeq = 0;

  $effect(() => {
    void load(examId);
  });

  async function load(id: number) {
    const seq = ++loadSeq;
    loading = true;
    error = null;
    try {
      const loaded = await getExamStatistics(id);
      if (seq !== loadSeq) return;
      stats = loaded;
    } catch (e) {
      if (seq !== loadSeq) return;
      stats = null;
      error = errorMessage(e);
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  /** Dezimalzahl mit fester Dezimalstellenzahl, Komma als Dezimaltrenner (z. B. „3,17“). */
  function formatDe(n: number, decimals: number): string {
    return n.toFixed(decimals).replace(".", ",");
  }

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
        value: s?.pass_rate != null ? `${Math.round(s.pass_rate * 100)} %` : DASH,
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
  <div class="grid grid-cols-2 gap-2 lg:grid-cols-4" aria-label="Kennzahlen werden geladen">
    {#each Array(7) as _, i (i)}
      <div class="rounded-md border bg-background p-3">
        <Skeleton class="h-3 w-2/3" />
        <Skeleton class="mt-2 h-6 w-1/2" />
      </div>
    {/each}
  </div>
{:else if error}
  <p class="text-sm text-muted-foreground">Kennzahlen konnten nicht geladen werden.</p>
{:else}
  <div class="grid grid-cols-2 gap-2 lg:grid-cols-4" aria-label="Kennzahlen der Leistung">
    {#each cards as card (card.label)}
      <div class="rounded-md border bg-background p-3">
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
        <div class="mt-1 text-lg font-semibold tabular-nums">{card.value}</div>
        {#if card.progress}
          {@const p = card.progress}
          <div
            class="mt-2 h-1 w-full overflow-hidden rounded-full bg-muted"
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
