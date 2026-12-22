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
  import PanelRightCloseIcon from "@lucide/svelte/icons/panel-right-close";
  import PanelRightOpenIcon from "@lucide/svelte/icons/panel-right-open";

  /**
   * Einzeilige Kompaktzeile „Bewertungsparameter“ als Toolbar in der
   * Punkte-Raster-Card der Leistungs-Detailansicht (Route: zwischen Card-Header
   * und Suchzeile) — ersetzt die einstige Card exam-grading-params.svelte
   * (die samt „nicht übersteuerbar“-Text entfällt; die Anker-Freischaltung für beide
   * Schema-Kinds kommt aus Session 1 und liegt im Notenschlüssel-Panel).
   *
   * NUR für input_mode 'points' gerendert: die Route platziert die Zeile ausschließlich
   * in diesem Zweig — bei 'direct' und 'average' entfällt der gesamte Bereich (dort
   * existiert kein Umrechnungsschlüssel; die einstige Card war dort ebenfalls nicht
   * sichtbar, da sie im Points-Zweig der Route stand).
   *
   * Drop-over (Popover, Klick auf den Trigger — ersetzt die einstige HoverCard):
   * zeigt den Notenschlüssel (grade-key-table) zum Nachschlagen. Die Trigger
   * bilden eine ButtonGroup: Haupt-Button öffnet das Drop-over, der zweite Button
   * ist ein TOGGLE für das Notenschlüssel-Panel (Icon panel-right-open beim
   * geschlossenen, panel-right-close beim offenen Panel) — öffnet/schließt das
   * Panel neben der Punktetabelle (bzw. das Sheet bei schmalem Fenster) ohne
   * Drop-over. Der Trigger zeigt den Panel-Status als Active-State (secondary).
   * Der Adjuster steht immer vollständig im Notenschlüssel-Panel
   * (grade-key-panel.svelte), nicht in dieser Zeile.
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
    /** Ob das Notenschlüssel-Panel gerade offen ist (Toggle zeigt Active-State + Icon). */
    panelOpen,
    /** Toggle im ButtonGroup: Panel (Aside bzw. Sheet) öffnen/schließen. */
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

  // Drop-over (Popover) Offen-Zustand — reine UI, kein Persistieren.
  let dropOverOpen = $state(false);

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
  class="flex min-h-9 flex-wrap items-center gap-x-3 gap-y-1"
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
    <!-- ButtonGroup: Haupt-Button öffnet das Drop-over (nur Tabelle),
         der Icon-Button daneben ist der PANEL-TOGGLE (panel-right-open/close
         je Sichtbarkeit) — öffnet/schließt das Panel ohne Drop-over. -->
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
        </Popover.Content>
      </Popover.Root>
      <Button
        variant={panelOpen ? "secondary" : "ghost"}
        size="sm"
        onclick={onTogglePanel}
        aria-pressed={panelOpen}
        aria-label={panelOpen
          ? "Notenschlüssel-Panel schließen"
          : "Notenschlüssel-Panel neben der Punktetabelle öffnen"}
        title={panelOpen ? "Panel schließen" : "Panel neben der Punktetabelle andocken"}
      >
        {#if panelOpen}
          <PanelRightCloseIcon />
        {:else}
          <PanelRightOpenIcon />
        {/if}
      </Button>
    </ButtonGroup>
  </div>
</div>
