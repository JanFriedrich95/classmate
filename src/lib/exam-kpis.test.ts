/**
 * Unit-Tests für die KPI-Berechnung der Leistungs-Detailansicht (exam-kpis.ts):
 * Ø, Median, Bestehensquote, Standardabweichung und Erfassungsfortschritt werden rein
 * aus der Notenliste berechnet — geprüft für ein 1-6-, ein 1-10- und ein 15-0-points-Schema
 * (schema-agnostisch, keine 1-6-/0,25-Annahmen).
 *
 * Lauf: pnpm test  (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import { computeGradeKpis } from "./exam-kpis.ts";

// ---------- Test-Schemata (wie grade-distribution.test.ts) ----------

const noten16 = {
  kind: "grade" as const,
  min_value: 1,
  max_value: 6,
  step: 0.25,
  rounding_mode: "none" as const,
  passing_value: null,
};
const noten16Thresholds = Array.from({ length: 21 }, (_, i) => ({
  value: 6 - i * 0.25,
  min_percent: Math.max(0, i * 5 - 2.5),
}));

const demo110 = {
  kind: "points" as const,
  min_value: 1,
  max_value: 10,
  step: 0.5,
  rounding_mode: "none" as const,
  passing_value: null,
};
const demo110Thresholds = Array.from({ length: 19 }, (_, i) => ({
  value: 10 - i * 0.5,
  min_percent: 95 - i * 5,
}));

const points150 = {
  kind: "points" as const,
  min_value: 0,
  max_value: 15,
  step: 1,
  rounding_mode: "none" as const,
  passing_value: 4 as number | null,
};
const points150Thresholds = [
  { value: 15, min_percent: 95 },
  { value: 14, min_percent: 90 },
  { value: 13, min_percent: 85 },
  { value: 12, min_percent: 80 },
  { value: 11, min_percent: 75 },
  { value: 10, min_percent: 70 },
  { value: 9, min_percent: 65 },
  { value: 8, min_percent: 60 },
  { value: 7, min_percent: 55 },
  { value: 6, min_percent: 50 },
  { value: 5, min_percent: 45 },
  { value: 4, min_percent: 40 },
  { value: 3, min_percent: 33 },
  { value: 2, min_percent: 27 },
  { value: 1, min_percent: 20 },
  { value: 0, min_percent: 0 },
];

// ---------- Mini-Check-Framework ----------

let failures = 0;

function check(name: string, condition: boolean, detail = ""): void {
  if (!condition) {
    failures++;
    console.error(`FAIL: ${name}${detail ? ` — ${detail}` : ""}`);
  }
}

function eqNum(name: string, actual: number | null, expected: number | null, eps = 1e-9): void {
  const ok =
    actual === null ? expected === null : expected !== null && Math.abs(actual - expected) < eps;
  check(name, ok, `erwartet ${expected}, Ist ${actual}`);
}

// ---------- 1-6-Schema: Noten 1/3/4/5/6 ----------

{
  const kpis = computeGradeKpis([1, 3, 4, 5, 6], noten16, noten16Thresholds, 5, 40);
  eqNum("1-6: Ø = 3,8", kpis.average, 3.8);
  eqNum("1-6: Median = 4", kpis.median, 4);
  // Bestehensgrenze via Fallback 40 % = 4,0; bestehen: 1, 3, 4 -> 3/5.
  eqNum("1-6: Bestehensquote (Fallback 40 %) = 0,6", kpis.passRate, 0.6);
  // sd (n-1): Mittel 3,8; ss = 7,84+0,64+0,04+1,44+4,84 = 14,8; var = 3,7; sd = sqrt(3,7).
  eqNum("1-6: sd = sqrt(3,7)", kpis.stdDev, Math.sqrt(3.7));
  eqNum("1-6: recorded = 5", kpis.recorded, 5);
  eqNum("1-6: total = 5", kpis.total, 5);
}

{
  // Konfigurierter Fallback 50 % auf dem 1-6-Gradeschma: Grenze bei 50 % laut
  // Schwellentabelle = 3,5; bestehen: 1, 3 -> 2/5.
  const kpis = computeGradeKpis([1, 3, 4, 5, 6], noten16, noten16Thresholds, 5, 50);
  eqNum("1-6: Bestehensquote (Fallback 50 %, Grenze 3,5) = 0,4", kpis.passRate, 0.4);
  // Funktions-Default ohne Parameter ist ebenfalls 50 %.
  const kpisDefault = computeGradeKpis([1, 3, 4, 5, 6], noten16, noten16Thresholds, 5);
  eqNum("1-6: Bestehensquote (Default 50 %) = 0,4", kpisDefault.passRate, 0.4);
}

// ---------- 1-10-Schema (DEMO): Noten 4,0 / 4,5 / 5,5 / 8,0 / 9,5 ----------

{
  const kpis = computeGradeKpis([5.5, 4.5, 8, 9.5, 4], demo110, demo110Thresholds, 5, 40);
  eqNum("1-10: Ø = 6,3", kpis.average, 6.3);
  eqNum("1-10: Median = 5,5", kpis.median, 5.5);
  eqNum("1-10: sd = 2,3611…", kpis.stdDev, 2.3611, 1e-3);
  // Fallback 40 % (points inklusiv) -> Grenze 4,5; points: >= 4,5 bestehen -> 4,5/5,5/8/9,5 -> 4/5.
  eqNum("1-10: Bestehensquote (Fallback 40 %) = 0,8", kpis.passRate, 0.8);
  eqNum("1-10: recorded = 5", kpis.recorded, 5);
  eqNum("1-10: total = 5", kpis.total, 5);
}

{
  // Mit passing_value = 5 (Schema-Quelle schlägt den Fallback): points: >= 5 bestehen -> 5,5/8/9,5 -> 3/5.
  const kpis = computeGradeKpis([5.5, 4.5, 8, 9.5, 4], { ...demo110, passing_value: 5 }, demo110Thresholds, 5, 40);
  eqNum("1-10+passing_value: Bestehensquote = 0,6", kpis.passRate, 0.6);
}

// ---------- 15-0-points-Schema: Noten 15/10/4/0 ----------

{
  const kpis = computeGradeKpis([15, 10, 4, 0], points150, points150Thresholds, 6, 40);
  eqNum("15-0: Ø = 7,25", kpis.average, 7.25);
  eqNum("15-0: Median = 7", kpis.median, 7);
  // passing_value = 4 (points: >= 4 bestehen) -> 15, 10, 4 bestehen -> 3/4.
  eqNum("15-0: Bestehensquote = 0,75", kpis.passRate, 0.75);
  // sd: Mittel 7,25; ss = 60,0625+7,5625+10,5625+52,5625 = 130,75; var = 130,75/3; sd = sqrt(130,75/3).
  eqNum("15-0: sd", kpis.stdDev, Math.sqrt(130.75 / 3));
  eqNum("15-0: recorded = 4 von total 6", kpis.recorded, 4);
  eqNum("15-0: total = 6", kpis.total, 6);
}

// ---------- Randfälle ----------

{
  const empty = computeGradeKpis([null, null, null], noten16, noten16Thresholds, 3, 40);
  eqNum("leer: Ø null", empty.average, null);
  eqNum("leer: Median null", empty.median, null);
  // null nur ohne Note — nicht ohne Grenze (ohne Grenze gilt der Fallback).
  eqNum("leer: Quote null (keine Note)", empty.passRate, null);
  eqNum("leer: sd null", empty.stdDev, null);
  eqNum("leer: recorded 0", empty.recorded, 0);
  eqNum("leer: total 3", empty.total, 3);

  const one = computeGradeKpis([2], noten16, noten16Thresholds, 5, 40);
  eqNum("eine Note: Ø = 2", one.average, 2);
  eqNum("eine Note: sd null (n-1 undefiniert)", one.stdDev, null);
  eqNum("eine Note: Quote = 1 (2 <= 4,0)", one.passRate, 1);

  // Raster-Rundung: Rohwert 2,3 bei Schritt 0,25 -> 2,25 (wie Backend round_to_step).
  const rounded = computeGradeKpis([2.3, 2.3], noten16, noten16Thresholds, 5, 40);
  eqNum("Rundung: Ø 2,3 -> 2,25", rounded.average, 2.25);

  // passing_value null + leere Schwellen: der Fallback fällt auf den schlechtesten Wert
  // (points: min_value = 0) -> 7 >= 0 besteht.
  const noPass = computeGradeKpis([7], { ...points150, passing_value: null }, [], 5, 40);
  eqNum("ohne Schwellen: Quote 1 (Fallback schlechtester Wert)", noPass.passRate, 1);
}

if (failures > 0) {
  throw new Error(`exam-kpis: ${failures} Check(s) fehlgeschlagen`);
}
console.log("exam-kpis.test.ts: alle Checks ok");
