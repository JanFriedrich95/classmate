<script module lang="ts">
  /** Eine Zeile der Notenschlüssel-Tabelle (beste Note zuerst). Eine Quelle für
   *  HoverCard (Kompaktzeile) und Notenschlüssel-Panel. */
  export interface GradeKeyTableRow {
    /** Anzeige der Note/des Notenwerts (z. B. „1,0“). */
    label: string;
    /** Schwellwert in Prozent (Backend-Wert, unverändert). */
    minPercent: number;
    /** Schwellwert in Punkten: Prozentanteil × Summe der Aufgaben-Maxima (reine Anzeige). */
    points: number;
    /** Letzte (schlechteste) Zeile — Anzeige „bis …“ statt „ab …“. */
    isLast: boolean;
    /** Schüler mit genau diesem Notenschritt (aus dem bestehenden Notenspiegel). */
    students: number;
  }
</script>

<script lang="ts">
  import { formatNumDe } from "$lib/grading-model.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";

  /** Verdichtete Notenschlüssel-Tabelle (Note / ab Punktzahl / ab Prozent / Schüler).
   *  Eine Quelle, wiederverwendet in der HoverCard der Kompaktzeile und im
   *  Notenschlüssel-Panel (Aside/Sheet). */
  let {
    /** Zeilen der Notenschlüssel-Tabelle (beste Note zuerst). */
    rows,
    /** Summe der Aufgaben-Maxima (Nenner); 0 oder fehlend -> Punktespalte zeigt „–“. */
    tasksMaxSum,
  }: {
    rows: GradeKeyTableRow[];
    tasksMaxSum?: number | null;
  } = $props();

  const pointsAvailable = $derived(tasksMaxSum != null && tasksMaxSum > 0);
</script>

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
      {#each rows as row (row.label)}
        <TableRow>
          <TableCell class="px-2 py-0.5 text-xs font-medium tabular-nums">{row.label}</TableCell>
          <TableCell class="px-2 py-0.5 text-right text-xs tabular-nums">
            {#if pointsAvailable}
              {row.isLast ? "bis" : "ab"} {formatNumDe(row.points, 2)} P
            {:else}
              –
            {/if}
          </TableCell>
          <TableCell class="px-2 py-0.5 text-right text-xs tabular-nums">
            {row.isLast ? "bis" : "ab"} {formatNumDe(row.minPercent)} %
          </TableCell>
          <TableCell class="px-2 py-0.5 text-right text-xs tabular-nums">{row.students}</TableCell>
        </TableRow>
      {/each}
    </TableBody>
  </Table>
</div>
