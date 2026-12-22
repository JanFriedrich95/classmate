<script lang="ts">
  import GradeKeyTable, {
    type GradeKeyTableRow,
  } from "$lib/components/grade-key-table.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { ButtonGroup } from "$lib/components/ui/button-group/index.js";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import PanelRightCloseIcon from "@lucide/svelte/icons/panel-right-close";
  import PanelRightOpenIcon from "@lucide/svelte/icons/panel-right-open";

  /**
   * ButtonGroup „Notenschlüssel“ für den Header der Punkte-Raster-Card
   * (Leistungs-Detailansicht, Route) — ehemals „exam-grading-compact-row“,
   * zwischenzeitlich Toolbar mit Schema-Badge und KPIs; Badge, Info-Tooltip
   * und „Note bei 50 %“ sind zwischenzeitlich an andere Orte gewandert
   * (Schema-Referenz steht im Notenschlüssel-Panel).
   *
   * NUR für input_mode 'points' gerendert: die Route platziert die Gruppe
   * ausschließlich in diesem Zweig — bei 'direct' und 'average' entfällt der
   * gesamte Bereich (dort existiert kein Umrechnungsschlüssel).
   *
   * Drop-over (Popover, Klick auf den Trigger): zeigt den Notenschlüssel
   * (grade-key-table) zum Nachschlagen. Die Trigger bilden eine ButtonGroup:
   * Haupt-Button öffnet das Drop-over, der zweite Button ist ein TOGGLE für das
   * Notenschlüssel-Panel (Icon panel-right-open beim geschlossenen,
   * panel-right-close beim offenen Panel) — öffnet/schließt das Panel neben der
   * Punktetabelle (bzw. das Sheet bei schmalem Fenster) ohne Drop-over. Der
   * Trigger zeigt den Panel-Status als Active-State (secondary).
   * Der Adjuster steht immer vollständig im Notenschlüssel-Panel
   * (grade-key-panel.svelte), nicht hier.
   */
  let {
    /** Zeilen der Notenschlüssel-Tabelle (beste Note zuerst). */
    rows,
    /** Summe der Aufgaben-Maxima (Nenner für die Prozent-/Punkte-Spalte der
     *  Notenschlüssel-Tabelle im Drop-over). */
    tasksMaxSum,
    /** Ob das Notenschlüssel-Panel gerade offen ist (Toggle zeigt Active-State + Icon). */
    panelOpen,
    /** Toggle im ButtonGroup: Panel (Aside bzw. Sheet) öffnen/schließen. */
    onTogglePanel,
  }: {
    rows: GradeKeyTableRow[];
    tasksMaxSum: number;
    panelOpen: boolean;
    onTogglePanel: () => void;
  } = $props();

  // Drop-over (Popover) Offen-Zustand — reine UI, kein Persistieren.
  let dropOverOpen = $state(false);
</script>

<div>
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
