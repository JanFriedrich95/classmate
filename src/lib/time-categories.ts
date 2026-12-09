/**
 * Hilfsfunktionen für die konfigurierbaren Zeiterfassungs-Kategorien
 * (time_categories, Migration 0019) — ohne DOM-Abhängigkeiten, damit sie per
 * Node-Testrunner (pnpm test) prüfbar sind.
 *
 * Die Kategorien kommen aus listTimeCategories() in ID-Reihenfolge. Namen werden per
 * ID nachgeschlagen; die Farbe wird pro Kategorie aus einer Palette nach Position in der
 * ID-sortierten Liste zugewiesen (zyklisch, falls mehr Kategorien als Palettentöne) —
 * dadurch ist die Zuweisung stabil über Sessions, solange die ID-Reihenfolge gleich bleibt.
 */

import type { TimeCategory } from "./ipc.js";

// ---------- Palette ----------

/**
 * Farbtöne der Kategorien-Palette: die ersten sechs entsprechen exakt den bisherigen
 * Festwert-Kategorien (Seed-IDs 1..6, Migration 0019), plus vier reservierte weitere.
 * Zyklische Zuweisung bei mehr Kategorien als Tönen (siehe categoryTone).
 */
export const CATEGORY_TONES = [
  "blue",
  "violet",
  "emerald",
  "amber",
  "rose",
  "cyan",
  "orange",
  "lime",
  "green",
  "pink",
] as const;

export type CategoryTone = (typeof CATEGORY_TONES)[number];

/** Chart-Farben (Tailwind-500-Shades) je Ton — identisch zur CSS-Skala in app.css. */
export const CATEGORY_TONE_HEX: Record<CategoryTone, string> = {
  blue: "#3b82f6",
  violet: "#8b5cf6",
  emerald: "#10b981",
  amber: "#f59e0b",
  rose: "#f43f5e",
  cyan: "#06b6d4",
  orange: "#ea580c",
  lime: "#65a30d",
  green: "#16a34a",
  pink: "#db2777",
};

// ---------- Lookups ----------

/** Anzeigename einer Kategorie-ID; unbekannte ID (sollte nicht vorkommen) -> „—“. */
export function categoryName(categories: TimeCategory[], categoryId: number): string {
  return categories.find((c) => c.id === categoryId)?.name ?? "—";
}

/**
 * Farbton einer Kategorie: Position in der ID-sortierten Kategorieliste, zyklisch auf
 * die Palette gemappt (mehr Kategorien als Töne -> Palette beginnt von vorn).
 */
export function categoryTone(categories: TimeCategory[], categoryId: number): CategoryTone {
  const index = categories.findIndex((c) => c.id === categoryId);
  const position = index === -1 ? 0 : index;
  return CATEGORY_TONES[position % CATEGORY_TONES.length];
}

/** Chart-Farbe (Hex) einer Kategorie-ID. */
export function categoryChartColor(categories: TimeCategory[], categoryId: number): string {
  return CATEGORY_TONE_HEX[categoryTone(categories, categoryId)];
}
