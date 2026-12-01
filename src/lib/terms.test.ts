/**
 * Unit-Tests für die Halbjahres-Helfer (terms.ts).
 * Laufen mit dem Node-Built-in-Testrunner: pnpm test (node --test "src/lib/*.test.ts").
 */
import {
  DEFAULT_TERM_BOUNDARY,
  TERM_BOUNDARY_OPTIONS,
  formatBoundaryLabel,
  formatMonthDayDe,
  isTermFilter,
  termFilterChipLabel,
  termFilterLabel,
} from "./terms.ts";

let failures = 0;

function ok(name: string, cond: boolean): void {
  if (!cond) {
    failures++;
    console.error(`FAIL: ${name}`);
  }
}

function eq<T>(name: string, actual: T, expected: T): void {
  if (actual !== expected) {
    failures++;
    console.error(`FAIL: ${name} — expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

// --- Filterwerte ---
ok("hj1 ist gültiger Filter", isTermFilter("hj1"));
ok("hj2 ist gültiger Filter", isTermFilter("hj2"));
ok("null ist kein Filter", !isTermFilter(null));
ok("hj3 ist kein Filter", !isTermFilter("hj3"));

eq("Chip-Label null", termFilterChipLabel(null), "Alle");
eq("Chip-Label hj1", termFilterChipLabel("hj1"), "HJ1");
eq("Chip-Label hj2", termFilterChipLabel("hj2"), "HJ2");
eq("Label null", termFilterLabel(null), "Ganzjährig");
eq("Label hj1", termFilterLabel("hj1"), "Halbjahr 1");
eq("Label hj2", termFilterLabel("hj2"), "Halbjahr 2");

// --- Grenz-Optionen ---
eq("Default-Grenze", DEFAULT_TERM_BOUNDARY, "01-31");
// 31+29+31+30+31+30+31+31+30+31+30+31 = 366 Optionen (inkl. 29.02., ohne Jahr dauerhaft gültig).
eq("Anzahl Grenz-Optionen", TERM_BOUNDARY_OPTIONS.length, 366);
ok("enthält 01-31", TERM_BOUNDARY_OPTIONS.some((o) => o.value === "01-31"));
ok("enthält 02-29 (Schaltjahr)", TERM_BOUNDARY_OPTIONS.some((o) => o.value === "02-29"));
ok("enthält NICHT 02-30", !TERM_BOUNDARY_OPTIONS.some((o) => o.value === "02-30"));
ok("enthält NICHT 04-31", !TERM_BOUNDARY_OPTIONS.some((o) => o.value === "04-31"));
ok("enthält NICHT 13-01", !TERM_BOUNDARY_OPTIONS.some((o) => o.value === "13-01"));
// Sortiert nach Monat/Tag und alle Werte im Format MM-TT.
ok(
  "sortiert und wohlgeformt",
  TERM_BOUNDARY_OPTIONS.every((o, i) => {
    if (!/^\d{2}-\d{2}$/.test(o.value)) return false;
    if (i === 0) return true;
    return TERM_BOUNDARY_OPTIONS[i - 1].value < o.value;
  }),
);
// Anzeige-Labels deutsch.
eq("Label 01-31", TERM_BOUNDARY_OPTIONS.find((o) => o.value === "01-31")?.label, "31. Januar");
eq("Label 02-29", TERM_BOUNDARY_OPTIONS.find((o) => o.value === "02-29")?.label, "29. Februar");
eq("Label 12-24", TERM_BOUNDARY_OPTIONS.find((o) => o.value === "12-24")?.label, "24. Dezember");
eq("formatBoundaryLabel", formatBoundaryLabel("07-04"), "4. Juli");

// --- Tag ohne Jahr MM-TT als „TT. Monat“ ---
eq("Monat-Tag Default-Grenze", formatMonthDayDe("01-31"), "31. Januar");
eq("Monat-Tag einstellig", formatMonthDayDe("02-01"), "1. Februar");
eq("Monat-Tag Schaltjahr-Grenze", formatMonthDayDe("02-29"), "29. Februar");
eq("Monat-Tag Jahresende", formatMonthDayDe("12-31"), "31. Dezember");
eq("Monat-Tag März", formatMonthDayDe("03-15"), "15. März");
eq("Monat-Tag ungültig bleibt Eingabe", formatMonthDayDe("kaputt"), "kaputt");

if (failures > 0) {
  throw new Error(`terms: ${failures} Check(s) fehlgeschlagen`);
}
console.log("terms.test.ts: alle Checks ok");
