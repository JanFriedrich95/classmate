// Direkter PDF-Export der Score-Seiten (ersetzt window.print()/Print-CSS und den
// früheren HTML-Datei-Export): Der Rust-Command export_score_pdf rendert die Score-Seite
// in-process via Typst direkt zu einer PDF-Datei — identische Ausgabe auf allen
// Plattformen (Windows/WebView2, Linux/WebKitGTK), unabhängig vom App-Theme (Dark Mode).
//
// Ablauf: save()-Dialog (Default score-<slug>-<datum>.pdf) → export_score_pdf → openPath
// im Standard-PDF-Viewer (tauri-plugin-opener).

import { save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { appSettings } from "$lib/app-settings.svelte.js";
import { errorMessage, exportScorePdf, type ScoreExportVariant } from "$lib/ipc";

export type { ScoreExportVariant } from "$lib/ipc";

/** Inline-Statusmeldung des Export-Buttons (Erfolg mit Pfad, Fehler mit Ursache). */
export interface ScoreExportStatus {
  kind: "success" | "error";
  text: string;
}

/** Stichtag als ISO JJJJ-MM-TT (lokale Zeit), wie von dashboardSummary erwartet/validiert. */
export function stichtagIso(now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`;
}

/** Stichtag als TT.MM.JJJJ (lokale Zeit) — Anzeige auf den Score-Seiten. */
export function stichtagDe(now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${p(now.getDate())}.${p(now.getMonth() + 1)}.${now.getFullYear()}`;
}

/** Dateiname-Slug aus einem Namen: „11a“ → „11a“, „Klasse 11 Ä“ → „klasse-11-a“. */
function slug(stem: string): string {
  const slugged = stem
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "") // combining diacritics entfernen
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slugged || "export";
}

/** Default-Dateiname mit Zeitstempel, z. B. score-11a-2026-11-29.pdf. */
export function defaultScoreFileName(stem: string, now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `score-${slug(stem)}-${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}.pdf`;
}

/**
 * Startet den PDF-Export einer Score-Seite: Datei-Dialog (Default `score-<slug>-<datum>.pdf`)
 * → Rust-Command export_score_pdf (Typst → PDF, in-process) → Datei über tauri-plugin-opener
 * öffnen.
 *
 * `stem` ist die Basis für den Default-Dateinamen (Klassen- bzw. Schülername).
 * `showComments` ist der aktuelle Zustand des Kommentar-Toggles — der Export enthält
 * genau das, was in der Ansicht sichtbar ist.
 *
 * Liefert null, wenn der Nutzer den Datei-Dialog abbricht; sonst einen Inline-Status
 * (Erfolg mit Pfad oder Fehlermeldung).
 */
export async function exportScore(
  variant: ScoreExportVariant,
  id: number,
  stem: string,
  showComments: boolean,
): Promise<ScoreExportStatus | null> {
  const target = await save({
    defaultPath: defaultScoreFileName(stem),
    filters: [{ name: "PDF-Dokument", extensions: ["pdf"] }],
  });
  if (!target) return null; // Dialog abgebrochen
  try {
    const res = await exportScorePdf(
      target,
      variant,
      id,
      showComments,
      appSettings.colorGrades,
      stichtagIso(),
    );
    await openPath(res.path);
    return {
      kind: "success",
      text: `PDF exportiert nach ${res.path} und geöffnet.`,
    };
  } catch (e) {
    return { kind: "error", text: `Export fehlgeschlagen: ${errorMessage(e)}` };
  }
}
