/**
 * Unit-Tests für den Schüler-Listenimport-Parser (student-import.ts).
 * Laufen mit dem Node-Built-in-Testrunner: pnpm test (node --test "src/lib/*.test.ts").
 */
import { NAME_DELIMITER, parseStudentList } from "./student-import.ts";

let failures = 0;

function ok(name: string, cond: boolean): void {
  if (!cond) {
    failures++;
    console.error(`FAIL: ${name}`);
  }
}

function eq<T>(name: string, actual: T, expected: T): void {
  if (actual !== expected) {
    failures++;
    console.error(`FAIL: ${name} — expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

function firstOf(text: string, separator: string, surnameFirst: boolean) {
  const parsed = parseStudentList(text, separator, surnameFirst);
  eq(`Anzahl Einträge für ${JSON.stringify(text)}`, parsed.length, 1);
  return parsed[0];
}

// --- Standardmodus (surnameFirst=false): Split am ersten Whitespace ---

const stdSimple = firstOf("Lena Hoffmann", "newline", false);
eq("Standard: Vorname", stdSimple.firstName, "Lena");
eq("Standard: Nachname", stdSimple.lastName, "Hoffmann");
ok("Standard: gültig", stdSimple.valid);

const stdMultiSurname = firstOf("Lena van der Berg", "newline", false);
eq("Standard mehrteiliger Nachname: Vorname", stdMultiSurname.firstName, "Lena");
eq("Standard mehrteiliger Nachname: Nachname", stdMultiSurname.lastName, "van der Berg");
ok("Standard mehrteiliger Nachname: gültig", stdMultiSurname.valid);

// --- Umgekehrter Modus (surnameFirst=true): Split am letzten Whitespace ---

const revSimple = firstOf("Hoffmann Lena", "newline", true);
eq("Umgekehrt: Vorname", revSimple.firstName, "Lena");
eq("Umgekehrt: Nachname", revSimple.lastName, "Hoffmann");
ok("Umgekehrt: gültig", revSimple.valid);

const revVanDerBerg = firstOf("van der Berg Max", "newline", true);
eq("Umgekehrt van der Berg: Vorname", revVanDerBerg.firstName, "Max");
eq("Umgekehrt van der Berg: Nachname", revVanDerBerg.lastName, "van der Berg");
ok("Umgekehrt van der Berg: gültig", revVanDerBerg.valid);

// --- Zeilen ohne Whitespace sind in beiden Modi ungültig ---

const noWsStd = firstOf("Mustermann", "newline", false);
ok("ohne Whitespace, Standard: ungültig", !noWsStd.valid);
eq("ohne Whitespace, Standard: Zeile bleibt erhalten", noWsStd.line, "Mustermann");

const noWsRev = firstOf("Mustermann", "newline", true);
ok("ohne Whitespace, umgekehrt: ungültig", !noWsRev.valid);

// --- Leerzeilen werden ignoriert, beide Trennzeichenmodi ---

const withEmpty = parseStudentList("\nLena Hoffmann\n\n  \nJonas Weber\n", "newline", false);
eq("Leerzeilen ignoriert (newline): Anzahl", withEmpty.length, 2);
eq("Leerzeilen ignoriert (newline): erster Vorname", withEmpty[0].firstName, "Lena");
eq("Leerzeilen ignoriert (newline): zweiter Nachname", withEmpty[1].lastName, "Weber");

const commaParsed = parseStudentList("Hoffmann Lena, Weber Jonas", "comma", true);
eq("Komma-Modus: Anzahl", commaParsed.length, 2);
eq("Komma-Modus umgekehrt: erster Vorname", commaParsed[0].firstName, "Lena");
eq("Komma-Modus umgekehrt: erster Nachname", commaParsed[0].lastName, "Hoffmann");
eq("Komma-Modus umgekehrt: zweiter Vorname", commaParsed[1].firstName, "Jonas");
eq("Komma-Modus umgekehrt: zweiter Nachname", commaParsed[1].lastName, "Weber");

// Komma trennt nur Einträge, nicht Vorname und Nachname: "Mustermann, Max" wird zu zwei
// (jeweils ungültigen) Einheiten — das Komma landet nicht im Nachnamen.
const commaOneUnit = parseStudentList("Mustermann, Max", "comma", false);
eq("Komma ist kein Namens-Trenner: zwei Einheiten", commaOneUnit.length, 2);
ok("Komma ist kein Namens-Trenner: beide ungültig", commaOneUnit.every((s) => !s.valid));

// --- Optionales Namens-Trennzeichen „/“ (NAME_DELIMITER) ---

eq("NAME_DELIMITER ist /", NAME_DELIMITER, "/");

// Genau ein „/“: Split daran, unabhängig vom Whitespace; Standardmodus links = Vorname.
const delStd = firstOf(`Max${NAME_DELIMITER}van der Berg`, "newline", false);
eq("Trennzeichen Standard: Vorname", delStd.firstName, "Max");
eq("Trennzeichen Standard: Nachname", delStd.lastName, "van der Berg");
ok("Trennzeichen Standard: gültig (auch ohne Whitespace)", delStd.valid);

// Umgekehrter Modus: links = Nachname, rechts = Vorname.
const delRev = firstOf(`van der Berg${NAME_DELIMITER}Max`, "newline", true);
eq("Trennzeichen umgekehrt: Vorname", delRev.firstName, "Max");
eq("Trennzeichen umgekehrt: Nachname", delRev.lastName, "van der Berg");
ok("Trennzeichen umgekehrt: gültig", delRev.valid);

// Leerzeichen um das „/“ werden getrimmt.
const delSpaces = firstOf(`Max ${NAME_DELIMITER} van der Berg`, "newline", false);
eq("Trennzeichen mit Leerzeichen: Vorname", delSpaces.firstName, "Max");
eq("Trennzeichen mit Leerzeichen: Nachname", delSpaces.lastName, "van der Berg");

// Mehr als ein „/“ pro Eintrag: fehlerhaft mit Reason.
const delTwice = firstOf("Mustermann/Max/Extra", "newline", false);
ok("zwei Trennzeichen: ungültig", !delTwice.valid);
ok("zwei Trennzeichen: Reason vorhanden", typeof delTwice.reason === "string" && delTwice.reason.includes(NAME_DELIMITER));

// Leere Seite neben dem „/“: fehlerhaft.
const delEmptyLeft = firstOf(`${NAME_DELIMITER}Max`, "newline", false);
ok("„/“ ohne linken Teil: ungültig", !delEmptyLeft.valid);
const delEmptyRight = firstOf(`Max${NAME_DELIMITER}`, "newline", false);
ok("„/“ ohne rechten Teil: ungültig", !delEmptyRight.valid);

// Komma bleibt Eintragstrenner, „/“ trennt nur Vor-/Nachname innerhalb eines Eintrags.
const delComma = parseStudentList(`Mustermann/Max, Weber/Jonas`, "comma", false);
eq("Komma + Trennzeichen: Anzahl", delComma.length, 2);
ok("Komma + Trennzeichen: beide gültig", delComma.every((s) => s.valid));
eq("Komma + Trennzeichen: erster Vorname", delComma[0].firstName, "Mustermann");
eq("Komma + Trennzeichen: erster Nachname", delComma[0].lastName, "Max");
eq("Komma + Trennzeichen: zweiter Vorname", delComma[1].firstName, "Weber");
eq("Komma + Trennzeichen: zweiter Nachname", delComma[1].lastName, "Jonas");

// „/“ schlägt Whitespace: auch bei vorhandenem Whitespace entscheidet das „/“.
const delOverridesWs = firstOf(`Lena Hoffmann${NAME_DELIMITER}Beispiel`, "newline", false);
eq("Trennzeichen schlägt Whitespace: Vorname", delOverridesWs.firstName, "Lena Hoffmann");
eq("Trennzeichen schlägt Whitespace: Nachname", delOverridesWs.lastName, "Beispiel");

if (failures > 0) {
  throw new Error(`student-import: ${failures} Check(s) fehlgeschlagen`);
}
console.log("student-import.test.ts: alle Checks ok");
