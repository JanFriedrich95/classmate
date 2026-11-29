// PDF-Export der Score-Seiten (Stufe 2) — Orchestrierung der beiden Pfade.
//
// Diagnose window.print() in der laufenden App (Anforderung 0, gegen offizielle
// Quellen geprüft, siehe auch README):
// - Windows (WebView2/Chromium): window.print() öffnet den Druckdialog des WebView
//   inklusive „Als PDF speichern“ (Microsoft: WebView2Feedback#42 — „you can use
//   window.print. WebView opens the same printing prompt“). → Plan A (Print-CSS).
// - Linux (WebKitGTK via Wry): window.print() ist ein No-Op. WebKitGTK koppelt den
//   JS-Aufruf nicht an eine Druckoperation; der Embedder müsste host-seitig
//   webkit_web_view_print()/WebKitPrintOperation aufrufen (WebKitGTK-API; siehe
//   wry-PR #1317 „Add API to allow print options“ und tauri#3066). Wry/Tauri v2
//   reicht das nicht an JS durch. → Plan B (HTML-Datei-Export + Druck im Browser).
// - macOS (WKWebView): window.print() funktioniert (wry-PR #236) — kein Ziel-OS
//   dieser App, fällt aber unter „nicht WebView2“ und landet sicher bei Plan B.
//
// Laufzeit-Erkennung: window.chrome.webview existiert nur in WebView2 (Windows).
// Plan A = window.print() mit dem Print-CSS aus app.css (Sidebar/Chrome ausgeblendet,
// A4, Kopf-/Fußzeile je Seite, Kommentar-Toggle wie in der Ansicht). Plan B = Datei-Dialog
// (Default-Name mit Zeitstempel) → Rust-Command export_score_html → openPath im
// Standard-Browser; der Nutzer druckt dort als PDF.

import { save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { appSettings } from "$lib/app-settings.svelte.js";
import { errorMessage, exportScoreHtml, type ScoreExportVariant } from "$lib/ipc";

export type { ScoreExportVariant } from "$lib/ipc";

/** Inline-Statusmeldung des Export-Buttons (Erfolg mit Pfad, Fehler mit Ursache). */
export interface ScoreExportStatus {
  kind: "success" | "error";
  text: string;
}

/**
 * true, wenn das laufende WebView window.print() mit Druckdialog unterstützt.
 * WebView2 (Windows) exponiert window.chrome.webview; WebKitGTK (Linux) nicht —
 * dort ist window.print() ein No-Op (siehe Modul-Kommentar).
 */
export function printSupported(): boolean {
  const w = window as unknown as { chrome?: { webview?: unknown } };
  return typeof w.chrome?.webview !== "undefined";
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

/** Default-Dateiname mit Zeitstempel, z. B. score-11a-2026-11-29.html. */
export function defaultScoreFileName(stem: string, now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `score-${slug(stem)}-${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}.html`;
}

/**
 * Startet den PDF-Export einer Score-Seite. Wählt automatisch den verfügbaren Pfad:
 * Plan A (window.print(), WebView2/Windows) oder Plan B (HTML-Datei via Datei-Dialog +
 * export_score_html + Öffnen im Standard-Browser, z. B. WebKitGTK/Linux).
 *
 * `stem` ist die Basis für den Default-Dateinamen (Klassen- bzw. Schülername).
 * `showComments` ist der aktuelle Zustand des Kommentar-Toggles — der Export enthält
 * genau das, was in der Ansicht sichtbar ist.
 *
 * Liefert null, wenn der Nutzer den Datei-Dialog abbricht oder Plan A direkt druckt;
 * sonst einen Inline-Status (Erfolg mit Pfad oder Fehlermeldung).
 */
export async function exportScore(
  variant: ScoreExportVariant,
  id: number,
  stem: string,
  showComments: boolean,
): Promise<ScoreExportStatus | null> {
  if (printSupported()) {
    // Plan A: Druckdialog des WebView (Print-CSS siehe app.css). "Als PDF speichern"
    // ist dort als Ziel wählbar.
    window.print();
    return null;
  }
  // Plan B: HTML-Datei exportieren und im Standard-Browser öffnen.
  const target = await save({
    defaultPath: defaultScoreFileName(stem),
    filters: [{ name: "HTML-Dokument", extensions: ["html"] }],
  });
  if (!target) return null; // Dialog abgebrochen
  try {
    const res = await exportScoreHtml(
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
      text: `HTML exportiert nach ${res.path} und im Browser geöffnet — dort über „Drucken“ als PDF speichern.`,
    };
  } catch (e) {
    return { kind: "error", text: `Export fehlgeschlagen: ${errorMessage(e)}` };
  }
}
