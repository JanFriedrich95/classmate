<script lang="ts">
  import type { Exam, GradingScheme } from "$lib/ipc";
  import GradeKeyTable, {
    type GradeKeyTableRow,
  } from "$lib/components/grade-key-table.svelte";
  import GradeKeyAdjuster from "$lib/components/grade-key-adjuster.svelte";

  /**
   * Panel-Inhalt des Notenschlüssels — EINE Inhaltskomponente, ZWEI Container:
   * das sticky aside-Panel neben dem Punkteraster (breites Fenster) und das Sheet
   * (side="right", schmales Fenster; Breakpoint und Container liegen in der Route).
   *
   * Inhalt: die verdichtete Notenschlüssel-Tabelle (grade-key-table) und darunter der
   * Adjuster (grade-key-adjuster.svelte) für die Anker-Overrides mit Live-Preview
   * (Teil 3; persistiert über onApply -> updateExam). Solange der Adjuster zugeklappt
   * ist bzw. keine Preview-Zeilen liefert, zeigt die Tabelle die persistierten Zeilen
   * (`rows`).
   *
   * Scrollen: EIN Scroll-Gebiet für den gesamten Panel-Inhalt (max-h + overflow-auto
   * am selben Element). Bewusst KEINE bits-ui ScrollArea: deren Viewport (height:100%)
   * benötigt eine definite Höhe — in Auto-/max-height-Containern schrumpft sie nicht
   * und malt über benachbarte Inhalte (Overlap-Fehler). Das Panel wird auf 75 vh
   * begrenzt, damit aside-Card (Header + Panel) und Sheet-Header in den Viewport
   * passen und keine Inhalte unerreichbar werden.
   */
  let {
    /** Notenschema der Klasse (Anker-Felder, Nenner, Labels). */
    scheme,
    /** Zeilen der Notenschlüssel-Tabelle mit den PERSISTIERTEN Ankern (beste Note zuerst). */
    rows,
    /** Summe der Aufgaben-Maxima (Nenner für Prozent-/Punkte-Spalte). */
    tasksMaxSum,
    /** Leistung mit den persistierten Ankern (grade1_from / grade6_upto). */
    exam,
    /** Persistierter Notenspiegel als Zähler (Fallback für die Tabellen-Spalte). */
    currentCounts,
    /** Persistiert die Anker-Drafts (update_exam-Pfad + Refresh des Aufrufers). */
    onApply,
  }: {
    scheme: GradingScheme;
    rows: GradeKeyTableRow[];
    tasksMaxSum: number;
    exam: Exam;
    currentCounts: readonly { grade: number; count: number }[];
    onApply: (grade1From: number | null, grade6Upto: number | null) => Promise<Exam | null>;
  } = $props();

  let adjusterOpen = $state(false);
  let previewRows = $state<GradeKeyTableRow[] | null>(null);
  // Preview-Zeilen haben Vorrang, sobald der Adjuster sie liefert.
  const tableRows = $derived(previewRows ?? rows);
</script>

<div class="max-h-[75vh] overflow-y-auto">
  <div class="flex flex-col gap-3">
    <GradeKeyTable rows={tableRows} {tasksMaxSum} />
    <GradeKeyAdjuster
      {exam}
      {scheme}
      {tasksMaxSum}
      {currentCounts}
      {onApply}
      bind:open={adjusterOpen}
      bind:previewRows
    />
  </div>
</div>
