// PDF-Export der Klassenübersicht (Notenübersicht Fach · Klasse) — analog zu
// score-export.ts/exam-export.ts: save()-Dialog (Default notenuebersicht-<slug>-<datum>.pdf)
// → Rust-Command export_class_pdf (Typst rendert in-process direkt zu PDF, Template
// src-tauri/templates/klassenuebersicht.typ) → openPath im Standard-PDF-Viewer (Best-Effort —
// schlägt das Öffnen fehl, bleibt der Export selbst erfolgreich).

import { save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { appSettings } from "$lib/app-settings.svelte.js";
import { errorMessage, exportClassPdf } from "$lib/ipc";
import { slug, type ScoreExportStatus } from "$lib/score-export.js";

export type { ScoreExportStatus } from "$lib/score-export.js";

/** Default-Dateiname mit Zeitstempel, z. B. notenuebersicht-10a-2026-12-17.pdf. */
export function defaultClassFileName(stem: string, now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `notenuebersicht-${slug(stem)}-${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}.pdf`;
}

/**
 * Startet den PDF-Export der Notenübersicht einer Klasse: Datei-Dialog (Default
 * `notenuebersicht-<slug>-<datum>.pdf`) → Rust-Command export_class_pdf → Datei über
 * tauri-plugin-opener öffnen (Best-Effort).
 *
 * `stem` ist die Basis für den Default-Dateinamen (Klassenname). Namensformat und
 * Farb-Toggle kommen aus den App-Einstellungen (wie die Klassenansicht selbst).
 *
 * Liefert null, wenn der Nutzer den Datei-Dialog abbricht; sonst einen Inline-Status
 * (Erfolg mit Pfad oder Fehlermeldung) — wie der Score-Export.
 */
export async function exportClassOverview(
  classId: number,
  stem: string,
): Promise<ScoreExportStatus | null> {
  const target = await save({
    defaultPath: defaultClassFileName(stem),
    filters: [{ name: "PDF-Dokument", extensions: ["pdf"] }],
  });
  if (!target) return null; // Dialog abgebrochen
  let res;
  try {
    res = await exportClassPdf(target, classId, appSettings.nameDisplayMode, appSettings.colorGrades);
  } catch (e) {
    return { kind: "error", text: `Export fehlgeschlagen: ${errorMessage(e)}` };
  }
  // Best-Effort: Das automatische Öffnen darf einen erfolgreichen Export nicht als
  // Fehler melden (z. B. opener-Berechtigung „Not allowed to open path …“).
  try {
    await openPath(res.path);
    return {
      kind: "success",
      text: `PDF exportiert nach ${res.path} und geöffnet.`,
    };
  } catch (e) {
    console.warn(`PDF konnte nicht automatisch geöffnet werden: ${errorMessage(e)}`);
    return {
      kind: "success",
      text: `PDF wurde unter ${res.path} gespeichert.`,
    };
  }
}
