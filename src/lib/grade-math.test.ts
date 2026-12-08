/**
 * Unit-Tests für grade-math.ts (Note bei X % der erreichbaren Punkte).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 * Erwartungswerte gespiegelt zu den Backend-Tests in src-tauri/src/grading.rs.
 */

import { gradeAtPercentOfMax } from "./grade-math.ts";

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

/** Seed "Noten (1-6)": min_percent(v) = (6-v)*20 - 2,5 (bei 6 auf 0 gekappt). */
const NOTEN = {
  kind: "grade" as const,
  rounding_mode: "none" as const,
  min_value: 1,
  max_value: 6,
  thresholds: Array.from({ length: 21 }, (_, i) => ({
    scheme_id: 0,
    value: 6 - i * 0.25,
    min_percent: Math.max(0, i * 5 - 2.5),
  })),
};

/** KMK-Standardtabelle (Prozentanteil -> Notenpunkte), wie in Migration 0006 geseeded. */
const KMK = {
  kind: "points" as const,
  rounding_mode: "none" as const,
  min_value: 0,
  max_value: 15,
  thresholds: [
    { scheme_id: 0, value: 15, min_percent: 95 },
    { scheme_id: 0, value: 14, min_percent: 90 },
    { scheme_id: 0, value: 13, min_percent: 85 },
    { scheme_id: 0, value: 12, min_percent: 80 },
    { scheme_id: 0, value: 11, min_percent: 75 },
    { scheme_id: 0, value: 10, min_percent: 70 },
    { scheme_id: 0, value: 9, min_percent: 65 },
    { scheme_id: 0, value: 8, min_percent: 60 },
    { scheme_id: 0, value: 7, min_percent: 55 },
    { scheme_id: 0, value: 6, min_percent: 50 },
    { scheme_id: 0, value: 5, min_percent: 45 },
    { scheme_id: 0, value: 4, min_percent: 40 },
    { scheme_id: 0, value: 3, min_percent: 33 },
    { scheme_id: 0, value: 2, min_percent: 27 },
    { scheme_id: 0, value: 1, min_percent: 20 },
    { scheme_id: 0, value: 0, min_percent: 0 },
  ],
};

// --- 'grade'-Schema: 50 % von 40 Punkten -> 3,5 (wie Backend-Test f(50.0) = 3.5) ---
eqNum(
  "grade, max 40, 50 % -> 3,5",
  gradeAtPercentOfMax({ maxPoints: 40, percent: 50, scheme: NOTEN, grade1From: null, grade6Upto: null }),
  3.5,
);
eqNum(
  "grade, max 40, 100 % -> 1",
  gradeAtPercentOfMax({ maxPoints: 40, percent: 100, scheme: NOTEN, grade1From: null, grade6Upto: null }),
  1,
);
eqNum(
  "grade, max 40, 0 % -> 6 (Fallback schlechtester Wert)",
  gradeAtPercentOfMax({ maxPoints: 40, percent: 0, scheme: NOTEN, grade1From: null, grade6Upto: null }),
  6,
);
// Dezimaler Nenner: 50 % von 33 P = 16,5 P = 50 %.
eqNum(
  "grade, max 33, 50 % -> 3,5",
  gradeAtPercentOfMax({ maxPoints: 33, percent: 50, scheme: NOTEN, grade1From: null, grade6Upto: null }),
  3.5,
);

// --- 'points'-Schema (KMK): 50 % -> 6 Punkte (Grenze inklusiv) ---
eqNum(
  "points (KMK), max 40, 50 % -> 6",
  gradeAtPercentOfMax({ maxPoints: 40, percent: 50, scheme: KMK, grade1From: null, grade6Upto: null }),
  6,
);
eqNum(
  "points (KMK), max 40, 95 % -> 15",
  gradeAtPercentOfMax({ maxPoints: 40, percent: 95, scheme: KMK, grade1From: null, grade6Upto: null }),
  15,
);

// --- Overrides nur bei 'grade': „1 ab 90 %“ reskaliert die Tabelle linear ---
// 50 % liegt zwischen reskalierter 3,25-Schwelle (48,46 %) und 3,0-Schwelle (53,08 %) -> 3,25.
eqNum(
  "grade mit Override 1 ab 90 %, 50 % -> 3,25",
  gradeAtPercentOfMax({ maxPoints: 40, percent: 50, scheme: NOTEN, grade1From: 90, grade6Upto: null }),
  3.25,
);
// 'points'-Schema ignoriert Overrides (KMK nicht übersteuerbar, wie exam_effective_thresholds).
eqNum(
  "points (KMK) mit Overrides -> unverändert 6 bei 50 %",
  gradeAtPercentOfMax({ maxPoints: 40, percent: 50, scheme: KMK, grade1From: 90, grade6Upto: 10 }),
  6,
);

// --- Berechenbarkeit: max_points oder Schwellen fehlen -> null ---
eqNum(
  "maxPoints null -> null",
  gradeAtPercentOfMax({ maxPoints: null, percent: 50, scheme: NOTEN, grade1From: null, grade6Upto: null }),
  null,
);
eqNum(
  "maxPoints 0 -> null",
  gradeAtPercentOfMax({ maxPoints: 0, percent: 50, scheme: NOTEN, grade1From: null, grade6Upto: null }),
  null,
);
eqNum(
  "maxPoints negativ -> null",
  gradeAtPercentOfMax({ maxPoints: -10, percent: 50, scheme: NOTEN, grade1From: null, grade6Upto: null }),
  null,
);
eqNum(
  "maxPoints NaN -> null",
  gradeAtPercentOfMax({ maxPoints: NaN, percent: 50, scheme: NOTEN, grade1From: null, grade6Upto: null }),
  null,
);
eqNum(
  "keine Schema-Schwellen -> null",
  gradeAtPercentOfMax({
    maxPoints: 40,
    percent: 50,
    scheme: { ...NOTEN, thresholds: [] },
    grade1From: null,
    grade6Upto: null,
  }),
  null,
);

if (failures > 0) {
  throw new Error(`${failures} Check(s) fehlgeschlagen`);
}
