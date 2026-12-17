<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import PrinterIcon from "@lucide/svelte/icons/printer";
  import { exportClassOverview } from "$lib/class-export.js";
  import {
    exportScore,
    type ScoreExportStatus,
    type ScoreExportVariant,
    type TermFilter,
  } from "$lib/score-export.js";

  /**
   * Button „PDF exportieren“ für die Score-Seiten: save()-Dialog → Rust-Command
   * (Typst rendert in-process direkt zu PDF — siehe $lib/score-export.ts bzw.
   * $lib/class-export.ts). `status` ist bindable, damit die Seite die Inline-
   * Meldung (Erfolg mit Pfad / Fehler) wie ihre übrigen Fehlermeldungen rendern kann.
   *
   * variant "class" exportiert die Notenübersicht der Klasse (neues Template
   * klassenuebersicht.typ via export_class_pdf); variant "student" den Schüler-Score
   * via export_score_pdf.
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
    /** Aktueller Zustand des Kommentar-Toggles — wird 1:1 in den Export übernommen (nur "student"). */
    showComments: boolean;
    /** Aktuell gewählter Halbjahres-Filter („hj1“/„hj2“ | null) — wird 1:1 übernommen (nur "student"). */
    term?: TermFilter | null;
    status?: ScoreExportStatus | null;
  } = $props();

  let busy = $state(false);

  async function handle() {
    if (busy) return;
    busy = true;
    status = null;
    try {
      status =
        variant === "class"
          ? await exportClassOverview(id, stem)
          : await exportScore("student", id, stem, showComments, term);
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
    ? "Notenübersicht der Klasse als PDF exportieren"
    : "Schüler-Score als PDF exportieren"}
>
  <PrinterIcon />
  PDF exportieren
</Button>
