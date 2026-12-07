/**
 * Unit-Tests für die konfigurierbaren Viertelschritt-Zeichen (quarter-chars.ts).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */

import {
  DEFAULT_QUARTER_CHARS,
  QUARTER_CHAR_KEYS,
  applyQuarterStep,
  labelOf,
  quarterStepForKey,
  validateQuarterChar,
  validateQuarterCharsDistinct,
  type QuarterChars,
} from "./quarter-chars.ts";

let failures = 0;

function check(name: string, condition: boolean, detail = ""): void {
  if (!condition) {
    failures++;
    console.error(`FAIL: ${name}${detail ? ` — ${detail}` : ""}`);
  }
}

function eq<T>(name: string, actual: T, expected: T): void {
  check(name, Object.is(actual, expected), `erwartet ${String(expected)}, erhalten ${String(actual)}`);
}

const DEFAULTS: QuarterChars = { ...DEFAULT_QUARTER_CHARS };

// Defaults gespiegelt zu Migration 0016.
eq("default step25", DEFAULT_QUARTER_CHARS.step25, "#");
eq("default step50", DEFAULT_QUARTER_CHARS.step50, ".");
eq("default step75", DEFAULT_QUARTER_CHARS.step75, "^");
eq("key step25", QUARTER_CHAR_KEYS.step25, "quarter_char_25");
eq("key step50", QUARTER_CHAR_KEYS.step50, "quarter_char_50");
eq("key step75", QUARTER_CHAR_KEYS.step75, "quarter_char_75");

// Validierung: Buchstaben/Symbole ok, Ziffern/Komma/mehrfach/leer abgelehnt.
eq("letter ok", validateQuarterChar("q"), null);
eq("symbol ok", validateQuarterChar("#"), null);
eq("umlaut ok", validateQuarterChar("ä"), null);
check("digit rejected", validateQuarterChar("5") !== null);
check("comma rejected", validateQuarterChar(",") !== null);
check("empty rejected", validateQuarterChar("") !== null);
check("multi rejected", validateQuarterChar("##") !== null);
check("space rejected", validateQuarterChar(" ") !== null);

// Kollisionen abgelehnt.
eq("defaults distinct", validateQuarterCharsDistinct(DEFAULTS), null);
const colliding: QuarterChars = { step25: "#", step50: "#", step75: "^" };
check("collision rejected", (validateQuarterCharsDistinct(colliding) ?? "").includes("#"));

// Semantik: Wert + Zeichen -> Nachkommaanteil.
eq("2 + step25", applyQuarterStep("2", "step25"), "2,25");
eq("2 + step50", applyQuarterStep("2", "step50"), "2,5");
eq("2 + step75", applyQuarterStep("2", "step75"), "2,75");
eq("3 + step25", applyQuarterStep("3", "step25"), "3,25");

// Ohne Ziffer: beginnen bei 0,25 / 0,5 / 0,75.
eq("empty + step25", applyQuarterStep("", "step25"), "0,25");
eq("empty + step50", applyQuarterStep("", "step50"), "0,5");
eq("empty + step75", applyQuarterStep("", "step75"), "0,75");

// Idempotent bei wiederholtem Zeichen.
eq("2,25 + step25", applyQuarterStep("2,25", "step25"), "2,25");
eq("2,5 + step50", applyQuarterStep("2,5", "step50"), "2,5");
eq("2,75 + step75", applyQuarterStep("2,75", "step75"), "2,75");

// Freier Dezimalwert wird vom Schritt ersetzt (Basis = Teil vor dem Komma); die reine
// Komma-Eingabe „2,3“ bleibt unangetastet, solange nicht das Zeichen getippt wird.
eq("2,3 + step50", applyQuarterStep("2,3", "step50"), "2,5");

// Key-Mapping respektiert die Konfiguration, ignoriert Steuerzeichen.
eq("key #", quarterStepForKey("#", DEFAULTS), "step25");
eq("key .", quarterStepForKey(".", DEFAULTS), "step50");
eq("key ^", quarterStepForKey("^", DEFAULTS), "step75");
eq("key comma", quarterStepForKey(",", DEFAULTS), null);
eq("key Enter", quarterStepForKey("Enter", DEFAULTS), null);
eq("key ArrowRight", quarterStepForKey("ArrowRight", DEFAULTS), null);
const custom: QuarterChars = { step25: "q", step50: "w", step75: "e" };
eq("custom q", quarterStepForKey("q", custom), "step25");
eq("custom old #", quarterStepForKey("#", custom), null);

eq("label step25", labelOf("step25"), "x,25");
eq("label step50", labelOf("step50"), "x,5");
eq("label step75", labelOf("step75"), "x,75");

if (failures > 0) {
  throw new Error(`${failures} Check(s) fehlgeschlagen`);
}
