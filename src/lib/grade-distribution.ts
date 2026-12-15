/**
 * Reine Ableitung des Notenspiegels (Balken- und Dot-Plot-Achse) aus dem Notenschema —
 * keine Tauri-/Svelte-Imports, damit `pnpm test` das File direkt mit Node laden kann
 * (relative Imports mit .ts-Endung, wie dashboard-utils.ts).
 *
 * Die Achse wird AUSSCHLIESSLICH aus dem Schema abgeleitet (min_value/max_value/step/kind);
 * keine Hartkodierung von 1..6 oder 0,25. Reihenfolge „beste zuerst": grade -> Wert
 * aufsteigend (min_value links), points -> Wert absteigend (max_value links) — gespiegelt
 * zu compareBestFirst in grading-model.ts.
 */
import type { GradingScheme, SchemeKind } from "$lib/ipc";
import { formatSchemeValue, valueFromPercent } from "./grading-model.ts";

/** Für die Achse relevante Felder eines Notenschemas. */
export type DistributionScheme = Pick<
  GradingScheme,
  "kind" | "min_value" | "max_value" | "step" | "rounding_mode" | "passing_value"
>;

/** Eine Achsenstufe des Notenspiegels. */
export interface DistributionStep {
  /** Schema-Wert der Stufe. */
  value: number;
  /** Anzeige-Label (formatSchemeValue, z. B. „1,25“ oder „12“). */
  label: string;
  /** Anzahl Schüler mit genau diesem Wert (0 = keine). */
  count: number;
  /** Liegt die Stufe im „nicht bestanden“-Bereich (an der Bestehensgrenze)? */
  failing: boolean;
  /** Soll die Stufe auf der X-Achse beschriftet werden? */
  labeled: boolean;
}

/** Komplette X-Achse des Notenspiegels, beste Stufe zuerst (Index 0 = links). */
export interface DistributionAxis {
  steps: DistributionStep[];
  min: number;
  max: number;
  kind: SchemeKind;
}

/** Epsilon für Wertvergleiche (Fließkomma-Rauschen auf dem Schritt-Raster). */
const EPS = 1e-9;

/**
 * Bestehensgrenze des Schemas als Schema-Wert — Auflösungsreihenfolge:
 * 1. `passing_value` (Migration 0020), falls gesetzt;
 * 2. sonst Fallback: Schema-Wert bei `fallbackPercent` Prozent Punktzahl
 *    (`valueFromPercent`, Default 50 % — globale Einstellung `pass_fallback_percent`,
 *    Migration 0022).
 * Der Fallback gilt bewusst NUR für Anzeige/KPIs im Frontend (Notenspiegel, Dot-Plot,
 * Bestehensquote); das Backend (grading.rs is_passed) bleibt bei seiner None-Semantik
 * („keine Aussage ohne passing_value“) und hat hier keinen Konsumenten.
 * null nur bei nicht-endlichem Prozentwert.
 */
export function schemePassMark(
  scheme: DistributionScheme,
  thresholds: readonly { value: number; min_percent: number }[],
  fallbackPercent: number = 50,
): number | null {
  if (scheme.passing_value !== null && Number.isFinite(scheme.passing_value)) {
    return scheme.passing_value;
  }
  return valueFromPercent(
    scheme.kind,
    scheme.rounding_mode,
    scheme.min_value,
    scheme.max_value,
    [...thresholds],
    fallbackPercent,
  );
}

/**
 * Liegt `value` im „nicht bestanden“-Bereich? Richtung über `kind` (gespiegelt zu
 * is_passing im Backend): grade -> value > pass (kleiner ist besser), points ->
 * value < pass (größer ist besser). Ohne Bestehensgrenze (pass null) nie failing.
 */
export function isFailingValue(kind: SchemeKind, pass: number | null, value: number): boolean {
  if (pass === null) return false;
  return kind === "points" ? value < pass - EPS : value > pass + EPS;
}

/**
 * Baut die X-Achse des Notenspiegels aus dem Schema: alle Stufen von min_value bis
 * max_value im Schritt `step`, beste zuerst. `counts` liefert die Schülerzahl je Wert
 * (z. B. die gradeBuckets der Route). Achsenbeschriftung etwa je halber Noteneinheit
 * (bei 0,25-Schritten jede 2. Stufe), mindestens aber erste und letzte Stufe.
 * `fallbackPercent` (Default 50) geht an schemePassMark — globale Bestehensgrenze-Fallback-
 * Einstellung für Schemata ohne eigenes `passing_value`.
 */
export function distributionAxis(
  scheme: DistributionScheme,
  thresholds: readonly { value: number; min_percent: number }[],
  counts: readonly { grade: number; count: number }[],
  fallbackPercent: number = 50,
): DistributionAxis {
  const { kind, min_value, max_value, step } = scheme;
  const n = Math.max(1, Math.round((max_value - min_value) / step) + 1);
  const values = Array.from({ length: n }, (_, i) => min_value + i * step);
  // Beste zuerst: grade -> aufsteigend (beste = kleinste Note links),
  // points -> absteigend (beste = meiste Punkte links).
  if (kind === "points") values.reverse();
  const pass = schemePassMark(scheme, thresholds, fallbackPercent);
  const every = Math.max(1, Math.round(0.5 / step));
  const steps: DistributionStep[] = values.map((v, i) => ({
    value: v,
    label: formatSchemeValue(kind, v),
    count: counts.find((c) => Math.abs(c.grade - v) < EPS)?.count ?? 0,
    failing: isFailingValue(kind, pass, v),
    labeled: i % every === 0 || i === values.length - 1,
  }));
  return { steps, min: min_value, max: max_value, kind };
}

/**
 * Position eines Schema-Werts auf der Achse als Anteil 0..1 (0 = beste Stufe links,
 * 1 = schlechteste Stufe rechts) — für kontinuierliche Werte (z. B. den Durchschnitt),
 * die zwischen zwei Stufen liegen. Werte außerhalb der Skala werden geclampt.
 */
export function axisFraction(
  axis: Pick<DistributionAxis, "min" | "max" | "kind">,
  value: number,
): number {
  const { min, max, kind } = axis;
  if (!Number.isFinite(value) || max <= min) return 0;
  const clamped = Math.min(max, Math.max(min, value));
  return kind === "points" ? (max - clamped) / (max - min) : (clamped - min) / (max - min);
}
