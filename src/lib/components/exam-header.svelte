<script lang="ts">
  import type { Exam } from "$lib/ipc";
  import { formatDateDe } from "$lib/date-format.js";
  import { formatWeightingWithPercent } from "$lib/weighting-model.js";
  import WeightingInfo from "$lib/components/weighting-info.svelte";
  import { cn } from "$lib/utils.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Separator } from "$lib/components/ui/separator/index.js";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import ClockIcon from "@lucide/svelte/icons/clock";
  import PrinterIcon from "@lucide/svelte/icons/printer";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";

  let {
    assessment,
    classLabel,
    classArchived = false,
    subjectLabel,
    headerPercent,
    onEdit,
    onTimeEntry,
    onDelete,
    onExportPdf,
    exportBusy = false,
    exportReady = false,
    exportPulse = false,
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
    /** Öffnet den Bearbeiten-Dialog. */
    onEdit: () => void;
    /** Öffnet das Quick-Sheet „Korrekturzeit erfassen" für diese Leistung. */
    onTimeEntry: () => void;
    /** Öffnet den Lösch-Dialog. */
    onDelete: () => void;
    /** Startet den PDF-Export der Leistungsübersicht (save-Dialog → Rust-Command → öffnen). */
    onExportPdf: () => void;
    /** true während der PDF-Export läuft (Button disabled). */
    exportBusy?: boolean;
    /** true, sobald alle Werte der Leistung erfasst sind — der Export-Button wird
     *  dauerhaft in der Akzentfarbe hervorgehoben (gefüllte Variante). */
    exportReady?: boolean;
    /** true kurz nach dem Übergang zu „vollständig“ — löst den einmaligen Pulse aus
     *  (State-Weiche, kein document-Zugriff; Dauer siehe EXPORT_PULSE_MS unten). */
    exportPulse?: boolean;
  } = $props();

  // Titel-Deduplizierung: Thema allein, sonst Leistungsart + Datum als Fallback.
  const headerTitle = $derived(
    assessment.title ? assessment.title : `${assessment.kind} vom ${formatDateDe(assessment.date)}`,
  );
  // Art und Datum stehen nur in der Metadatenzeile, wenn der Titel sie NICHT enthält.
  const showKindAndDate = $derived(!assessment.title);
</script>

<!-- Kopfbereich ohne Kartenrahmen: Titelzeile und Metadatenzeile (Klasse/Fach/Gewichtung).
     Die Kennzahlen leben in den KPI-Karten, Bewertungsparameter/Notenschlüssel in der
     eigenen Card darunter (siehe +page.svelte). -->
<header aria-label="Kopfbereich" class="mt-4">
  <!-- Titelzeile: Titel links, Aktions-Buttons rechts auf Titelhöhe. -->
  <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-2">
    <h1 class="text-xl font-semibold">{headerTitle}</h1>
    <!-- Werkzeugleiste: alle Aktionen der Leistung in einem gerahmten Block,
         gruppiert durch Separatoren (Bearbeiten | Zeit | Export | Löschen). -->
    <div
      role="toolbar"
      aria-label="Leistungs-Aktionen"
      class="inline-flex items-center gap-1 rounded-md border bg-background p-1"
    >
      <Button variant="ghost" size="sm" onclick={onEdit}>
        <PencilIcon /> Bearbeiten
      </Button>
      <Separator orientation="vertical" class="h-5 self-center" />
      <Button
        variant="ghost"
        size="sm"
        onclick={onTimeEntry}
        aria-label={`Korrekturzeit erfassen: ${headerTitle}`}
        title="Korrekturzeit erfassen"
      >
        <ClockIcon /> Zeiten erfassen
      </Button>
      <Button
        variant={exportReady ? "default" : "ghost"}
        size="sm"
        onclick={onExportPdf}
        disabled={exportBusy}
        title={exportReady
          ? "Alle Werte erfasst — Leistung ist bereit zum PDF-Export"
          : "Leistungsübersicht als PDF exportieren"}
        aria-label={exportReady
          ? "PDF exportieren — alle Werte erfasst, bereit zum Export"
          : "Leistungsübersicht als PDF exportieren"}
        class={cn(exportPulse && "export-ready-pulse")}
      >
        <PrinterIcon /> PDF exportieren
      </Button>
      <Separator orientation="vertical" class="h-5 self-center" />
      <Button
        variant="ghost"
        size="icon-sm"
        class="text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
        onclick={onDelete}
        aria-label={`Leistung löschen: ${headerTitle}`}
        title="Löschen"
      >
        <Trash2Icon />
      </Button>
    </div>
  </div>

  <!-- Metadatenzeile: Klasse, Fach, (Art, Datum), Gewichtung — „·“-getrennt. -->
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
</header>
