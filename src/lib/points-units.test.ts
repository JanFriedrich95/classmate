/**
 * Unit-Tests für die Umrechnung Prozent <-> absolute Punkte (points-units.ts).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import {
  isPointsModeAvailable,
  percentToPoints,
  pointsToPercent,
} from "./points-units.ts";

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

// --- Verfügbarkeit des Punkt-Modus (Randfall max_points = 0 / nicht gesetzt) ---
check("maxPoints 40 -> Punkt-Modus verfügbar", isPointsModeAvailable(40));
check("maxPoints 0 -> Punkt-Modus NICHT verfügbar", !isPointsModeAvailable(0));
check("maxPoints null -> Punkt-Modus NICHT verfügbar", !isPointsModeAvailable(null));
check("maxPoints negativ -> nicht verfügbar", !isPointsModeAvailable(-5));
check("maxPoints NaN -> nicht verfügbar", !isPointsModeAvailable(NaN));

// --- Prozent -> Punkte ---
eqNum("100 % von 40 = 40 P", percentToPoints(100, 40), 40);
eqNum("97,5 % von 40 = 39 P", percentToPoints(97.5, 40), 39);
eqNum("50 % von 25 = 12,5 P", percentToPoints(50, 25), 12.5);
eqNum("97,5 % von 25 = 24,375 P", percentToPoints(97.5, 25), 24.375);
eqNum("0 % von 40 = 0 P", percentToPoints(0, 40), 0);

// --- Punkte -> Prozent ---
eqNum("40 P von 40 = 100 %", pointsToPercent(40, 40), 100);
eqNum("39 P von 40 = 97,5 %", pointsToPercent(39, 40), 97.5);
eqNum("24,375 P von 25 = 97,5 %", pointsToPercent(24.375, 25), 97.5);
eqNum("27 P von 25 = 108 % (Bonus, nicht gekappt)", pointsToPercent(27, 25), 108);
eqNum("0 P von 40 = 0 %", pointsToPercent(0, 40), 0);
// Ungültige Nenner -> null (gespiegelt zu percent_from_points: None bei Nenner <= 0).
eqNum("Punkte bei maxPoints 0 -> null", pointsToPercent(5, 0), null);
eqNum("Punkte bei maxPoints null/negativ -> null", pointsToPercent(5, -1), null);
eqNum("NaN-Punkte -> null", pointsToPercent(NaN, 40), null);

// --- Hin- und Rückrechnung (Verlustminimierung: volle interne Genauigkeit) ---
for (const [percent, max] of [
  [97.5, 40],
  [97.5, 25],
  [33.3333, 3],
  [0, 40],
  [100, 40],
] as const) {
  const points = percentToPoints(percent, max);
  eqNum(`Roundtrip ${percent} % von ${max} P`, pointsToPercent(points, max), percent);
}

if (failures > 0) {
  throw new Error(`points-units: ${failures} Check(s) fehlgeschlagen`);
}
console.log("points-units.test.ts: alle Checks ok");
