<script lang="ts">
  import GradeKeyTable, {
    type GradeKeyTableRow,
  } from "$lib/components/grade-key-table.svelte";
  import GradeKeyAdjuster from "$lib/components/grade-key-adjuster.svelte";
  import type { Exam, GradingScheme } from "$lib/ipc";

  /**
   * Panel-Inhalt des Notenschlüssels — EINE Inhaltskomponente, ZWEI Container:
   * das aside-Panel neben dem Punkteraster (breites Fenster) und das Sheet
   * (side="right", schmales Fenster; Container und Breakpoint in der Route).
   *
   * Aufbau: Notenschlüssel-Tabelle (grade-key-table) mit eigenem Scroll-Gebiet,
   * darunter der Adjuster („Anpassen“) als shrink-0-Block. Der Adjuster bleibt
   * damit auch bei aufgeklappten Slidern ohne Panel-Scrollen komplett erreichbar
   * („Übernehmen“/„Zurücksetzen“ sofort sichtbar); stattdessen schrumpft die
   * Tabelle im Bedarfsfall und scrollt intern. Ist genug Platz vorhanden, steht
   * der Adjuster direkt unter der Tabelle und der Rest der Card bleibt leer —
   * die Card-Höhe wird vom Punkteraster daneben vorgegeben (Route).
   * Die projizierten Preview-Zeilen des Adjusters ersetzen die Tabelle live
   * (previewRows ?? rows).
   *
   * Scroll-Technik: Der Tabellen-Wrapper ist ein Flex-Item mit Standard-
   * flex-shrink (1) + min-h-0 + overflow-y-auto — natürliche Höhe bei Platz,
   * Schrumpfen mit internem Scroll bei Platzmangel. Keine bits-ui ScrollArea
   * (deren Viewport eine definite Höhe braucht).
   */
  let {
    /** Persistierte Tabellenzeilen (Basis; Preview-Zeilen ersetzen sie live). */
    rows,
    /** Summe der Aufgaben-Maxima (Nenner für Prozent-/Punkte-Spalte). */
    tasksMaxSum,
    /** Leistung mit den PERSISTIERTEN Ankern (grade1_from / grade6_upto). */
    exam,
    /** Notenschema der Klasse (Labels, Defaults, Reskalierung). */
    scheme,
    /** Persistierter Notenspiegel als Zähler (Fallback für die Tabellen-Spalte). */
    currentCounts,
    /** Persistiert beide Drafts (update_exam-Pfad + Refresh des Aufrufers). */
    onApply,
    /** Adjuster aufgeklappt (bindable; zugeklappt = kompakte Anker-Zeile mit „Anpassen“). */
    open = $bindable(false),
    /** Projizierte Tabellenzeilen des Adjusters (bindable; null = persistierte Zeilen). */
    previewRows = $bindable<GradeKeyTableRow[] | null>(null),
  }: {
    rows: GradeKeyTableRow[];
    tasksMaxSum: number;
    exam: Exam;
    scheme: GradingScheme;
    currentCounts: readonly { grade: number; count: number }[];
    onApply: (grade1From: number | null, grade6Upto: number | null) => Promise<Exam | null>;
    open?: boolean;
    previewRows?: GradeKeyTableRow[] | null;
  } = $props();

  const effectiveRows = $derived(previewRows ?? rows);
</script>

<div class="flex h-full min-h-0 flex-col gap-3">
  <div class="min-h-0 overflow-y-auto">
    <GradeKeyTable rows={effectiveRows} {tasksMaxSum} />
  </div>
  <div class="shrink-0">
    <GradeKeyAdjuster
      {exam}
      {scheme}
      {tasksMaxSum}
      {currentCounts}
      {onApply}
      bind:open
      bind:previewRows
    />
  </div>
</div>
