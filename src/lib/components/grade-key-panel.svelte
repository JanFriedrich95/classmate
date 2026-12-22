<script lang="ts">
  import type { GradingScheme } from "$lib/ipc";
  import GradeKeyTable, {
    type GradeKeyTableRow,
  } from "$lib/components/grade-key-table.svelte";
  import GradeThresholdFields from "$lib/components/grade-threshold-fields.svelte";
  import { ScrollArea } from "$lib/components/ui/scroll-area/index.js";

  /**
   * Panel-Inhalt des Notenschlüssels — EINE Inhaltskomponente, ZWEI Container:
   * das sticky aside-Panel neben dem Punkteraster (breites Fenster) und das Sheet
   * (side="right", schmales Fenster; Breakpoint und Container liegen in der Route).
   *
   * Inhalt: die verdichtete Notenschlüssel-Tabelle (grade-key-table) in einem ScrollArea
   * mit fester Maximalhöhe, darunter die Anker-Eingabefelder (grade-threshold-fields.svelte)
   * für BEIDE Schema-Kinds (Backend-Freischaltung aus Session 1; Persistierung weiterhin
   * onBlur über onThresholdCommit -> updateExam, keine Semantik-Änderung).
   *
   * Der Adjuster mit Live-Preview (preview_exam_thresholds, Slider etc.) ist Teil 3 und
   * ausdrücklich NICHT Bestandteil.
   */
  let {
    /** Notenschema der Klasse (Anker-Felder, Nenner, Labels). */
    scheme,
    /** Zeilen der Notenschlüssel-Tabelle (beste Note zuerst). */
    rows,
    /** Summe der Aufgaben-Maxima (Nenner für Prozent-/Punkte-Spalte). */
    tasksMaxSum,
    /** Eingabepuffer der Schwelle „Beste Note ab X“ (bindable; null = Schema-Default). */
    grade1Draft = $bindable<number | null>(null),
    /** Eingabepuffer der Schwelle „Schlechteste Note bis Y“ (bindable; null = Schema-Default). */
    grade6Draft = $bindable<number | null>(null),
    /** Welches Schwellenfeld zuletzt eine ungültige Eingabe enthielt (bindable). */
    thresholdInvalid = $bindable<"grade1" | "grade6" | null>(null),
    /** Fehler des Commit-Vorgangs (inline angezeigt). */
    keyError = null,
    /** onBlur der Schwellenfelder (Persistierung durch den Aufrufer). */
    onThresholdCommit,
  }: {
    scheme: GradingScheme;
    rows: GradeKeyTableRow[];
    tasksMaxSum: number;
    grade1Draft?: number | null;
    grade6Draft?: number | null;
    thresholdInvalid?: "grade1" | "grade6" | null;
    keyError?: string | null;
    onThresholdCommit: () => void;
  } = $props();
</script>

<div class="flex flex-col gap-3">
  <ScrollArea class="max-h-72">
    <GradeKeyTable {rows} {tasksMaxSum} />
  </ScrollArea>
  <GradeThresholdFields
    {scheme}
    pointsDenominator={tasksMaxSum}
    bind:grade1From={grade1Draft}
    bind:grade6Upto={grade6Draft}
    bind:invalidField={thresholdInvalid}
    onCommit={onThresholdCommit}
  />
  {#if keyError}
    <p role="alert" class="text-xs text-destructive">{keyError}</p>
  {/if}
</div>
