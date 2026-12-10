<script lang="ts">
  import type { Exam, GradingScheme } from "$lib/ipc";
  import { formatDateDe } from "$lib/date-format.js";
  import { formatNumDe, formatSchemeValue } from "$lib/grading-model.js";
  import { formatWeightingWithPercent } from "$lib/weighting-model.js";
  import { appSettings, type TaskStatMode } from "$lib/app-settings.svelte.js";
  import { scoreColorTextClass } from "$lib/score-color.js";
  import { cn } from "$lib/utils.js";
  import GradeThresholdFields from "$lib/components/grade-threshold-fields.svelte";
  import WeightingInfo from "$lib/components/weighting-info.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Collapsible from "$lib/components/ui/collapsible/index.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import PrinterIcon from "@lucide/svelte/icons/printer";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";

  let {
    assessment,
    classLabel,
    classArchived = false,
    subjectLabel,
    headerPercent,
    gradeAverage,
    gradeAt50 = null,
    avgPerTask,
    taskStatMode,
    tasksMaxSum,
    capturedCount,
    totalCount,
    thresholdTableRows,
    keyExplanation,
    schemeKind,
    scheme = null,
    grade1Draft = $bindable<number | null>(null),
    grade6Draft = $bindable<number | null>(null),
    thresholdInvalid = $bindable<"grade1" | "grade6" | null>(null),
    keyError = null,
    onThresholdCommit,
    onEdit,
    onDelete,
    onExportPdf,
    exportBusy = false,
  }: {
    /** Die angezeigte Leistung (nicht null — der Aufrufer guardet). */
    assessment: Exam;
    /** Anzeigename der Klasse (für Link und Badge). */
    classLabel: string;
    /** Klasse archiviert? (Badge in der Metadatenzeile). */
    classArchived?: boolean;
    /** Anzeigename des Fachs. */
    subjectLabel: string;
    /** Prozentwirkung der Gewichtung (0..=1), null = unbekannt. */
    headerPercent: number | null;
    /** Gesamtnotendurchschnitt, null = keine Note vergeben. */
    gradeAverage: number | null;
    /** Note bei 50 % der Punkte (serverseitig gerechnet, rein lesend), null = nicht berechenbar/keine Anzeige. */
    gradeAt50?: number | null;
    /** Ø Punkte pro Aufgabe (absolut) und relativ in Prozent. */
    avgPerTask: { avg: number | null; rel: number | null };
    /** Darstellungsmodus der Aufgaben-Statistik (Prozent/Zahl-Toggle). */
    taskStatMode: TaskStatMode;
    /** Summe der Aufgaben-Maxima. */
    tasksMaxSum: number;
    /** Anzahl erfasster Noten. */
    capturedCount: number;
    /** Anzahl Schülerzeilen gesamt. */
    totalCount: number;
    /** Zeilen der Notenschlüssel-Tabelle (beste Note zuerst), inkl. Schüleranzahl je Schritt. */
    thresholdTableRows: {
      label: string;
      minPercent: number;
      points: number;
      isLast: boolean;
      students: number;
    }[];
    /** Erläuterung unter der Notenschlüssel-Tabelle (ersetzt den bisherigen Info-Tooltip). */
    keyExplanation: string;
    /** Schema-Kind der Klasse („grade“ = Noten 1..6, „points“ = Notenpunkte) — steuert die Farbskala. */
    schemeKind: "grade" | "points";
    /** Notenschema der Klasse (für die Inline-Schwellenfelder bei „grade“), null = unbekannt. */
    scheme?: GradingScheme | null;
    /** Eingabepuffer der Schwelle „Beste Note ab X“ (bindable; null = Schema-Default). */
    grade1Draft?: number | null;
    /** Eingabepuffer der Schwelle „Schlechteste Note bis Y“ (bindable; null = Schema-Default). */
    grade6Draft?: number | null;
    /** Welches Schwellenfeld zuletzt eine ungültige Eingabe enthielt (bindable). */
    thresholdInvalid?: "grade1" | "grade6" | null;
    /** Fehler des Bewertungsparameter-Bereichs. */
    keyError?: string | null;
    /** onBlur der Schwellenfelder (Persistierung durch den Aufrufer). */
    onThresholdCommit: () => void;
    /** Öffnet den Bearbeiten-Dialog. */
    onEdit: () => void;
    /** Öffnet den Lösch-Dialog. */
    onDelete: () => void;
    /** Startet den PDF-Export der Leistungsübersicht (save-Dialog → Rust-Command → öffnen). */
    onExportPdf: () => void;
    /** true während der PDF-Export läuft (Button disabled). */
    exportBusy?: boolean;
  } = $props();

  // Titel-Deduplizierung: Thema allein, sonst Leistungsart + Datum als Fallback.
  const headerTitle = $derived(
    assessment.title ? assessment.title : `${assessment.kind} vom ${formatDateDe(assessment.date)}`,
  );
  // Art und Datum stehen nur in der Metadatenzeile, wenn der Titel sie NICHT enthält.
  const showKindAndDate = $derived(!assessment.title);
  const isDirect = $derived(assessment.input_mode === "direct");
  const isAverage = $derived(assessment.input_mode === "average");
  // Bewertungsparameter/Notenschlüssel gibt es nur bei berechneten Leistungen ('points').
  const showKeySections = $derived(assessment.input_mode === "points");

  // Notenschlüssel Collapsible: kollabiert (Default) nur Trigger-Zeile mit Kurzinfo.
  let keyOpen = $state(false);
  // Kurzinfo für die kollabierte Trigger-Zeile: nur die beiden Grenzwerte.
  const keySummary = $derived.by(() => {
    const rows = thresholdTableRows;
    if (rows.length === 0) return "";
    const first = rows[0];
    const last = rows[rows.length - 1];
    return `${rows.length} Notenschritte · ${first.label} ab ${formatNumDe(first.minPercent)} % · ${last.label} bis ${formatNumDe(last.minPercent)} %`;
  });

  /** Durchschnitt mit zwei Nachkommastellen (deutsches Komma). */
  function formatAvg(n: number): string {
    return (Math.round(n * 100) / 100).toFixed(2).replace(".", ",");
  }

  /**
   * Textfarbe des Notendurchschnitts über die app-weite Farbskala (score-color.ts) —
   * funktioniert für 'grade' und 'points' (wie die Klassenschnitt-Kachel in der
   * Klassenansicht). null, wenn die Notenfärbung in den Einstellungen aus ist oder
   * kein Schema vorliegt.
   */
  function gradeAverageColorClass(g: number): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorTextClass(g, scheme);
  }
</script>

<!-- Kopfbereich ohne Kartenrahmen. Feste vertikale Reihenfolge, alles linksbündig an einer
     gemeinsamen Kante, 16px zwischen den Zeilen (mt-4), 8px/12px innerhalb einer Zeile. -->
<header aria-label="Kopfbereich" class="mt-4">
  <!-- Zeile 2 — Titelzeile: Titel links, Aktions-Buttons rechts auf Titelhöhe. -->
  <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
    <h1 class="text-xl font-semibold">{headerTitle}</h1>
    <div class="flex items-center gap-3">
      <Button variant="outline" onclick={onEdit}>
        <PencilIcon /> Bearbeiten
      </Button>
      <Button
        variant="outline"
        onclick={onExportPdf}
        disabled={exportBusy}
        title="Leistungsübersicht als PDF exportieren"
      >
        <PrinterIcon /> PDF exportieren
      </Button>
      <Button
        variant="ghost"
        size="icon"
        class="text-muted-foreground hover:text-foreground"
        onclick={onDelete}
        aria-label={`Leistung löschen: ${headerTitle}`}
        title="Löschen"
      >
        <Trash2Icon />
      </Button>
    </div>
  </div>

  <!-- Zeile 3 — Metadatenzeile: Klasse, Fach, (Art, Datum), Gewichtung — „·“-getrennt. -->
  <p class="mt-4 flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
    <span>
      Klasse
      <a
        class="underline underline-offset-2 hover:text-foreground"
        href={`/classes/${assessment.class_id}`}
        title={`Zur Klasse ${classLabel}`}
      >
        {classLabel}
      </a>
      {#if classArchived}
        <span
          class="ml-1 rounded-md border border-amber-500/50 bg-amber-500/10 px-1.5 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-400"
          title="Die Klasse dieser Leistung ist archiviert (nur über den Archiv-Bereich erreichbar)."
        >
          Archiviert
        </span>
      {/if}
    </span>
    <span aria-hidden="true">·</span>
    <span>{subjectLabel}</span>
    {#if showKindAndDate}
      <span aria-hidden="true">·</span>
      <span>{assessment.kind}</span>
      <span aria-hidden="true">·</span>
      <span class="whitespace-nowrap">{formatDateDe(assessment.date)}</span>
    {/if}
    <span aria-hidden="true">·</span>
    <span class="inline-flex items-center gap-1">
      Gewichtung <span class="tabular-nums">{formatWeightingWithPercent(assessment.weighting, headerPercent)}</span>
      <WeightingInfo />
    </span>
  </p>

  <!-- Zeile 4 — Kennzahlenreihe: vier gleichförmige Blöcke, Wert oben auf gemeinsamer
       Baseline (items-end), Label unten; keine Karten, keine Farbhervorhebung außer dem
       farbigen Notendurchschnitt. -->
  <div class="mt-4 flex flex-wrap items-end gap-x-6 gap-y-2" role="group" aria-label="Kennzahlen">
    <div class="flex min-w-28 flex-col gap-1">
      <p
        class={cn(
          "text-2xl font-semibold tabular-nums leading-none",
          gradeAverage === null ? "text-muted-foreground" : gradeAverageColorClass(gradeAverage),
        )}
        title="Durchschnitt aller vergebenen Noten dieser Leistung (grades mit dieser exam_id); ohne vergebene Note: —"
      >
        {gradeAverage === null ? "—" : formatAvg(gradeAverage)}
      </p>
      <p
        class="text-xs text-muted-foreground"
        title={isDirect
          ? "Einfache Leistung: Die Note wird direkt im Notenraster der Klasse erfasst."
          : isAverage
            ? "Durchschnittsleistung: Mittelwert der mündlichen Einzelnoten (gerundet auf 0,25)."
            : "Berechnete Leistung: Die Note wird aus den Aufgabenpunkten über das Notenschema der Klasse berechnet."}
      >
        Notendurchschnitt · {isDirect ? "Note direkt" : isAverage ? "Durchschnitt mündl. Einzelnoten" : "aus Punkten berechnet"}
      </p>
    </div>
    <div class="flex min-w-28 flex-col gap-1">
      <p class="text-2xl font-semibold tabular-nums leading-none">
        {#if taskStatMode === "relative"}
          {avgPerTask.rel === null ? "–" : `${Math.round(avgPerTask.rel)} %`}
        {:else}
          {avgPerTask.avg === null ? "—" : formatAvg(avgPerTask.avg)}
        {/if}
      </p>
      <p class="text-xs text-muted-foreground">
        Ø Punkte pro Aufgabe{#if taskStatMode === "relative" && avgPerTask.rel !== null}
          ({Math.round(avgPerTask.rel)} %){/if}
      </p>
    </div>
    {#if gradeAt50 !== null}
      <div class="flex min-w-28 flex-col gap-1">
        <p
          class="text-2xl font-semibold tabular-nums leading-none"
          title="Note, die 50 % der erreichbaren Punkte (Summe der Aufgaben-Maxima) über das Notenschema der Klasse ergeben"
        >
          {formatSchemeValue(schemeKind, gradeAt50)}
        </p>
        <p class="text-xs text-muted-foreground">Note bei 50 % der Punkte</p>
      </div>
    {/if}
    <div class="flex min-w-28 flex-col gap-1">
      <p
        class="text-2xl font-semibold tabular-nums leading-none"
        title="Summe der Maximalpunktzahlen aller Aufgaben dieser Leistung"
      >
        {formatNumDe(tasksMaxSum)} P
      </p>
      <p class="text-xs text-muted-foreground">Maximalpunktzahl</p>
    </div>
    <div class="flex min-w-28 flex-col gap-1">
      <p class="text-2xl font-semibold tabular-nums leading-none">{capturedCount}/{totalCount}</p>
      <p class="text-xs text-muted-foreground">Erfasste Noten</p>
    </div>
  </div>

  <!-- Zeile 5 — Bewertungsparameter (immer sichtbar, nicht einklappbar): Gestaltung wie die
       übrigen Sektionen (Karte mit Kopfzeile), damit sie ins Kopfbild passt. Nenner für den
       Prozentwert ist immer die Summe der Aufgaben-Maxima (max_points wird nicht gepflegt). -->
  {#if showKeySections}
    <section class="mt-4 overflow-hidden rounded-md border bg-background" aria-label="Bewertungsparameter">
      <div class="border-b px-3 py-2">
        <h2 class="text-sm font-semibold">Bewertungsparameter</h2>
      </div>
      <div class="p-3">
        {#if scheme && schemeKind === "grade"}
          <GradeThresholdFields
            {scheme}
            pointsDenominator={tasksMaxSum}
            bind:grade1From={grade1Draft}
            bind:grade6Upto={grade6Draft}
            bind:invalidField={thresholdInvalid}
            onCommit={onThresholdCommit}
          />
        {:else}
          <p class="text-sm text-muted-foreground">
            Schema „{scheme?.name ?? "…"}“ (Notenpunkte): KMK-Tabelle, nicht übersteuerbar — siehe
            Notenschlüssel unten.
          </p>
        {/if}
        {#if keyError}
          <p role="alert" class="mt-2 text-xs text-destructive">{keyError}</p>
        {/if}
      </div>
    </section>
  {/if}

  <!-- Zeile 6 — Notenspiegel als Collapsible: kollabiert eine kompakte Trigger-Zeile mit
       Kurzinfo (nur Grenzwerte), expandiert die Schwellentabelle mit Schüleranzahl. -->
  {#if showKeySections}
    <Collapsible.Root bind:open={keyOpen} class="mt-4">
      <Collapsible.Trigger
        class="group -mx-2 flex w-full flex-wrap items-center gap-x-2 gap-y-1 rounded-md px-2 py-1.5 text-left cursor-pointer transition-colors hover:bg-muted/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
      >
        <ChevronDownIcon
          aria-hidden="true"
          class={cn("size-4 shrink-0 text-muted-foreground transition-transform", keyOpen && "rotate-180")}
        />
        <span class="text-sm font-medium">Notenschlüssel</span>
        <span class="text-sm tabular-nums text-muted-foreground">{keySummary}</span>
        <span class="text-xs text-muted-foreground underline-offset-2 group-hover:underline" aria-hidden="true">
          {keyOpen ? "einklappen" : "ausklappen"}
        </span>
      </Collapsible.Trigger>
      <Collapsible.Content class="mt-2">
        <div class="overflow-x-auto rounded-md border">
          <Table>
            <TableHeader>
              <TableRow class="hover:bg-transparent">
                <TableHead class="h-8 px-2 text-xs">Note</TableHead>
                <TableHead class="h-8 px-2 text-right text-xs">ab Punktzahl</TableHead>
                <TableHead class="h-8 px-2 text-right text-xs">ab Prozent</TableHead>
                <TableHead class="h-8 px-2 text-right text-xs">Schüler</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {#each thresholdTableRows as row (row.label)}
                <TableRow>
                  <TableCell class="px-2 py-1 text-xs font-medium tabular-nums">{row.label}</TableCell>
                  <TableCell class="px-2 py-1 text-right text-xs tabular-nums">
                    {row.isLast ? "bis" : "ab"} {formatNumDe(row.points, 2)} P
                  </TableCell>
                  <TableCell class="px-2 py-1 text-right text-xs tabular-nums">
                    {row.isLast ? "bis" : "ab"} {formatNumDe(row.minPercent)} %
                  </TableCell>
                  <TableCell class="px-2 py-1 text-right text-xs tabular-nums">{row.students}</TableCell>
                </TableRow>
              {/each}
            </TableBody>
          </Table>
        </div>
        <p class="mt-2 text-sm text-muted-foreground">{keyExplanation}</p>
      </Collapsible.Content>
    </Collapsible.Root>
  {/if}
</header>
