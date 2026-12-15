<script lang="ts">
  import type { GradingScheme } from "$lib/ipc";
  import { formatNumDe } from "$lib/grading-model.js";
  import { cn } from "$lib/utils.js";
  import GradeThresholdFields from "$lib/components/grade-threshold-fields.svelte";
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

  let {
    schemeKind,
    scheme = null,
    tasksMaxSum,
    thresholdTableRows,
    keyExplanation,
    grade1Draft = $bindable<number | null>(null),
    grade6Draft = $bindable<number | null>(null),
    thresholdInvalid = $bindable<"grade1" | "grade6" | null>(null),
    keyError = null,
    onThresholdCommit,
  }: {
    /** Schema-Kind der Klasse („grade“ = Noten 1..6, „points“ = Notenpunkte) — steuert die Inline-Schwellenfelder. */
    schemeKind: "grade" | "points";
    /** Notenschema der Klasse (für die Inline-Schwellenfelder bei „grade“), null = unbekannt. */
    scheme?: GradingScheme | null;
    /** Summe der Aufgaben-Maxima (Nenner für die Prozentwerte und die Punkte-Spalte). */
    tasksMaxSum: number;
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
  } = $props();

  // Notenschlüssel Collapsible: initial zugeklappt — Trigger-Zeile mit Kurzinfo.
  let keyOpen = $state(false);
  // Kurzinfo für die kollabierte Trigger-Zeile: nur die beiden Grenzwerte.
  const keySummary = $derived.by(() => {
    const rows = thresholdTableRows;
    if (rows.length === 0) return "";
    const first = rows[0];
    const last = rows[rows.length - 1];
    return `${rows.length} Notenschritte · ${first.label} ab ${formatNumDe(first.minPercent)} % · ${last.label} bis ${formatNumDe(last.minPercent)} %`;
  });
</script>

<!-- Card „Bewertungsparameter“: Inline-Schwellenfelder (bei Notenschema) plus der
     Notenschlüssel als Collapsible IN dieser Card (initial zugeklappt). Nenner für den
     Prozentwert ist immer die Summe der Aufgaben-Maxima (max_points wird nicht gepflegt). -->
<section class="overflow-hidden rounded-md border bg-background" aria-label="Bewertungsparameter">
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
        Schema „{scheme?.name ?? "…"}“ (Notenpunkte): Umrechnung über die Schwellen des
        Prozentanteils, nicht übersteuerbar — siehe Notenschlüssel unten.
      </p>
    {/if}
    {#if keyError}
      <p role="alert" class="mt-2 text-xs text-destructive">{keyError}</p>
    {/if}

    <!-- Notenschlüssel als Collapsible innerhalb der Card: kollabiert eine kompakte
         Trigger-Zeile mit Kurzinfo (nur Grenzwerte), expandiert die Schwellentabelle. -->
    <Collapsible.Root bind:open={keyOpen} class="mt-3">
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
  </div>
</section>
