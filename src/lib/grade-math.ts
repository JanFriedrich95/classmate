/**
 * Reine Anzeige-Berechnung für die Leistungsdetailseite: die Note, die ein gegebener
 * Prozentwert der erreichbaren Punkte (max_points) ergeben würde — gespiegelt zur
 * Backend-Notenberechnung (src-tauri/src/commands/mod.rs `scheme_value_for_sum_thresholds`
 * + `exam_effective_thresholds` bzw. src-tauri/src/grading.rs `value_from_percent`):
 *
 *   Punktsumme = max_points * prozent / 100
 *   Prozentwert = Punktsumme / max_points * 100  (nie gekappt, unten bei 0)
 *   Schema-Wert = beste erreichte Schwellenzeile der effektiven Schwellentabelle
 *   (pro-Leistungs-Overrides grade1_from/grade6_upto nur bei 'grade'-Schema,
 *   linear reskaliert; 'points'-Schema: KMK-Tabelle unverändert)
 *
 * Die eigentliche Logik liegt in grading-model.ts (TS-Spiegel von grading.rs) — dieses
 * Modul baut nur die Parameter zusammen und ruft nichts im Backend auf. Rein lesend:
 * keine Erfassung, keine Datenänderung.
 *
 * Import mit .ts-Endung (statt .js), damit `pnpm test` das File direkt mit Node laden
 * kann (Type-Stripping löst .js nicht auf .ts auf; allowImportingTsExtensions erlaubt
 * es im TS-Check) — siehe sortStudents.ts.
 */

import type { GradingScheme } from "$lib/ipc";
import { effectiveThresholds, percentFromPoints, valueFromPercent } from "./grading-model.ts";

/** Schema-Ausschnitt, den die Berechnung braucht (Pick von GradingScheme). */
export type GradeMathScheme = Pick<
  GradingScheme,
  "kind" | "rounding_mode" | "min_value" | "max_value" | "thresholds"
>;

/**
 * Note, die `percent` Prozent von `maxPoints` ergeben — mit derselben Formel und dem
 *selben Schema-Raster wie die echte Notenberechnung. Liefert null, wenn die Berechnung
 * nicht möglich ist (maxPoints nicht gesetzt/ungültig oder keine Schema-Schwellen).
 */
export function gradeAtPercentOfMax(params: {
  /** Nenner der Prozentrechnung (exams.max_points); null/ungültig -> null. */
  maxPoints: number | null;
  /** Prozentwert 0..=100 (z. B. 50 für „Note bei 50 %“). */
  percent: number;
  /** Notenschema der Klasse (inkl. Schwellentabelle). */
  scheme: GradeMathScheme;
  /** Pro-Leistungs-Override „1 ab X %“ (null = Schema-Default); nur bei 'grade'. */
  grade1From: number | null;
  /** Pro-Leistungs-Override „6 bis Y %“ (null = Schema-Default); nur bei 'grade'. */
  grade6Upto: number | null;
}): number | null {
  const { maxPoints, percent, scheme, grade1From, grade6Upto } = params;
  if (maxPoints === null || !Number.isFinite(maxPoints) || maxPoints <= 0) return null;
  if (scheme.thresholds.length === 0) return null;
  // Overrides greifen nur bei 'grade'-Schema (gespiegelt zu exam_effective_thresholds).
  const thresholds =
    scheme.kind === "grade"
      ? effectiveThresholds(scheme, grade1From, grade6Upto)
      : scheme.thresholds;
  if (thresholds.length === 0) return null;
  const sumPoints = (maxPoints * percent) / 100;
  const p = percentFromPoints(sumPoints, maxPoints);
  if (p === null) return null;
  return valueFromPercent(
    scheme.kind,
    scheme.rounding_mode,
    scheme.min_value,
    scheme.max_value,
    thresholds,
    p,
  );
}
