// TS-Spiegel der Rust-Logik in src-tauri/src/grading.rs (Soll-Modell für Notenschemata).
// Gleiche Semantik: 'points' inklusive Schwelle (p >= min_percent), 'grade' exklusive
// Schwelle (p > min_percent) — mit Epsilon gegen Fließkomma-Rauschen an Grenzen.

import type { GradingScheme, RoundingMode, SchemeKind } from "$lib/ipc";

/** Epsilon für Schwellenvergleiche (siehe PERCENT_EPS in grading.rs). */
const PERCENT_EPS = 1e-9;

/** Rundet den Prozentwert vor der Schwellenabfrage (BW: aufrunden). */
export function roundPercent(mode: RoundingMode, percent: number): number {
  if (!Number.isFinite(percent)) return percent;
  return mode === "ceil" ? Math.ceil(percent) : percent;
}

/** Prozentwert (0..=100) aus Punktsumme und Nenner; null bei ungültigem Nenner. */
export function percentFromPoints(sumPoints: number, denominator: number): number | null {
  if (!Number.isFinite(sumPoints) || !Number.isFinite(denominator) || denominator <= 0) {
    return null;
  }
  return Math.min(100, Math.max(0, (sumPoints / denominator) * 100));
}

/** Prüft, ob `value` auf der Skala liegt: in [min, max] und auf dem Schritt-Raster. */
export function isValidSchemeValue(min: number, max: number, step: number, value: number): boolean {
  if (!Number.isFinite(value) || !Number.isFinite(min) || !Number.isFinite(max) || !Number.isFinite(step) || step <= 0) {
    return false;
  }
  if (value < min - PERCENT_EPS || value > max + PERCENT_EPS) return false;
  const k = (value - min) / step;
  return Math.abs(k - Math.round(k)) <= 1e-6;
}

/**
 * Wandelt einen Prozentwert über die Schwellentabelle in einen Schema-Wert um.
 * `thresholds` sind { value, min_percent }-Paare. Gewählt wird der BESTE erreichte Wert
 * (grade: kleinster, points: größter); keiner erreicht -> schlechtester Wert der Skala.
 */
export function valueFromPercent(
  kind: SchemeKind,
  roundingMode: RoundingMode,
  minValue: number,
  maxValue: number,
  thresholds: { value: number; min_percent: number }[],
  percent: number,
): number | null {
  if (!Number.isFinite(percent)) return null;
  const p = roundPercent(roundingMode, Math.min(100, Math.max(0, percent)));
  const reached = (minPercent: number) =>
    kind === "points" ? p >= minPercent - PERCENT_EPS : p > minPercent + PERCENT_EPS;
  let best: number | null = null;
  for (const t of thresholds) {
    if (!Number.isFinite(t.value) || !Number.isFinite(t.min_percent) || !reached(t.min_percent)) continue;
    if (best === null || (kind === "points" ? t.value > best : t.value < best)) best = t.value;
  }
  return best ?? (kind === "points" ? minValue : maxValue);
}

/**
 * Notenwert aus der Punktsumme über das Schema: Prozentanteil = Summe / Nenner * 100.
 * Nenner ist `maxPoints`, hilfsweise `tasksMaxSum`; null, wenn keiner bestimmbar ist.
 */
export function schemeValueForSum(
  scheme: Pick<GradingScheme, "kind" | "rounding_mode" | "min_value" | "max_value" | "thresholds">,
  sumPoints: number,
  maxPoints: number | null,
  tasksMaxSum: number,
): number | null {
  const denominator =
    maxPoints !== null && Number.isFinite(maxPoints) && maxPoints > 0
      ? maxPoints
      : Number.isFinite(tasksMaxSum) && tasksMaxSum > 0
        ? tasksMaxSum
        : null;
  if (denominator === null) return null;
  const percent = percentFromPoints(sumPoints, denominator);
  if (percent === null) return null;
  return valueFromPercent(
    scheme.kind,
    scheme.rounding_mode,
    scheme.min_value,
    scheme.max_value,
    scheme.thresholds,
    percent,
  );
}

/** Richtungslogik: ist `a` besser als `b`? grade: kleiner ist besser; points: größer ist besser. */
export function isBetter(kind: SchemeKind, a: number, b: number): boolean {
  return kind === "points" ? a > b : a < b;
}

/** Vergleich für Sortierung „beste zuerst“ (-1/0/1); null (keine Note) sortiert immer zuletzt. */
export function compareBestFirst(kind: SchemeKind, a: number | null, b: number | null): number {
  if (a === null && b === null) return 0;
  if (a === null) return 1;
  if (b === null) return -1;
  const ord = a < b ? -1 : a > b ? 1 : 0;
  return kind === "points" ? -ord : ord;
}

/** Dezimalzahl mit deutschem Komma, ohne überflüssige Nullen (2,50 -> „2,5“, 0,25 -> „0,25“). */
export function formatNumDe(n: number, maxDecimals = 4): string {
  const fixed = n.toFixed(maxDecimals).replace(".", ",");
  return fixed.replace(/0+$/, "").replace(/,$/, "");
}

/**
 * Anzeige eines Schema-Werts: Noten (grade) mit einer Nachkommastelle, Notenpunkte
 * (points) als ganze Zahl bzw. mit bis zu zwei Nachkommastellen (für Schnitte).
 * „–“ wenn keine vorliegt.
 */
export function formatSchemeValue(kind: SchemeKind, value: number | null): string {
  if (value === null) return "–";
  if (kind === "points") return formatNumDe(value, 2);
  return value.toFixed(1).replace(".", ",");
}

/** Wertebereich/Schritt eines Schemas als Text für Labels und Fehlermeldungen. */
export function schemeScaleLabel(scheme: Pick<GradingScheme, "min_value" | "max_value" | "step">): string {
  return `${formatNumDe(scheme.min_value)} bis ${formatNumDe(scheme.max_value)}, Schritt ${formatNumDe(scheme.step)}`;
}

/**
 * Parst die Noten-Eingabe (deutsches Komma erlaubt) und prüft sie gegen die Skala des
 * Schemas — gespiegelt zu valid_grade_value im Backend. Liefert null bei ungültiger Eingabe.
 */
export function parseSchemeValueInput(
  raw: string,
  scheme: Pick<GradingScheme, "min_value" | "max_value" | "step">,
): number | null {
  const text = raw.trim().replace(",", ".");
  if (text === "") return null;
  const value = Number(text);
  if (!isValidSchemeValue(scheme.min_value, scheme.max_value, scheme.step, value)) return null;
  return value;
}

/** Fehlermeldung zur Skala des Schemas (für die clientseitige Validierung). */
export function schemeValueError(scheme: Pick<GradingScheme, "min_value" | "max_value" | "step" | "name">): string {
  return `Notenwert muss zwischen ${formatNumDe(scheme.min_value)} und ${formatNumDe(scheme.max_value)} liegen und auf dem Schritt-Raster von ${formatNumDe(scheme.step)} liegen (Schema „${scheme.name}“).`;
}
