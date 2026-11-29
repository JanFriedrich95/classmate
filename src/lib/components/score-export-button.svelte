<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import PrinterIcon from "@lucide/svelte/icons/printer";
  import {
    exportScore,
    type ScoreExportStatus,
    type ScoreExportVariant,
  } from "$lib/score-export.js";

  /**
   * Button „PDF exportieren“ für die Score-Seiten. Wählt automatisch den verfügbaren
   * Pfad (Druckdialog unter WebView2/Windows, sonst HTML-Datei-Export + Browser —
   * siehe $lib/score-export.ts). `status` ist bindable, damit die Seite die Inline-
   * Meldung (Erfolg mit Pfad / Fehler) wie ihre übrigen Fehlermeldungen rendern kann.
   */
  let {
    variant,
    id,
    stem,
    showComments,
    status = $bindable(null),
  }: {
    variant: ScoreExportVariant;
    /** Klassen-ID (variant "class") bzw. Schüler-ID (variant "student"). */
    id: number;
    /** Basis für den Default-Dateinamen (Klassen- bzw. Schülername). */
    stem: string;
    /** Aktueller Zustand des Kommentar-Toggles — wird 1:1 in den Export übernommen. */
    showComments: boolean;
    status?: ScoreExportStatus | null;
  } = $props();

  let busy = $state(false);

  async function handle() {
    if (busy) return;
    busy = true;
    status = null;
    try {
      status = await exportScore(variant, id, stem, showComments);
    } finally {
      busy = false;
    }
  }
</script>

<Button
  variant="outline"
  size="sm"
  disabled={busy}
  onclick={() => void handle()}
  title={variant === "class"
    ? "Klassen-Score als PDF drucken bzw. als HTML exportieren"
    : "Schüler-Score als PDF drucken bzw. als HTML exportieren"}
>
  <PrinterIcon />
  PDF exportieren
</Button>
