/**
 * Parser für die Bulk-Anlage von Aufgaben einer Leistung (Dialog „Mehrere Aufgaben
 * anlegen“ auf /assessments/[id]). Reine Funktion ohne Abhängigkeiten, damit sie per
 * Node-Testrunner (node --test) ohne Bundler geprüft werden kann (siehe
 * exam-task-list.test.ts).
 *
 * Grammatik: eine Aufgabe pro Zeile; Leerzeilen werden übersprungen. Enthält eine Zeile
 * einen Tab, wird am LETZTEN Tab geteilt (links Titel, rechts Punktzahl) — sonst am
 * LETZTEN Whitespace (rechtes Token = Punktzahl, alles davor getrimmt = Titel; Zeile nur
 * mit Zahl -> Aufgabe ohne Titel). Deutsches Komma in der Punktzahl ist erlaubt
 * (gleiche Zahlen-Logik wie parseSchemeValueInput in grading-model.ts); gültig = endlich
 * und > 0 (gespiegelt zu valid_task_max_points im Backend).
 */

/** Ein geparster Eintrag der eingefügten Liste; `valid=false` bei fehlerhafter Zeile. */
export interface ParsedExamTask {
  title: string | null;
  /** Punktzahl; NaN bei ungültiger Zeile (valid=false). */
  maxPoints: number;
  /** Die getrimmte Originalzeile (für die Preview). */
  line: string;
  valid: boolean;
}

/** Parst die Punktzahl: deutsches Komma erlaubt, gültig = endlich und > 0. */
function parseMaxPoints(token: string): number | null {
  const text = token.trim().replace(",", ".");
  if (text === "") return null;
  const value = Number(text);
  if (!Number.isFinite(value) || value <= 0) return null;
  return value;
}

/**
 * Zerlegt den Text in Aufgaben-Zeilen. Ungültige Zeilen (keine gültige Punktzahl) sind
 * mit `valid=false` in der Rückgabe enthalten (Preview), werden beim Import aber
 * übersprungen.
 */
export function parseExamTaskList(text: string): ParsedExamTask[] {
  const parsed: ParsedExamTask[] = [];
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line) continue;
    let titleRaw: string;
    let pointsToken: string;
    const lastTab = line.lastIndexOf("\t");
    if (lastTab >= 0) {
      // Tab gewinnt: Split am letzten Tab.
      titleRaw = line.slice(0, lastTab);
      pointsToken = line.slice(lastTab + 1);
    } else {
      // Sonst Split am letzten Whitespace; Zeile ohne Whitespace = nur Punktzahl.
      const match = /\s(\S+)$/.exec(line);
      if (match) {
        titleRaw = line.slice(0, match.index);
        pointsToken = match[1];
      } else {
        titleRaw = "";
        pointsToken = line;
      }
    }
    const title = titleRaw.trim() || null;
    const maxPoints = parseMaxPoints(pointsToken);
    parsed.push({
      title,
      maxPoints: maxPoints ?? NaN,
      line,
      valid: maxPoints !== null,
    });
  }
  return parsed;
}
