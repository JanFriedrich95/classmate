<script lang="ts">
  import GradeKeyTable, {
    type GradeKeyTableRow,
  } from "$lib/components/grade-key-table.svelte";

  /**
   * Panel-Inhalt des Notenschlüssels — EINE Inhaltskomponente, ZWEI Container:
   * das aside-Panel neben dem Punkteraster (breites Fenster) und das Sheet
   * (side="right", schmales Fenster; Container und Breakpoint in der Route).
   *
   * Enthält NUR noch die Notenschlüssel-Tabelle (grade-key-table) in einem
   * Scroll-Gebiet. Der Adjuster („Anpassen“) liegt seit der Umstellung IMMER
   * sichtbar im Hauptbereich direkt über dem Punkteraster (Route) — nicht mehr
   * im Panel. Die projizierten Preview-Zeilen des Adjusters kommen als `rows`
   * von der Route (keyPreviewRows ?? thresholdTableRows).
   *
   * Höhe/Scollen: Die Container geben die Höhe vor (aside-Card streckt sich über
   * die Grid-Reihenhöhe des Punkterasters mit Minimum, Sheet hat definite Höhe).
   * Daher h-full + flex-1 Scroll-Gebiet — definite Höhen, zuverlässiges Scrollen
   * (keine bits-ui ScrollArea, deren Viewport eine definite Höhe braucht).
   */
  let {
    /** Effektive Tabellenzeilen (Preview-Zeilen des Adjusters, sonst persistiert). */
    rows,
    /** Summe der Aufgaben-Maxima (Nenner für Prozent-/Punkte-Spalte). */
    tasksMaxSum,
  }: {
    rows: GradeKeyTableRow[];
    tasksMaxSum: number;
  } = $props();
</script>

<div class="flex h-full min-h-0 flex-col">
  <div class="min-h-0 flex-1 overflow-y-auto">
    <GradeKeyTable {rows} {tasksMaxSum} />
  </div>
</div>
