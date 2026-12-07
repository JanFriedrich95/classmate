/**
 * Gemeinsame Sortierung von Schülerlisten nach deutscher Collation.
 *
 * `localeCompare` mit Locale "de" sortiert Umlaute wie ihre Grundbuchstaben
 * (Ä wie A, Ö wie O, Ü wie U; ß wie ss) — im Gegensatz zur binären
 * Codepoint-Sortierung (Array.sort() auf dem rohen String oder SQLite
 * `ORDER BY ... COLLATE NOCASE`, das nur ASCII faltet und „Ö“ daher nach „Z"
 * einsortiert). Das Rust-Backend liefert die Datensätze deshalb nur mit einer
 * deterministischen Basis-Reihenfolge; die fachliche Sortierung geschieht
 * ausschließlich hier im Frontend.
 *
 * Sortierschlüssel: je nach Namensmodus (siehe NameDisplayMode in student-name.ts)
 * „lastFirst“: Nachname, dann Vorname — „firstLast“: Vorname, dann Nachname
 * (jeweils case-insensitive).
 */

// Import mit .ts-Endung (statt .js), damit `pnpm test` das File direkt mit Node laden kann
// (Type-Stripping löst .js nicht auf .ts auf; allowImportingTsExtensions erlaubt es im TS-Check).
import { type NameDisplayMode, type StudentName } from "./student-name.ts";

export type { NameDisplayMode, StudentName } from "./student-name.ts";

/** Vergleicht zwei Schüler im gewählten Namensmodus (deutsche Collation). */
export function compareStudents<T extends StudentName>(
  a: T,
  b: T,
  mode: NameDisplayMode = "lastFirst",
): number {
  const primary = mode === "firstLast" ? "first_name" : "last_name";
  const secondary = mode === "firstLast" ? "last_name" : "first_name";
  return (
    a[primary].localeCompare(b[primary], "de", { sensitivity: "base" }) ||
    a[secondary].localeCompare(b[secondary], "de", { sensitivity: "base" })
  );
}

/** Liefert eine Kopie des Arrays, im gewählten Namensmodus sortiert (Original bleibt unverändert). */
export function sortStudents<T extends StudentName>(
  students: readonly T[],
  mode: NameDisplayMode = "lastFirst",
): T[] {
  return [...students].sort((a, b) => compareStudents(a, b, mode));
}

/** Vergleicht zwei Schüler nach Nachname, dann Vorname (deutsche Collation). */
export function compareStudentsByName<T extends StudentName>(a: T, b: T): number {
  return compareStudents(a, b, "lastFirst");
}

/** Liefert eine Kopie des Arrays, nach Nachname/Vorname sortiert (Original bleibt unverändert). */
export function sortStudentsByName<T extends StudentName>(students: readonly T[]): T[] {
  return sortStudents(students, "lastFirst");
}
