<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import PrinterIcon from "@lucide/svelte/icons/printer";
  import {
    exportScore,
    type ScoreExportStatus,
    type ScoreExportVariant,
    type TermFilter,
  } from "$lib/score-export.js";

  /**
   * Button „PDF exportieren“ für die Score-Seiten: save()-Dialog → Rust-Command
   * export_score_pdf (Typst rendert in-process direkt zu PDF — siehe
   * $lib/score-export.ts). `status` ist bindable, damit die Seite die Inline-
   * Meldung (Erfolg mit Pfad / Fehler) wie ihre übrigen Fehlermeldungen rendern kann.
   */
  let {
    variant,
    id,
    stem,
    showComments,
    term = null,
    status = $bindable(null),
  }: {
    variant: ScoreExportVariant;
    /** Klassen-ID (variant "class") bzw. Schüler-ID (variant "student"). */
    id: number;
    /** Basis für den Default-Dateinamen (Klassen- bzw. Schülername). */
    stem: string;
    /** Aktueller Zustand des Kommentar-Toggles — wird 1:1 in den Export übernommen. */
    showComments: boolean;
    /** Aktuell gewählter Halbjahres-Filter („hj1“/„hj2“ | null) — wird 1:1 übernommen. */
    term?: TermFilter | null;
    status?: ScoreExportStatus | null;
  } = $props();

  let busy = $state(false);

  async function handle() {
    if (busy) return;
    busy = true;
    status = null;
    try {
      status = await exportScore(variant, id, stem, showComments, term);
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
    ? "Klassen-Score als PDF exportieren"
    : "Schüler-Score als PDF exportieren"}
>
  <PrinterIcon />
  PDF exportieren
</Button>
