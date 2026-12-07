// PDF-Export der Leistungs-Detailansicht (/assessments/[id]) — analog zum Score-Export
// ($lib/score-export.ts): save()-Dialog (Default leistung-<slug>-<datum>.pdf) → Rust-Command
// export_exam_pdf (Typst rendert in-process direkt zu PDF, alle Daten in einem Durchgang
// aus dem Backend) → openPath im Standard-PDF-Viewer (Best-Effort — schlägt das Öffnen fehl,
// bleibt der Export selbst erfolgreich).

import { save } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { appSettings } from "$lib/app-settings.svelte.js";
import {
  errorMessage,
  exportExamPdf,
  type NameDisplayMode,
} from "$lib/ipc";
import { slug, stichtagIso, type ScoreExportStatus } from "$lib/score-export.js";

export type { ScoreExportStatus } from "$lib/score-export.js";
export type { NameDisplayMode } from "$lib/ipc";

/** Default-Dateiname mit Zeitstempel, z. B. leistung-klausur-10a-2026-11-29.pdf. */
export function defaultExamFileName(stem: string, now = new Date()): string {
  const p = (n: number) => String(n).padStart(2, "0");
  return `leistung-${slug(stem)}-${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}.pdf`;
}

/**
 * Startet den PDF-Export der Leistungs-Detailansicht: Datei-Dialog (Default
 * `leistung-<slug>-<datum>.pdf`) → Rust-Command export_exam_pdf → Datei über
 * tauri-plugin-opener öffnen (Best-Effort).
 *
 * `nameMode` ist das aktuell gewählte Namensformat und `studentOrder` die aktuell in der UI
 * angezeigte Reihenfolge der Schüler-IDs (sortStudents, deutsche Collation) — das PDF
 * übernimmt beides 1:1, damit Namen und Sortierung exakt der Detailansicht entsprechen.
 *
 * Liefert null, wenn der Nutzer den Datei-Dialog abbricht; sonst einen Inline-Status
 * (Erfolg mit Pfad oder Fehlermeldung) — wie der Score-Export.
 */
export async function exportExam(
  examId: number,
  stem: string,
  nameMode: NameDisplayMode,
  studentOrder: number[],
): Promise<ScoreExportStatus | null> {
  const target = await save({
    defaultPath: defaultExamFileName(stem),
    filters: [{ name: "PDF-Dokument", extensions: ["pdf"] }],
  });
  if (!target) return null; // Dialog abgebrochen
  let res;
  try {
    res = await exportExamPdf(
      target,
      examId,
      nameMode,
      studentOrder,
      appSettings.colorGrades,
      stichtagIso(),
    );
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
