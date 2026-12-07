/**
 * Zentrales Namensformat für Schüler — Anzeige und Sortiermodus hängen zusammen.
 *
 * Wiederverwendbar über die Leistungs-Detailansicht hinaus (z. B. später
 * Klassenübersicht); die Sortierung selbst liegt in sortStudents.ts.
 */

/** Anzeigemodus: "firstLast" = „Anna Berg", "lastFirst" = „Berg, Anna". */
export type NameDisplayMode = "firstLast" | "lastFirst";

/** Minimale Form eines Schülers für die Namensanzeige. */
export interface StudentName {
  first_name: string;
  last_name: string;
}

/** Rendert den Namen im gewählten Format — keine String-Verkettung in Komponenten. */
export function formatStudentName<T extends StudentName>(student: T, mode: NameDisplayMode): string {
  return mode === "firstLast"
    ? `${student.first_name} ${student.last_name}`
    : `${student.last_name}, ${student.first_name}`;
}
