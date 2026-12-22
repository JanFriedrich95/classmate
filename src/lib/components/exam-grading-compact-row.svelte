<script lang="ts">
  import type { GradingScheme } from "$lib/ipc";
  import { formatNumDe, formatSchemeValue } from "$lib/grading-model.js";
  import { scoreColorTextClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { cn } from "$lib/utils.js";
  import GradeKeyTable, {
    type GradeKeyTableRow,
  } from "$lib/components/grade-key-table.svelte";
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as HoverCard from "$lib/components/ui/hover-card/index.js";
  import * as Tooltip from "$lib/components/ui/tooltip/index.js";
  import { ScrollArea } from "$lib/components/ui/scroll-area/index.js";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import InfoIcon from "@lucide/svelte/icons/info";

  /**
   * Einzeilige Kompaktzeile „Bewertungsparameter“ unter dem KPI-Block der
   * Leistungs-Detailansicht — ersetzt die einstige Card exam-grading-params.svelte
   * (die samt „nicht übersteuerbar“-Text entfällt; die Anker-Freischaltung für beide
   * Schema-Kinds kommt aus Session 1 und liegt im Notenschlüssel-Panel).
   *
   * NUR für input_mode 'points' gerendert: die Route platziert die Zeile ausschließlich
   * in diesem Zweig — bei 'direct' und 'average' entfällt der gesamte Bereich (dort
   * existiert kein Umrechnungsschlüssel; die einstige Card war dort ebenfalls nicht
   * sichtbar, da sie im Points-Zweig der Route stand).
   *
   * Reine Präsentation: HoverCard zeigt den Notenschlüssel (grade-key-table) zum
   * schnellen Nachschlagen, Klick auf den Trigger schaltet das Notenschlüssel-Panel
   * um (bzw. öffnet das Sheet bei schmalem Fenster); der Trigger zeigt den Panel-Status
   * als Active-State (secondary + aria-pressed). Der Adjuster mit Live-Preview
   * (preview_exam_thresholds) liegt im Panel (grade-key-adjuster.svelte).
   */
  let {
    /** Notenschema der Klasse (Name-Badge, Formatierung + Farbskala der KPIs). */
    scheme,
    /** Zeilen der Notenschlüssel-Tabelle (beste Note zuerst). */
    rows,
    /** Summe der Aufgaben-Maxima (Nenner für Prozent-/Punkte-Spalte und „Maximalpunktzahl“). */
    tasksMaxSum,
    /** „Note bei 50 %“ aus der Punkte-Übersicht; null ohne Punktesystem. */
    gradeAtHalfPoints,
    /** Erläuterungstext für das Info-Tooltip. */
    keyExplanation,
    /** Ob das Notenschlüssel-Panel gerade offen ist (Trigger zeigt Active-State). */
    panelOpen,
    /** Klick auf den Trigger „Notenschlüssel“: Panel (Aside bzw. Sheet) umschalten. */
    onTogglePanel,
  }: {
    scheme: GradingScheme | null;
    rows: GradeKeyTableRow[];
    tasksMaxSum: number;
    gradeAtHalfPoints: number | null;
    keyExplanation: string;
    panelOpen: boolean;
    onTogglePanel: () => void;
  } = $props();

  const firstRow = $derived(rows[0]);
  const lastRow = $derived(rows[rows.length - 1]);
  const kind = $derived(scheme?.kind ?? "grade");

  /** Farbklasse für „Note bei 50 %“ wie in den KPI-Karten (nur wenn colorGrades aktiv). */
  const halfColor = $derived(
    appSettings.colorGrades ? scoreColorTextClass(gradeAtHalfPoints, scheme) : null,
  );
  const maxLabel = $derived(tasksMaxSum > 0 ? `${formatNumDe(tasksMaxSum)} P` : "–");
</script>

<div
  class="flex min-h-9 flex-wrap items-center gap-x-3 gap-y-1 px-1"
  aria-label="Bewertungsparameter"
>
  <Badge variant="secondary">{scheme?.name ?? "…"}</Badge>
  {#if firstRow && lastRow}
    <!-- Grenzwerte generisch aus den Tabellenzeilen (Labels je Schema-Kind, keine
         hartkodierten „1“/„6“-Annahmen). -->
    <Badge variant="outline">{firstRow.label} ab {formatNumDe(firstRow.minPercent)} %</Badge>
    <Badge variant="outline">{lastRow.label} bis {formatNumDe(lastRow.minPercent)} %</Badge>
  {/if}
  <span class="flex items-baseline gap-1 text-xs">
    <span class="text-muted-foreground">Note bei 50 %</span>
    <span class={cn("font-medium tabular-nums", halfColor)}>
      {formatSchemeValue(kind, gradeAtHalfPoints)}
    </span>
  </span>
  <span class="flex items-baseline gap-1 text-xs">
    <span class="text-muted-foreground">Maximalpunktzahl</span>
    <span class="font-medium tabular-nums">{maxLabel}</span>
  </span>
  <Tooltip.Root>
    <Tooltip.Trigger
      type="button"
      aria-label="Erklärung zum Notenschlüssel"
      class="inline-flex cursor-help items-center rounded-sm text-muted-foreground hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
    >
      <InfoIcon class="size-3.5" />
    </Tooltip.Trigger>
    <Tooltip.Content side="top" class="max-w-xs text-left">{keyExplanation}</Tooltip.Content>
  </Tooltip.Root>
  <div class="ml-auto">
    <HoverCard.Root openDelay={200} closeDelay={150}>
      <HoverCard.Trigger>
        {#snippet child({ props })}
          <!-- Spread zuerst: props können eigene Handler enthalten; der Klick schaltet
               das Panel um — der HoverCard-Inhalt ist damit zusätzlich per Klick
               erreichbar. Active-State (secondary + aria-pressed) zeigt die Verbindung
               Trigger ↔ geöffnetem Panel. -->
          <Button
            variant={panelOpen ? "secondary" : "ghost"}
            size="sm"
            {...props}
            onclick={onTogglePanel}
            aria-pressed={panelOpen}
            aria-label="Notenschlüssel: Hover für Tabelle, Klick schaltet Panel um"
          >
            Notenschlüssel
            <ChevronDownIcon />
          </Button>
        {/snippet}
      </HoverCard.Trigger>
      <HoverCard.Content side="bottom" align="end" class="w-auto p-2">
        <!-- Wie im Panel: definite Höhe über Flex-Container, damit der Viewport
             (height:100%) scrollt statt über den Card-Rand hinauszugehen. -->
        <div class="flex max-h-64 flex-col">
          <ScrollArea class="min-h-0 grow">
            <GradeKeyTable {rows} {tasksMaxSum} />
          </ScrollArea>
        </div>
      </HoverCard.Content>
    </HoverCard.Root>
  </div>
</div>
