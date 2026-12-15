/**
 * Reine KPI-Berechnung der Leistungs-Detailansicht aus den vorhandenen Notenwerten —
 * schema-agnostisch (keine 1-6-/0,25-Annahmen), ohne Tauri-/Svelte-Imports, damit
 * `pnpm test` das File direkt mit Node laden kann.
 *
 * Datenbasis ist die Notenliste der Leistung (r.grade !== null; bei 'points' die Zeilen
 * der Punkte-Übersicht, sonst die grades-Zeilen der Leistung) — dieselbe Quelle wie
 * „Mitgeschrieben" und affectedGrades der Route, damit Fortschritt und Kennzahlen nie
 * auseinanderlaufen. Die Bestehensquote nutzt dieselbe Bestehensgrenze wie der
 * Notenspiegel (schemePassMark: passing_value bzw. konfigurierbarer Fallback in Prozent,
 * Default 50 %).
 */
import { type DistributionScheme, isFailingValue, schemePassMark } from "./grade-distribution.ts";

/** KPI-Block der Leistungs-Detailansicht. */
export interface GradeKpis {
  /** Arithmetisches Mittel der Noten; null ohne erfasste Note. */
  average: number | null;
  /** Median der sortierten Noten (bei gerader Anzahl Mittel der beiden mittleren); null ohne Note. */
  median: number | null;
  /** Anteil der bestandenen Noten (0..=1) an der Bestehensgrenze; null nur ohne erfasste
   *  Note — ohne eigene Grenze (passing_value null) gilt der konfigurierte Fallback. */
  passRate: number | null;
  /** Standardabweichung als Stichprobenschätzer (n-1); null bei weniger als 2 Noten. */
  stdDev: number | null;
  /** Anzahl vorhandener Noten (progress.recorded). */
  recorded: number;
  /** Gesamtzahl der Schüler (progress.total). */
  total: number;
}

/** Rundet kaufmännisch (halbe Werte vom Nullpunkt weg) auf das Schritt-Raster des Schemas. */
function roundToStep(step: number, value: number): number {
  if (!Number.isFinite(step) || step <= 0 || !Number.isFinite(value)) return value;
  return Math.round(value / step) * step;
}

/** Arithmetisches Mittel; null bei leerer Liste. */
function mean(values: readonly number[]): number | null {
  if (values.length === 0) return null;
  const m = values.reduce((a, b) => a + b, 0) / values.length;
  return Number.isFinite(m) ? m : null;
}

/** Median; bei gerader Anzahl Mittel der beiden mittleren Werte; null bei leerer Liste. */
function median(values: readonly number[]): number | null {
  if (values.length === 0) return null;
  const sorted = [...values].sort((a, b) => a - b);
  const n = sorted.length;
  const m = n % 2 === 1 ? sorted[(n - 1) / 2] : (sorted[n / 2 - 1] + sorted[n / 2]) / 2;
  return Number.isFinite(m) ? m : null;
}

/** Standardabweichung als Stichprobenschätzer (n-1); null bei weniger als 2 Werten. */
function sampleStdDev(values: readonly number[]): number | null {
  const n = values.length;
  if (n < 2) return null;
  const m = mean(values);
  if (m === null) return null;
  const ss = values.reduce((acc, v) => acc + (v - m) * (v - m), 0);
  const variance = ss / (n - 1);
  return variance >= 0 && Number.isFinite(variance) ? Math.sqrt(variance) : null;
}

/**
 * Berechnet den KPI-Block aus der Notenliste (`grades`, null = keine Note) und dem
 * Schema der Klasse. `thresholds` sind die (effektiven) Schwellen des Schemas — Basis
 * der Bestehensgrenze im Fallback (Default 50 %, einstellbar über `fallbackPercent`).
 * `total` ist die Schülerzahl der Klasse (Nenner des Erfassungsfortschritts,
 * unabhängig von `grades.length`).
 */
export function computeGradeKpis(
  grades: readonly (number | null)[],
  scheme: DistributionScheme,
  thresholds: readonly { value: number; min_percent: number }[],
  total: number,
  fallbackPercent: number = 50,
): GradeKpis {
  const values = grades
    .filter((g): g is number => g !== null)
    .map((v) => roundToStep(scheme.step, v));
  const pass = schemePassMark(scheme, thresholds, fallbackPercent);
  const passed = values.filter((v) => !isFailingValue(scheme.kind, pass, v)).length;
  return {
    average: mean(values),
    median: median(values),
    passRate: values.length === 0 || pass === null ? null : passed / values.length,
    stdDev: sampleStdDev(values),
    recorded: values.length,
    total,
  };
}
