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
  import { ButtonGroup } from "$lib/components/ui/button-group/index.js";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import * as Tooltip from "$lib/components/ui/tooltip/index.js";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import InfoIcon from "@lucide/svelte/icons/info";
  import PinIcon from "@lucide/svelte/icons/pin";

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
   * Drop-over (Popover, Klick auf den Trigger — ersetzt die einstige HoverCard):
   * zeigt den Notenschlüssel (grade-key-table) zum Nachschlagen und einen Pin-Button.
   * Die Trigger bilden eine ButtonGroup mit einem zweiten Pin-Icon-Button, der das
   * Notenschlüssel-Panel DIREKT neben der Punktetabelle andockt (bzw. das Sheet bei
   * schmalem Fenster) — ganz ohne Drop-over. Trigger zeigen den Panel-Status als
   * Active-State (secondary). Der Adjuster mit Live-Preview (preview_exam_thresholds)
   * liegt im Panel (grade-key-adjuster.svelte).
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
    /** Pin-Button im Drop-over: Panel (Aside bzw. Sheet) neben der Punktetabelle öffnen. */
    onPinPanel,
  }: {
    scheme: GradingScheme | null;
    rows: GradeKeyTableRow[];
    tasksMaxSum: number;
    gradeAtHalfPoints: number | null;
    keyExplanation: string;
    panelOpen: boolean;
    onPinPanel: () => void;
  } = $props();

  // Drop-over (Popover) Offen-Zustand — reine UI, kein Persistieren.
  let dropOverOpen = $state(false);

  /** Pin-Button im Drop-over: Drop-over schließen und das Panel öffnen. */
  function pinPanel() {
    dropOverOpen = false;
    onPinPanel();
  }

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
    <!-- ButtonGroup: Haupt-Button öffnet das Drop-over (Tabelle + Hinweis + Pin),
         der Pin-Icon-Button daneben pinnnt DIREKT ohne Drop-over. -->
    <ButtonGroup>
      <Popover.Root bind:open={dropOverOpen}>
        <Popover.Trigger>
          {#snippet child({ props })}
            <!-- Spread der Trigger-props (enthält den Toggle-onclick des Popovers) —
                 KEIN eigener onclick, sonst würde der Popover-Toggle überschrieben.
                 Active-State (secondary), wenn Drop-over oder Panel offen ist. -->
            <Button
              variant={panelOpen || dropOverOpen ? "secondary" : "ghost"}
              size="sm"
              {...props}
              aria-label="Notenschlüssel: Tabelle im Drop-over anzeigen"
            >
              Notenschlüssel
              <ChevronDownIcon />
            </Button>
          {/snippet}
        </Popover.Trigger>
        <Popover.Content side="bottom" align="end" class="w-auto gap-2 p-2">
          <!-- Scroll-Gebiet mit max-h + overflow-auto am SELBEN Element (zuverlässig);
               keine bits-ui ScrollArea (Viewport braucht definite Höhe). -->
          <div class="max-h-80 overflow-y-auto">
            <GradeKeyTable {rows} {tasksMaxSum} />
          </div>
          <div class="flex flex-col gap-2 border-t pt-2">
            <p class="text-xs text-muted-foreground">
              Nach dem Anpinnen lässt sich der Schlüssel im Panel bearbeiten.
            </p>
            <div class="flex justify-end">
              <Button
                size="sm"
                variant="outline"
                onclick={pinPanel}
                aria-label="Notenschlüssel neben der Punktetabelle anpinnen"
              >
                <PinIcon /> Anpinnen
              </Button>
            </div>
          </div>
        </Popover.Content>
      </Popover.Root>
      <Button
        variant={panelOpen ? "secondary" : "ghost"}
        size="sm"
        onclick={onPinPanel}
        aria-label="Notenschlüssel neben der Punktetabelle anpinnen"
        title="Notenschlüssel direkt anpinnen (ohne Drop-over)"
      >
        <PinIcon />
      </Button>
    </ButtonGroup>
  </div>
</div>
