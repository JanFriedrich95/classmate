/**
 * Unit-Tests für die Dashboard-Hilfsfunktionen (dashboard-utils.ts).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import { dayDiff, formatHoursDe, relativeDateLabel, whenLabel } from "./dashboard-utils.ts";

let failures = 0;

function eq(name: string, actual: unknown, expected: unknown): void {
  const ok =
    typeof actual === "object" && typeof expected === "object"
      ? JSON.stringify(actual) === JSON.stringify(expected)
      : actual === expected;
  if (!ok) {
    failures++;
    console.error(`FAIL: ${name} — expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

const TODAY = "2026-06-15";

// --- dayDiff ---
eq("dayDiff heute", dayDiff("2026-06-15", TODAY), 0);
eq("dayDiff morgen", dayDiff("2026-06-16", TODAY), 1);
eq("dayDiff gestern", dayDiff("2026-06-14", TODAY), -1);
eq("dayDiff +16 Tage", dayDiff("2026-07-01", TODAY), 16);
eq("dayDiff Monatsgrenze", dayDiff("2026-07-01", "2026-06-30"), 1);
eq("dayDiff Jahresgrenze", dayDiff("2027-01-01", "2026-12-31"), 1);

// --- whenLabel ---
eq("whenLabel heute", whenLabel("2026-06-15", TODAY), "Heute");
eq("whenLabel morgen", whenLabel("2026-06-16", TODAY), "Morgen");
eq("whenLabel übermorgen", whenLabel("2026-06-17", TODAY), "Übermorgen");
eq("whenLabel später", whenLabel("2026-06-20", TODAY), "20.06.2026");
eq("whenLabel vergangen", whenLabel("2026-06-10", TODAY), "10.06.2026");

// --- relativeDateLabel ---
eq("relative heute", relativeDateLabel("2026-06-15", TODAY), "heute");
eq("relative gestern", relativeDateLabel("2026-06-14", TODAY), "gestern");
eq("relative älter", relativeDateLabel("2026-06-13", TODAY), "13.06.");
eq("relative Zukunft", relativeDateLabel("2026-07-01", TODAY), "01.07.");

// --- formatHoursDe ---
eq("0 Minuten", formatHoursDe(0), "0 h");
eq("volle Stunde ohne Nachkommastelle", formatHoursDe(60), "1 h");
eq("volle Stunden", formatHoursDe(720), "12 h");
eq("Stunden mit halber Nachkommastelle", formatHoursDe(750), "12,5 h");
eq("unter einer Stunde", formatHoursDe(45), "0,8 h");
eq("Minuswert", formatHoursDe(-90), "-1,5 h");

if (failures > 0) {
  throw new Error(`dashboard-utils: ${failures} Check(s) fehlgeschlagen`);
}
console.log("dashboard-utils.test.ts: alle Checks ok");
