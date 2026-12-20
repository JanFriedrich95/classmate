/**
 * Unit-Tests für die schema-ableitung des Notenspiegels (grade-distribution.ts):
 * Achse, Ticks, Richtung („beste zuerst") und Bestehensgrenze werden für ein 1-6-,
 * ein 1-10- und ein 15-0-points-Schema geprüft — keine Hartkodierung von 1..6/0,25.
 *
 * Lauf: pnpm test  (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import {
  axisFraction,
  distributionAxis,
  isFailingValue,
  schemePassMark,
} from "./grade-distribution.ts";

// ---------- Test-Schemata ----------

/** Seed „Noten (1-6)“: grade, 1..6, Schritt 0,25, 21 Schwellen (Migration 0006). */
const noten16 = {
  kind: "grade" as const,
  min_value: 1,
  max_value: 6,
  step: 0.25,
  rounding_mode: "none" as const,
  passing_value: null,
};
const noten16Thresholds = Array.from({ length: 21 }, (_, i) => {
  const value = 6 - i * 0.25;
  return { value, min_percent: Math.max(0, i * 5 - 2.5) };
});

/** „DEMO 1-10“: points, 1..10, Schritt 0,5, 19 Schwellen (10 ab 95 %, 1 ab 5 %). */
const demo110 = {
  kind: "points" as const,
  min_value: 1,
  max_value: 10,
  step: 0.5,
  rounding_mode: "none" as const,
  passing_value: null,
};
const demo110Thresholds = Array.from({ length: 19 }, (_, i) => {
  const value = 10 - i * 0.5;
  return { value, min_percent: 95 - i * 5 };
});

/** „DEMO 1-10“ mit Bestehensgrenze (Migration 0020): passing_value = 5. */
const demo110Pass = { ...demo110, passing_value: 5 };

/** Seed „Punkte (15-0)“: points, 0..15, Schritt 1, KMK-Tabelle (Migration 0006). */
const points150 = {
  kind: "points" as const,
  min_value: 0,
  max_value: 15,
  step: 1,
  rounding_mode: "none" as const,
  passing_value: null,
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

// ---------- Mini-Check-Framework (wie grading-model.test.ts) ----------

let failures = 0;

function check(name: string, condition: boolean, detail = ""): void {
  if (!condition) {
    failures++;
    console.error(`FAIL: ${name}${detail ? ` — ${detail}` : ""}`);
  }
}

function eqNum(name: string, actual: number | null, expected: number | null): void {
  const ok =
    actual === null
      ? expected === null
      : expected !== null && Math.abs(actual - expected) < 1e-9;
  check(name, ok, `erwartet ${expected}, Ist ${actual}`);
}

function eqStr(name: string, actual: unknown, expected: unknown): void {
  check(name, actual === expected, `erwartet ${JSON.stringify(expected)}, Ist ${JSON.stringify(actual)}`);
}

// ---------- Achse je Schema ----------

{
  const axis = distributionAxis(noten16, noten16Thresholds, []);
  eqNum("1-6: Stufenzahl", axis.steps.length, 21);
  eqNum("1-6: erste Stufe (beste zuerst) = 1", axis.steps[0].value, 1);
  eqNum("1-6: letzte Stufe = 6", axis.steps[20].value, 6);
  // 0,25-Raster: jede 2. Stufe beschriftet, erste und letzte immer.
  check("1-6: 1,0 beschriftet", axis.steps[0].labeled);
  check("1-6: 1,25 nicht beschriftet", !axis.steps[1].labeled);
  check("1-6: 1,5 beschriftet", axis.steps[2].labeled);
  check("1-6: 6,0 beschriftet", axis.steps[20].labeled);
  eqStr("1-6: Label 1,25", axis.steps[1].label, "1,25");
}

{
  const axis = distributionAxis(demo110, demo110Thresholds, []);
  eqNum("1-10: Stufenzahl", axis.steps.length, 19);
  // points: beste zuerst = ABSTEIGEND (10 links, 1 rechts).
  eqNum("1-10: erste Stufe = 10", axis.steps[0].value, 10);
  eqNum("1-10: letzte Stufe = 1", axis.steps[18].value, 1);
  // 0,5-Raster: jede Stufe beschriftet.
  check("1-10: alle Stufen beschriftet", axis.steps.every((s) => s.labeled));
  eqStr("1-10: Label 7,5", axis.steps.find((s) => s.value === 7.5)?.label, "7,5");
}

{
  const axis = distributionAxis(points150, points150Thresholds, []);
  eqNum("15-0: Stufenzahl", axis.steps.length, 16);
  // points: beste zuerst = ABSTEIGEND (15 links, 0 rechts).
  eqNum("15-0: erste Stufe = 15", axis.steps[0].value, 15);
  eqNum("15-0: letzte Stufe = 0", axis.steps[15].value, 0);
  eqStr("15-0: Label 12", axis.steps.find((s) => s.value === 12)?.label, "12");
  // Achsenposition: beste Stufe links (Fraktion 0), schlechteste rechts (1).
  eqNum("15-0: axisFraction(15) = 0", axisFraction(axis, 15), 0);
  eqNum("15-0: axisFraction(0) = 1", axisFraction(axis, 0), 1);
  eqNum("15-0: axisFraction(7,5) = 0,5", axisFraction(axis, 7.5), 0.5);
}

{
  const axis = distributionAxis(demo110, demo110Thresholds, []);
  eqNum("1-10: axisFraction(10) = 0 (beste links)", axisFraction(axis, 10), 0);
  eqNum("1-10: axisFraction(1) = 1 (schlechteste rechts)", axisFraction(axis, 1), 1);
  eqNum("1-10: axisFraction(6,3) = 3,7/9", axisFraction(axis, 6.3), 3.7 / 9);
  // Clamping außerhalb der Skala.
  eqNum("1-10: axisFraction(99) geclampt = 0", axisFraction(axis, 99), 0);
}

// ---------- Zählung je Stufe ----------

{
  const counts = [
    { grade: 4.0, count: 1 },
    { grade: 4.5, count: 1 },
    { grade: 5.5, count: 1 },
    { grade: 8.0, count: 1 },
    { grade: 9.5, count: 1 },
  ];
  const axis = distributionAxis(demo110, demo110Thresholds, counts);
  eqNum("1-10: count bei 4,0", axis.steps.find((s) => s.value === 4)?.count ?? null, 1);
  eqNum("1-10: count bei 9,5", axis.steps.find((s) => s.value === 9.5)?.count ?? null, 1);
  eqNum("1-10: count bei 6 (leer)", axis.steps.find((s) => s.value === 6)?.count ?? null, 0);
  // Werte außerhalb 1..6 (8, 9,5) liegen auf der Achse — nicht abgeschnitten wie bei 1..6-Hartkodierung.
  check(
    "1-10: Stufen über 6 vorhanden",
    axis.steps.some((s) => s.value === 8 && s.count === 1),
  );
}

// ---------- Bestehensgrenze / „nicht bestanden“ ----------

{
  // Auflösungsreihenfolge: passing_value (Migration 0020) schlägt jeden Fallback.
  eqNum(
    "1-10: passMark aus passing_value = 5 (unabhängig vom Fallback 30)",
    schemePassMark(demo110Pass, demo110Thresholds, 30),
    5,
  );
  eqNum(
    "1-10: passMark aus passing_value = 5 (Default-Fallback)",
    schemePassMark(demo110Pass, demo110Thresholds),
    5,
  );

  // Fallback-Parameter wirkt auf dem 1-6-Gradeschma (grade: Schwelle inklusiv p >= min_percent):
  // 40 % -> 4,0, 50 % -> 3,5, 30 % -> 4,5 (Seed-Tabelle).
  eqNum("1-6: passMark via Fallback 40 % = 4,0", schemePassMark(noten16, noten16Thresholds, 40), 4);
  eqNum("1-6: passMark via Fallback 50 % = 3,5", schemePassMark(noten16, noten16Thresholds, 50), 3.5);
  eqNum("1-6: passMark via Fallback 30 % = 4,5", schemePassMark(noten16, noten16Thresholds, 30), 4.5);
  // Funktions-Default ohne Parameter ist 50 %.
  eqNum("1-6: passMark Default (ohne Parameter) = 3,5", schemePassMark(noten16, noten16Thresholds), 3.5);

  // Achse mit Fallback 40 %: Grenze 4,0.
  const axis40 = distributionAxis(noten16, noten16Thresholds, [], 40);
  check("1-6 (40 %): 4,0 nicht failing", !axis40.steps.find((s) => s.value === 4)?.failing);
  check("1-6 (40 %): 4,25 failing", axis40.steps.find((s) => s.value === 4.25)?.failing === true);
  check("1-6 (40 %): 1 failing? nein", !axis40.steps.find((s) => s.value === 1)?.failing);
  // Achse mit Fallback 50 %: Grenze 3,5.
  const axis50 = distributionAxis(noten16, noten16Thresholds, [], 50);
  check("1-6 (50 %): 3,5 nicht failing", !axis50.steps.find((s) => s.value === 3.5)?.failing);
  check("1-6 (50 %): 3,75 failing", axis50.steps.find((s) => s.value === 3.75)?.failing === true);
}

{
  // 1-10 points ohne passing_value: Fallback-Schwellen INKLUSIV (p >= min_percent).
  eqNum("1-10: passMark via Fallback 40 % = 4,5", schemePassMark(demo110, demo110Thresholds, 40), 4.5);
  eqNum("1-10: passMark via Fallback 50 % = 5,5", schemePassMark(demo110, demo110Thresholds, 50), 5.5);
  eqNum("1-10: passMark via Fallback 30 % = 3,5", schemePassMark(demo110, demo110Thresholds, 30), 3.5);
  // Achse mit passing_value = 5 (Schema-Quelle): 5 nicht failing, 4,5 failing.
  const axis = distributionAxis(demo110Pass, demo110Thresholds, [], 40);
  check("1-10: 5 nicht failing", !axis.steps.find((s) => s.value === 5)?.failing);
  check("1-10: 4,5 failing", axis.steps.find((s) => s.value === 4.5)?.failing === true);
}

{
  // 15-0 points: Fallback 40 % -> 4 Punkte (inklusive Schwelle). Richtung: kleiner = failing.
  eqNum("15-0: passMark via Fallback 40 % = 4", schemePassMark(points150, points150Thresholds, 40), 4);
  eqNum("15-0: passMark via Fallback 50 % = 6", schemePassMark(points150, points150Thresholds, 50), 6);
  const axis = distributionAxis(points150, points150Thresholds, [], 40);
  check("15-0 (40 %): 4 nicht failing", !axis.steps.find((s) => s.value === 4)?.failing);
  check("15-0 (40 %): 3 failing", axis.steps.find((s) => s.value === 3)?.failing === true);
  check("15-0 (40 %): 15 nicht failing", !axis.steps.find((s) => s.value === 15)?.failing);
  // Richtung gespiegelt: isFailingValue points -> kleiner als Grenze failt.
  check("15-0: isFailingValue(3)", isFailingValue("points", 4, 3));
  check("15-0: isFailingValue(4) nein", !isFailingValue("points", 4, 4));
  check("1-6: isFailingValue(4,25)", isFailingValue("grade", 4, 4.25));
  check("1-6: ohne Grenze nie failing", !isFailingValue("grade", null, 6));
}

if (failures > 0) {
  throw new Error(`grade-distribution: ${failures} Check(s) fehlgeschlagen`);
}
console.log("grade-distribution.test.ts: alle Checks ok");
