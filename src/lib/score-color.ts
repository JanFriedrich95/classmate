// Farbskala für Notenwerte (Präsentation only — keine Backend-Logik).
//
// Kernidee: Ein Notenwert wird NICHT einer festen Einzelfarbe zugeordnet, sondern auf eine
// Qualitätsposition von 0..100 innerhalb der Skala des Notenschemas normalisiert. Die Richtung
// kommt aus dem Schema-Kind: 'grade' (kleiner Wert = besser, z. B. 1..6) und 'points' (größerer
// Wert = besser, z. B. 0..15) ergeben dieselbe Skala — eine 1 (grade) und eine 15 (points)
// landen beide auf 100 % (beste Stufe). Daraus wird eine Stufe aus SCORE_COLOR_LEVELS gewählt —
// diskrete Stufen statt nahtlosem Verlauf.
//
// Werte außerhalb der Schema-Skala (z. B. Prozent- oder Punktzahlen) liefern null und werden
// nicht eingefärbt; ebenso null-Werte (fehlende Note, „–“).

import type { GradingScheme } from "$lib/ipc";

/** Für die Farbskala relevante Felder eines Notenschemas. */
export type ScoreScheme = Pick<GradingScheme, "kind" | "min_value" | "max_value">;

/** Eine diskrete Farbstufe der Skala. */
export interface ScoreColorLevel {
  /**
   * Qualitätsposition in Prozent (0..100), ab der diese Stufe greift (inklusive).
   * Die Stufen sind absteigend sortiert: Index 0 = beste Stufe.
   */
  minQuality: number;
  /**
   * Dezente Kennzeichnung für Zellen/Text: Hintergrund mit 10 % Opazität plus Textfarbe
   * (jeweils Light- und Dark-Mode-Variante), damit der Text auf dem farbigen Grund in beiden
   * Modi lesbar bleibt. Keine Vollflächen.
   */
  classes: string;
  /** Nur die Textfarbe der Stufe (ohne Hintergrund) — z. B. für große Zahlen auf Kacheln. */
  textClasses: string;
  /** Solide Füllung für Balken (z. B. Segmente des Notenspiegels), funktioniert in beiden Modi. */
  barClasses: string;
}

/** Anzahl der diskreten Farbstufen (Qualitätsbereich 0..100 wird in gleich breite Stufen geteilt). */
export const SCORE_COLOR_LEVEL_COUNT = 6;

/**
 * Feste Farbrampe grün -> gelb -> rot, beste Stufe zuerst (Index 0 = 100..83,3 %, …, Index 5 =
 * unter 16,7 %). Diese Stufen sind die einzige Quelle für Notenfarben in der App — Änderungen
 * hier wirken überall konsistent. Tailwind-Klassen aus der Standard-Palette (v4), inklusive
 * dark:-Varianten für den Dark-Mode.
 */
export const SCORE_COLOR_LEVELS: readonly ScoreColorLevel[] = [
  {
    minQuality: (100 / SCORE_COLOR_LEVEL_COUNT) * 5,
    classes: "bg-green-500/10 text-green-700 dark:text-green-400",
    textClasses: "text-green-700 dark:text-green-400",
    barClasses: "bg-green-500 dark:bg-green-400",
  },
  {
    minQuality: (100 / SCORE_COLOR_LEVEL_COUNT) * 4,
    classes: "bg-lime-500/10 text-lime-700 dark:text-lime-400",
    textClasses: "text-lime-700 dark:text-lime-400",
    barClasses: "bg-lime-500 dark:bg-lime-400",
  },
  {
    minQuality: (100 / SCORE_COLOR_LEVEL_COUNT) * 3,
    classes: "bg-yellow-500/10 text-yellow-700 dark:text-yellow-400",
    textClasses: "text-yellow-700 dark:text-yellow-400",
    barClasses: "bg-yellow-500 dark:bg-yellow-400",
  },
  {
    minQuality: (100 / SCORE_COLOR_LEVEL_COUNT) * 2,
    classes: "bg-amber-500/10 text-amber-700 dark:text-amber-400",
    textClasses: "text-amber-700 dark:text-amber-400",
    barClasses: "bg-amber-500 dark:bg-amber-400",
  },
  {
    minQuality: (100 / SCORE_COLOR_LEVEL_COUNT) * 1,
    classes: "bg-orange-500/10 text-orange-700 dark:text-orange-400",
    textClasses: "text-orange-700 dark:text-orange-400",
    barClasses: "bg-orange-500 dark:bg-orange-400",
  },
  {
    minQuality: 0,
    classes: "bg-red-500/10 text-red-700 dark:text-red-400",
    textClasses: "text-red-700 dark:text-red-400",
    barClasses: "bg-red-500 dark:bg-red-400",
  },
];

/** Epsilon für Bereichsvergleiche (gegen Fließkomma-Rauschen an den Skalengrenzen). */
const EPS = 1e-9;

/**
 * Normalisiert einen Schema-Wert auf eine Qualitätsposition 0..100 innerhalb der Skala:
 * 100 = bester Wert des Schemas, 0 = schlechtester. Richtung über `kind`:
 * 'grade' -> min_value ist bester Wert, 'points' -> max_value ist bester Wert.
 * Liefert null, wenn der Wert nicht auf der Skala liegt (oder Schema/Wert ungültig sind) —
 * solche Werte (z. B. Prozent, rohe Punktzahlen) sollen nicht eingefärbt werden.
 * Werte innerhalb der Skala (auch Schnitte zwischen Rasterpunkten) werden auf [min, max] geclampt.
 */
export function scoreQualityPercent(value: number, scheme: ScoreScheme): number | null {
  const { kind, min_value, max_value } = scheme;
  if (!Number.isFinite(value) || !Number.isFinite(min_value) || !Number.isFinite(max_value)) {
    return null;
  }
  if (max_value <= min_value) return null;
  if (value < min_value - EPS || value > max_value + EPS) return null;
  const clamped = Math.min(max_value, Math.max(min_value, value));
  const span = max_value - min_value;
  const ratio = kind === "points" ? (clamped - min_value) / span : (max_value - clamped) / span;
  return ratio * 100;
}

/**
 * Index der Farbstufe (0 = beste … SCORE_COLOR_LEVEL_COUNT-1 = schlechteste) für einen
 * Schema-Wert, oder null bei fehlender Note (null) bzw. Wert außerhalb der Skala.
 */
export function scoreColorLevel(value: number | null, scheme: ScoreScheme | null): number | null {
  if (value === null || scheme === null) return null;
  const quality = scoreQualityPercent(value, scheme);
  if (quality === null) return null;
  for (let i = 0; i < SCORE_COLOR_LEVELS.length; i++) {
    if (quality >= SCORE_COLOR_LEVELS[i].minQuality - EPS) return i;
  }
  return SCORE_COLOR_LEVELS.length - 1;
}

/**
 * Tailwind-Klassen (dezente Hinterlegung + Textfarbe) für einen Notenwert/Schnitt gemäß
 * Schema — null, wenn keine Färbung erfolgen soll (fehlende Note, Wert außerhalb der Skala,
 * kein Schema). Dieselbe Funktion färbt eine 1 (grade) und eine 15 (points) gleich grün.
 */
export function scoreColorClass(value: number | null, scheme: ScoreScheme | null): string | null {
  const level = scoreColorLevel(value, scheme);
  return level === null ? null : SCORE_COLOR_LEVELS[level].classes;
}

/**
 * Nur die Textfarbe (ohne dezente Hinterlegung) für einen Notenwert/Schnitt gemäß Schema —
 * für Stellen, an denen kein Hintergrund gewünscht ist (z. B. die Klassenschnitt-Kachel in
 * der Klassenansicht). null wie bei scoreColorClass.
 */
export function scoreColorTextClass(value: number | null, scheme: ScoreScheme | null): string | null {
  const level = scoreColorLevel(value, scheme);
  return level === null ? null : SCORE_COLOR_LEVELS[level].textClasses;
}

/**
 * Solide Balken-Füllung (z. B. Notenspiegel-Segmente) für einen Schema-Wert — null wie bei
 * scoreColorClass. Bei null fällt der Balken auf die Standardfarbe (bg-primary) zurück.
 */
export function scoreColorBarClass(value: number | null, scheme: ScoreScheme | null): string | null {
  const level = scoreColorLevel(value, scheme);
  return level === null ? null : SCORE_COLOR_LEVELS[level].barClasses;
}
