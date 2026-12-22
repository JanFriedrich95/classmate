// TS-Spiegel der Rust-Logik in src-tauri/src/grading.rs (Soll-Modell für Notenschemata).
// Gleiche Semantik für beide Richtungen: inklusives Schwellen („ab Punktzahl“,
// p >= min_percent) — mit Epsilon gegen Fließkomma-Rauschen an Grenzen.

import type { GradingScheme, RoundingMode, SchemeKind } from "$lib/ipc";

/** Epsilon für Schwellenvergleiche (siehe PERCENT_EPS in grading.rs). */
const PERCENT_EPS = 1e-9;

/** Rundet den Prozentwert vor der Schwellenabfrage auf ('ceil'). */
export function roundPercent(mode: RoundingMode, percent: number): number {
  if (!Number.isFinite(percent)) return percent;
  return mode === "ceil" ? Math.ceil(percent) : percent;
}

/**
 * Prozentwert aus Punktsumme und Nenner; null bei ungültigem Nenner. Werte über 100 %
 * sind erlaubt (Bonuspunkte: Summe > Nenner) und werden NICHT nach oben gekappt;
 * negative Summen werden auf 0 % gekappt — gespiegelt zu `percent_from_points`.
 */
export function percentFromPoints(sumPoints: number, denominator: number): number | null {
  if (!Number.isFinite(sumPoints) || !Number.isFinite(denominator) || denominator <= 0) {
    return null;
  }
  return Math.max(0, (sumPoints / denominator) * 100);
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
 * `thresholds` sind { value, min_percent }-Paare. Eine Zeile ist erreicht, wenn der
 * Prozentwert die Schwelle mindestens erreicht — für BEIDE Richtungen INKLUSIV
 * (p >= min_percent), konsistent zur Anzeige „ab Punktzahl“/„ab Prozent“ der
 * Notenschlüssel-Tabelle: Wer exakt die Schwelle erreicht, bekommt den Wert dieser Zeile.
 * Gewählt wird der BESTE erreichte Wert (grade: kleinster, points: größter); keiner erreicht
 * -> schlechtester Wert der Skala.
 * Prozentwerte über 100 % (Bonuspunkte) werden nicht gekappt: Sie erreichen jede
 * Schwelle <= 100 % und liefern die Bestnote der Skala — gespiegelt zu
 * `value_from_percent` in grading.rs.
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
  const p = roundPercent(roundingMode, percent);
  const reached = (minPercent: number) => p >= minPercent - PERCENT_EPS;
  let best: number | null = null;
  for (const t of thresholds) {
    if (!Number.isFinite(t.value) || !Number.isFinite(t.min_percent) || !reached(t.min_percent)) continue;
    if (best === null || (kind === "points" ? t.value > best : t.value < best)) best = t.value;
  }
  return best ?? (kind === "points" ? minValue : maxValue);
}

/**
 * Notenwert aus der Punktsumme über das Schema: Prozentanteil = Summe / Nenner * 100.
 * Nenner ist IMMER die Summe der Aufgaben-Maxima (`tasksMaxSum`, gespiegelt zu
 * `effective_max_points` im Backend — `exams.max_points` wird nicht mehr gelesen);
 * null, wenn die Summe nicht endlich und > 0 ist.
 */
export function schemeValueForSum(
  scheme: Pick<GradingScheme, "kind" | "rounding_mode" | "min_value" | "max_value" | "thresholds">,
  sumPoints: number,
  tasksMaxSum: number,
): number | null {
  return schemeValueForSumThresholds(scheme, scheme.thresholds, sumPoints, tasksMaxSum);
}

/**
 * Wie `schemeValueForSum`, aber mit expliziter Schwellentabelle — gespiegelt zu
 * `scheme_value_for_sum_thresholds` im Backend: für Leistungen mit pro-Leistungs-Overrides
 * (`effectiveThresholds`); ohne Override ist die Tabelle identisch zu `scheme.thresholds`.
 */
export function schemeValueForSumThresholds(
  scheme: Pick<GradingScheme, "kind" | "rounding_mode" | "min_value" | "max_value">,
  thresholds: { value: number; min_percent: number }[],
  sumPoints: number,
  tasksMaxSum: number,
): number | null {
  const denominator =
    Number.isFinite(tasksMaxSum) && tasksMaxSum > 0 ? tasksMaxSum : null;
  if (denominator === null) return null;
  const percent = percentFromPoints(sumPoints, denominator);
  if (percent === null) return null;
  return valueFromPercent(
    scheme.kind,
    scheme.rounding_mode,
    scheme.min_value,
    scheme.max_value,
    thresholds,
    percent,
  );
}

// ---------- Effektive Benotungsschwellen (pro-Leistungs-Overrides, Migration 0008) ----------

/**
 * Beste und schlechteste Stufe eines Schemas in der Aufrufkonvention der
 * Override-Funktionen (gespiegelt zu `best_worst_values` in grading.rs): erstes
 * Argument = BESTE Stufe, zweites = SCHLECHTESTE Stufe. Bei 'grade' (kleiner ist besser)
 * ist das `min_value` die beste Stufe, bei 'points' (größer ist besser) das `max_value` —
 * die Argumentreihenfolge ist also kind-abhängig vertauscht.
 */
export function bestWorstValues(
  kind: SchemeKind,
  minValue: number,
  maxValue: number,
): [number, number] {
  return kind === "points" ? [maxValue, minValue] : [minValue, maxValue];
}

/**
 * Schema-Defaults der Benotungsschwellen als Prozentgrenzen in der Aufrufkonvention
 * „erstes Argument = beste Stufe, zweites = schlechteste Stufe“ (gespiegelt zu
 * `scheme_grade_boundaries` in grading.rs): bei 'grade' („1 ab X %“, „6 bis Y %“), bei
 * 'points' („15 ab X %“, „0 bis Y %“). Die DB-Spaltennamen `grade1_from`/`grade6_upto`
 * sind historisch und meinen für BEIDE Schema-Kinds die Best/Worst-Anker
 * („Beste Note ab X %“ / „Schlechteste Note bis Y %“). Fehlt die jeweilige Zeile
 * (fachlich durch die Schema-Validierung ausgeschlossen), greifen die konservativen
 * Fallbacks (100, 0).
 */
export function schemeGradeBoundaries(
  scheme: Pick<GradingScheme, "kind" | "min_value" | "max_value" | "thresholds">,
): [number, number] {
  const find = (target: number) =>
    scheme.thresholds.find((t) => Math.abs(t.value - target) <= 1e-9)?.min_percent;
  const [best, worst] = bestWorstValues(scheme.kind, scheme.min_value, scheme.max_value);
  return [find(best) ?? 100, find(worst) ?? 0];
}

/**
 * Effektive Benotungsschwellen aus Schema + Overrides: `[Best-Anker, Worst-Anker]`
 * („Beste Note ab X %“, „Schlechteste Note bis Y %“; bei 'grade': „1 ab“ / „6 bis“).
 * null (oder nicht-endlich) fällt auf den Schema-Default zurück — gespiegelt zu
 * `effective_grade_thresholds` in grading.rs.
 */
export function effectiveGradeThresholds(
  scheme: Pick<GradingScheme, "kind" | "min_value" | "max_value" | "thresholds">,
  grade1From: number | null,
  grade6Upto: number | null,
): [number, number] {
  const [d1, d6] = schemeGradeBoundaries(scheme);
  return [
    grade1From !== null && Number.isFinite(grade1From) ? grade1From : d1,
    grade6Upto !== null && Number.isFinite(grade6Upto) ? grade6Upto : d6,
  ];
}

/**
 * Effektive Schwellentabelle aus Schema + Overrides: Die Schema-Tabelle wird linear auf die
 * effektiven Grenzen reskaliert — die SCHLECHTESTE Stufe liegt auf dem Worst-Anker
 * (`grade6_upto`), die BESTE Stufe auf dem Best-Anker (`grade1_from`), die Zwischenstufen
 * behalten ihre relative Position. Gilt für BEIDE Schema-Kinds (die Argumentreihenfolge
 * von `schemeGradeBoundaries` ist kind-abhängig); ohne Override ist das Ergebnis exakt
 * die Schema-Tabelle — gespiegelt zu `effective_thresholds` in grading.rs.
 */
export function effectiveThresholds(
  scheme: Pick<GradingScheme, "kind" | "min_value" | "max_value" | "thresholds">,
  grade1From: number | null,
  grade6Upto: number | null,
): { value: number; min_percent: number }[] {
  const [g1, g6] = effectiveGradeThresholds(scheme, grade1From, grade6Upto);
  const [d1, d6] = schemeGradeBoundaries(scheme);
  if (Math.abs(g1 - d1) <= 1e-12 && Math.abs(g6 - d6) <= 1e-12) return scheme.thresholds;
  const span = d1 - d6;
  return scheme.thresholds.map((t) => {
    const rel = Math.abs(span) <= 1e-12 ? 1 : (t.min_percent - d6) / span;
    return { value: t.value, min_percent: g6 + (g1 - g6) * rel };
  });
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
 * Anzeige eines Schema-Werts: Noten (grade) mit mindestens einer, höchstens zwei
 * Nachkommastellen — Viertelnoten bleiben exakt (2,25 statt gerundet „2,3“, 2,75 statt
 * „2,8“), ganze und halbe Noten behalten eine Nachkommastelle (1,0 / 1,5). Notenpunkte
 * (points) als ganze Zahl bzw. mit bis zu zwei Nachkommastellen (für Schnitte).
 * „–“ wenn keine vorliegt.
 */
export function formatSchemeValue(kind: SchemeKind, value: number | null): string {
  if (value === null) return "–";
  if (kind === "points") return formatNumDe(value, 2);
  return value.toFixed(2).replace(".", ",").replace(/0$/, "");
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
