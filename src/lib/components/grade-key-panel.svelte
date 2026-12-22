<script lang="ts">
  import GradeKeyTable, {
    type GradeKeyTableRow,
  } from "$lib/components/grade-key-table.svelte";
  import GradeKeyAdjuster from "$lib/components/grade-key-adjuster.svelte";
  import type { Exam, GradingScheme } from "$lib/ipc";
  import { formatSchemeValue } from "$lib/grading-model.js";
  import { scoreColorTextClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { cn } from "$lib/utils.js";

  /**
   * Panel-Inhalt des Notenschlüssels — EINE Inhaltskomponente, ZWEI Container:
   * das aside-Panel neben dem Punkteraster (breites Fenster) und das Sheet
   * (side="right", schmales Fenster; Container und Breakpoint in der Route).
   *
   * Aufbau: Notenschlüssel-Tabelle (grade-key-table) mit eigenem Scroll-Gebiet,
   * darunter der Adjuster (immer vollständige Konfiguration) als shrink-0-Block.
   * Oberhalb der Tabelle steht die Schema-Referenz „Note bei 50 %“ als dezente
   * Zeile (Farblogik wie in den KPI-Karten).
   * Der Adjuster bleibt so ohne Panel-Scrollen komplett erreichbar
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
    /** „Note bei 50 %“ aus der Punkte-Übersicht; null ohne Punktesystem. */
    gradeAtHalfPoints,
    /** Persistiert beide Drafts (update_exam-Pfad + Refresh des Aufrufers). */
    onApply,
    /** Projizierte Tabellenzeilen des Adjusters (bindable; null = persistierte Zeilen). */
    previewRows = $bindable<GradeKeyTableRow[] | null>(null),
  }: {
    rows: GradeKeyTableRow[];
    tasksMaxSum: number;
    exam: Exam;
    scheme: GradingScheme;
    currentCounts: readonly { grade: number; count: number }[];
    gradeAtHalfPoints: number | null;
    onApply: (grade1From: number | null, grade6Upto: number | null) => Promise<Exam | null>;
    previewRows?: GradeKeyTableRow[] | null;
  } = $props();

  const effectiveRows = $derived(previewRows ?? rows);

  /** Farbklasse für „Note bei 50 %“ wie in den KPI-Karten (nur wenn colorGrades aktiv). */
  const halfColor = $derived(
    appSettings.colorGrades ? scoreColorTextClass(gradeAtHalfPoints, scheme) : null,
  );
</script>

<div class="flex h-full min-h-0 flex-col gap-3">
  <p class="shrink-0 text-xs text-muted-foreground">
    Note bei 50 %
    <span class={cn("font-medium tabular-nums", halfColor)}>
      {formatSchemeValue(scheme.kind, gradeAtHalfPoints)}
    </span>
  </p>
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
      bind:previewRows
    />
  </div>
</div>
