/**
 * Reiner Parser für den Schüler-Listenimport (Bulk-Import).
 * Läuft clientseitig in der Klasse-Seite und als Unit-Test-Ziel (node --test).
 */

/**
 * Festes optionales Namens-Trennzeichen: trennt Vor- und Nachname innerhalb eines
 * Eintrags („Max/van der Berg“). Kommt in Namen praktisch nicht vor und kollidiert
 * nicht mit dem Eintragstrenner (Zeile bzw. Komma). Pro Eintrag ist höchstens ein
 * Vorkommen erlaubt, sonst ist die Zeile fehlerhaft.
 */
export const NAME_DELIMITER = "/";

/** Ein geparster Eintrag der eingefügten Liste; `valid=false` bei fehlerhafter Zeile. */
export interface ParsedStudent {
  firstName: string;
  lastName: string;
  line: string;
  valid: boolean;
  /** Grund bei `valid=false` (z. B. mehr als ein Namens-Trennzeichen). */
  reason?: string;
}

/**
 * Zerlegt den Text in Einheiten (Zeilen bzw. bei "comma" zusätzlich kommagetrennt),
 * trimmt sie und ignoriert Leerzeilen. Pro Einheit gilt:
 * - Genau ein NAME_DELIMITER („/“): Split daran — linker/rechter Teil je nach Modus
 *   Vorname bzw. Nachname (surnameFirst=false: links Vorname; true: links Nachname).
 *   Beide Seiten müssen nicht-leer sein.
 * - Kein „/“: Split am Whitespace — surnameFirst=false am ersten Whitespace (erster
 *   Teil Vorname, Rest Nachname), surnameFirst=true am letzten Whitespace (letztes
 *   Wort Vorname, alles davor Nachname).
 * - Mehr als ein „/“ oder Einheit ohne Whitespace und ohne „/“: fehlerhaft (`valid=false`).
 */
export function parseStudentList(text: string, separator: string, surnameFirst: boolean): ParsedStudent[] {
  const units =
    separator === "comma" ? text.split("\n").flatMap((line) => line.split(",")) : text.split("\n");
  const parsed: ParsedStudent[] = [];
  for (const raw of units) {
    const line = raw.trim();
    if (!line) continue;
    const delimiterCount = line.split(NAME_DELIMITER).length - 1;
    if (delimiterCount > 1) {
      parsed.push({
        firstName: "",
        lastName: "",
        line,
        valid: false,
        reason: `mehr als ein „${NAME_DELIMITER}“ — nur eines pro Eintrag erlaubt`,
      });
      continue;
    }
    if (delimiterCount === 1) {
      const at = line.indexOf(NAME_DELIMITER);
      const left = line.slice(0, at).trim();
      const right = line.slice(at + 1).trim();
      if (!left || !right) {
        parsed.push({
          firstName: "",
          lastName: "",
          line,
          valid: false,
          reason: `„${NAME_DELIMITER}“ ohne Vor- bzw. Nachname`,
        });
        continue;
      }
      parsed.push(
        surnameFirst
          ? { firstName: right, lastName: left, line, valid: true }
          : { firstName: left, lastName: right, line, valid: true },
      );
      continue;
    }
    // Kein Namens-Trennzeichen: Whitespace-Regeln (erstes bzw. letztes Whitespace).
    const splitAt = surnameFirst ? line.search(/\s[^\s]*$/) : line.search(/\s/);
    if (splitAt <= 0) {
      parsed.push({
        firstName: "",
        lastName: "",
        line,
        valid: false,
        reason: "kein Name trennbar (kein Whitespace, kein „" + NAME_DELIMITER + "“)",
      });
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
