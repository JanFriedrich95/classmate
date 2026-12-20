/**
 * Unit-Tests für das >-100-%-Verhalten der Notenberechnung (grading-model.ts):
 * Bonuspunkte (Summe > Nenner) ergeben einen Prozentwert > 100 %, der nicht gekappt
 * wird; die Schwellen-Interpolation liefert dann die Bestnote der Skala (points: 15,
 * grade: 1) — ohne Fehlschlag oder negative Klammerung. Gespiegelt zu den Tests in
 * src-tauri/src/grading.rs.
 *
 * Lauf: pnpm test  (node --test "src/lib/*.test.ts")
 */
import {
  percentFromPoints,
  schemeValueForSumThresholds,
  valueFromPercent,
} from "./grading-model.ts";

/** Minimaler Schema-Ausschnitt für schemeValueForSumThresholds (lokal, damit das File standalone läuft). */
type SchemePick = {
  kind: "grade" | "points";
  rounding_mode: "none" | "ceil";
  min_value: number;
  max_value: number;
};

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
      : expected !== null && Number.isFinite(actual) && Math.abs(actual - expected) < 1e-9;
  check(name, ok, `expected ${expected}, got ${actual}`);
}

/** KMK-Schwellen (wie Migration 0006), als { value, min_percent }. */
const KMK = [
  { value: 15, min_percent: 95 },
  { value: 14, min_percent: 90 },
  { value: 10, min_percent: 70 },
  { value: 5, min_percent: 45 },
  { value: 0, min_percent: 0 },
];

/** Seed "Noten (1-6)": min_percent(v) = (6-v)*20 - 2,5 (bei 6 auf 0 gekappt). */
const NOTEN = Array.from({ length: 21 }, (_, i) => ({
  value: 6 - i * 0.25,
  min_percent: Math.max(0, i * 5 - 2.5),
}));

// --- percentFromPoints: > 100 % erlaubt, unten bei 0 gekappt ---
eqNum("27/25 = 108 % (nicht gekappt)", percentFromPoints(27, 25), 108);
eqNum("45/40 = 112,5 %", percentFromPoints(45, 40), 112.5);
eqNum("40/40 = 100 %", percentFromPoints(40, 40), 100);
eqNum("negative Summe kappen auf 0 %", percentFromPoints(-5, 40), 0);
eqNum("Nenner 0 -> null", percentFromPoints(5, 0), null);

// --- valueFromPercent: > 100 % -> Bestnote der Skala ---
eqNum("points 100 % -> 15", valueFromPercent("points", "none", 0, 15, KMK, 100), 15);
eqNum("points 108 % -> 15 (Bestnote)", valueFromPercent("points", "none", 0, 15, KMK, 108), 15);
eqNum("points 112,5 % -> 15", valueFromPercent("points", "none", 0, 15, KMK, 112.5), 15);
eqNum(
  "points 100,4 % mit ceil -> 15",
  valueFromPercent("points", "ceil", 0, 15, KMK, 100.4),
  15,
);
eqNum("points 95 % -> 15 (Grenze inklusiv)", valueFromPercent("points", "none", 0, 15, KMK, 95), 15);
eqNum("points 94,9 % -> 14", valueFromPercent("points", "none", 0, 15, KMK, 94.9), 14);
eqNum("grade 108 % -> 1 (Bestnote)", valueFromPercent("grade", "none", 1, 6, NOTEN, 108), 1);
eqNum("grade 100 % -> 1", valueFromPercent("grade", "none", 1, 6, NOTEN, 100), 1);
// grade-Schwellen INKLUSIV („ab Punktzahl“): exakt an der Schwelle gilt der Wert dieser Zeile.
eqNum("grade 97,5 % -> 1 (Grenze inklusiv)", valueFromPercent("grade", "none", 1, 6, NOTEN, 97.5), 1);
eqNum("grade 92,5 % -> 1,25 (Grenze inklusiv)", valueFromPercent("grade", "none", 1, 6, NOTEN, 92.5), 1.25);
eqNum("grade 87,5 % -> 1,5 (Grenze inklusiv)", valueFromPercent("grade", "none", 1, 6, NOTEN, 87.5), 1.5);
eqNum("grade 87,49 % -> 1,75 (knapp darunter)", valueFromPercent("grade", "none", 1, 6, NOTEN, 87.49), 1.75);
// Negative Prozentwerte erreichen keine Schwelle -> schlechtester Wert (kein negativer Wert).
eqNum("points -5 % -> 0 (schlechtester)", valueFromPercent("points", "none", 0, 15, KMK, -5), 0);
eqNum("grade -5 % -> 6 (schlechtester)", valueFromPercent("grade", "none", 1, 6, NOTEN, -5), 6);
eqNum("NaN -> null", valueFromPercent("points", "none", 0, 15, KMK, NaN), null);

// --- schemeValueForSumThresholds: Bonus-Summe -> Bestnote (End-to-End Frontend-Mirror) ---
const pointsScheme: SchemePick = {
  kind: "points",
  rounding_mode: "none",
  min_value: 0,
  max_value: 15,
};
const gradeScheme: SchemePick = {
  kind: "grade",
  rounding_mode: "none",
  min_value: 1,
  max_value: 6,
};

// 27/25 Punkte -> 108 % -> 15 Notenpunkte (Bestnote); Nenner ist die Aufgaben-Summe.
eqNum(
  "Summe 27 bei Aufgaben-Summe 25 (points-Schema) -> 15",
  schemeValueForSumThresholds(pointsScheme, KMK, 27, 25),
  15,
);
// 42/40 -> 105 % -> Note 1 (Bestnote).
eqNum(
  "Summe 42 bei Aufgaben-Summe 40 (grade-Schema) -> 1",
  schemeValueForSumThresholds(gradeScheme, NOTEN, 42, 40),
  1,
);
// Normale Summe unverändert: 15/40 -> 37,5 % -> Note 4,0 bei grade (37,5 % liegt exakt auf
// der 4,0-Schwelle, Grenze inklusiv) bzw. 0 Punkte bei KMK < 45 %.
eqNum(
  "Summe 15 bei Aufgaben-Summe 40 (grade-Schema) -> 4,0",
  schemeValueForSumThresholds(gradeScheme, NOTEN, 15, 40),
  4,
);
eqNum(
  "Summe 15 bei Aufgaben-Summe 40 (points-Schema) -> 0",
  schemeValueForSumThresholds(pointsScheme, KMK, 15, 40),
  0,
);

if (failures > 0) {
  throw new Error(`grading-model: ${failures} Check(s) fehlgeschlagen`);
}
console.log("grading-model.test.ts: alle Checks ok");
