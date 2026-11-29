// Gemeinsame Farb-Utility für das Farbsystem (Migration 0010). Spiegelt COLOR_PALETTE in
// src-tauri/src/commands/mod.rs — beide Listen müssen identisch bleiben (Test im Backend
// gegen die Palette, diese Datei ist die einzige Quelle im Frontend).

/** Feste Palette für Fach- und Klassenfarben (kein freier Color-Picker, Kontraste kontrollierbar). */
export const COLOR_PALETTE: string[] = [
  "#e11d48", // rot
  "#ea580c", // orange
  "#d97706", // amber
  "#65a30d", // lime
  "#16a34a", // grün
  "#0d9488", // teal
  "#0284c7", // hellblau
  "#2563eb", // blau
  "#7c3aed", // violett
  "#db2777", // pink
];

/** Prüft ein Hex-Farbcode im Format #RRGGBB (Case-insensitiv). */
export function isValidHexColor(color: string): boolean {
  return /^#[0-9a-fA-F]{6}$/.test(color.trim());
}

/**
 * EFFEKTIVE Klassenfarbe — die EINZIGE Auflösungsstelle für `class_color ?? subject_color`.
 * Überall dort nutzen, wo die Farbe einer Klasse angezeigt wird (Sidebar, Karten, Badges,
 * Score-Köpfe, Archiv): Klassen-Override, sonst Fachfarbe des zugeordneten Fachs.
 */
export function effectiveClassColor(
  classColor: string | null | undefined,
  subjectColor: string,
): string {
  return classColor ?? subjectColor;
}
