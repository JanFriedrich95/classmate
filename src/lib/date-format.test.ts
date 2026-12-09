/**
 * Unit-Tests für die zentralen Datums-Helfer (date-format.ts).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import { formatDateDe, formatDateLongDe, formatDateShortDe, formatDateWeekdayDe } from "./date-format.ts";

let failures = 0;

function eq(name: string, actual: string, expected: string): void {
  if (actual !== expected) {
    failures++;
    console.error(`FAIL: ${name} — expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

// --- Langformat TT.MM.JJJJ ---
eq("Langformat einstelliger Tag/Monat", formatDateDe("2026-11-30"), "30.11.2026");
eq("Langformat mit führender Null", formatDateDe("2026-01-05"), "05.01.2026");
eq("Jahreswechsel", formatDateDe("2025-12-31"), "31.12.2025");
eq("Langformat anderes Jahr", formatDateDe("1999-02-01"), "01.02.1999");

// --- Kurzformat TT.MM. ---
eq("Kurzformat", formatDateShortDe("2026-11-30"), "30.11.");
eq("Kurzformat mit führender Null", formatDateShortDe("2026-01-05"), "05.01.");
eq("Kurzformat Jahreswechsel", formatDateShortDe("2025-12-31"), "31.12.");

// --- Langformat mit Wochentag: „Mittwoch, 9. Dezember 2026“ ---
eq("Langformat Wochentag", formatDateLongDe("2026-12-09"), "Mittwoch, 9. Dezember 2026");
eq("Langformat Montag", formatDateLongDe("2026-06-15"), "Montag, 15. Juni 2026");
eq("Langformat einstelliger Tag ohne führende Null", formatDateLongDe("2026-01-01"), "Donnerstag, 1. Januar 2026");
eq("Langformat Jahreswechsel", formatDateLongDe("2025-12-31"), "Mittwoch, 31. Dezember 2025");

// --- Wochentag + Langformat ohne Jahr: „Mittwoch, 9. Dezember“ ---
eq("Wochentag-Format", formatDateWeekdayDe("2026-12-09"), "Mittwoch, 9. Dezember");
eq("Wochentag-Format anderer Monat", formatDateWeekdayDe("2027-03-01"), "Montag, 1. März");

if (failures > 0) {
  throw new Error(`date-format: ${failures} Check(s) fehlgeschlagen`);
}
console.log("date-format.test.ts: alle Checks ok");
