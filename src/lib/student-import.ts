/**
 * Reiner Parser für den Schüler-Listenimport (Bulk-Import).
 * Läuft clientseitig in der Klasse-Seite und als Unit-Test-Ziel (node --test).
 */

/** Ein geparster Eintrag der eingefügten Liste; `valid=false` bei fehlerhafter Zeile. */
export interface ParsedStudent {
  firstName: string;
  lastName: string;
  line: string;
  valid: boolean;
}

/**
 * Zerlegt den Text in Einheiten (Zeilen bzw. bei "comma" zusätzlich kommagetrennt),
 * trimmt sie und ignoriert Leerzeilen. Jede Einheit wird am Namens-Trennzeichen in
 * Vorname/Nachname geteilt:
 * - surnameFirst=false (Standard): Split am ersten Whitespace — erster Teil Vorname,
 *   Rest Nachname (damit mehrteilige Nachnamen funktionieren).
 * - surnameFirst=true: Split am letzten Whitespace — letztes Wort Vorname, alles davor
 *   Nachname (damit z. B. „van der Berg Max“ korrekt als Max van der Berg erkannt wird).
 * Einheiten ohne Whitespace sind in beiden Modi ungültig (`valid=false`).
 */
export function parseStudentList(text: string, separator: string, surnameFirst: boolean): ParsedStudent[] {
  const units =
    separator === "comma" ? text.split("\n").flatMap((line) => line.split(",")) : text.split("\n");
  const parsed: ParsedStudent[] = [];
  for (const raw of units) {
    const line = raw.trim();
    if (!line) continue;
    // Position des trennenden Whitespace: erstes (Standard) bzw. letztes (Nachname zuerst).
    const splitAt = surnameFirst ? line.search(/\s[^\s]*$/) : line.search(/\s/);
    if (splitAt <= 0) {
      parsed.push({ firstName: "", lastName: "", line, valid: false });
    } else if (surnameFirst) {
      parsed.push({
        firstName: line.slice(splitAt).trim(),
        lastName: line.slice(0, splitAt).trim(),
        line,
        valid: true,
      });
    } else {
      parsed.push({
        firstName: line.slice(0, splitAt),
        lastName: line.slice(splitAt).trim(),
        line,
        valid: true,
      });
    }
  }
  return parsed;
}
