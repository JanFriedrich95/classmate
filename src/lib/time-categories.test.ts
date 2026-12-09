/**
 * Unit-Tests für die Kategorie-Lookups (time-categories.ts): Name je ID, Farbton je
 * Position in der ID-sortierten Liste (zyklisch), Chart-Farbe. Laufen mit dem
 * Node-Built-in-Testrunner: pnpm test.
 */
import type { TimeCategory } from "./ipc.js";
import {
  CATEGORY_TONES,
  CATEGORY_TONE_HEX,
  categoryChartColor,
  categoryName,
  categoryTone,
} from "./time-categories.ts";

let failures = 0;

function ok(name: string, cond: boolean): void {
  if (!cond) {
    failures++;
    console.error(`FAIL: ${name}`);
  }
}

function eq<T>(name: string, actual: T, expected: T): void {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) {
    failures++;
    console.error(`FAIL: ${name} — expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

// Seed-Kategorien (IDs 1..6, Migration 0019) plus drei eigene.
const CATEGORIES: TimeCategory[] = [
  { id: 1, name: "unterricht" },
  { id: 2, name: "vorbereitung" },
  { id: 3, name: "nachbereitung" },
  { id: 4, name: "korrektur" },
  { id: 5, name: "konferenz" },
  { id: 6, name: "sonstiges" },
  { id: 7, name: "fortbildung" },
  { id: 8, name: "elternabend" },
  { id: 9, name: "teambesprechung" },
  { id: 10, name: "diverses" },
  { id: 11, name: "extra" },
];

// Namen werden per ID nachgeschlagen.
eq("categoryNameBekannte ID", categoryName(CATEGORIES, 4), "korrektur");
eq("categoryName unbekannte ID", categoryName(CATEGORIES, 99), "—");

// Farbton = Position in der ID-sortierten Liste; die Seed-IDs 1..6 bekommen exakt die
// bisherigen sechs Grundtöne (Appearance bleibt für Bestandsdaten identisch).
eq("categoryTone Seed 1..6", CATEGORIES.slice(0, 6).map((c) => categoryTone(CATEGORIES, c.id)),
  ["blue", "violet", "emerald", "amber", "rose", "cyan"]);

// Zyklisch: 11 Kategorien bei 10 Tönen -> ID 11 landet wieder auf dem ersten Ton.
eq("categoryTone zyklisch", categoryTone(CATEGORIES, 11), CATEGORY_TONES[0]);
eq("categoryTone Position 7", categoryTone(CATEGORIES, 7), "orange");

// Stabilität: gleiche Liste -> gleiche Töne (unabhängig von Aufrufreihenfolge).
eq("categoryTone stabil über Sessions", categoryTone(CATEGORIES, 8), "lime");

// Chart-Farbe ist der Hex-Wert des Tons.
eq("categoryChartColor", categoryChartColor(CATEGORIES, 1), CATEGORY_TONE_HEX.blue);
eq("categoryChartColor zyklisch", categoryChartColor(CATEGORIES, 11), CATEGORY_TONE_HEX[CATEGORY_TONES[0]]);
ok("alle Töne haben Hex-Farbe", CATEGORY_TONES.every((t) => /^#[0-9a-f]{6}$/.test(CATEGORY_TONE_HEX[t])));

if (failures > 0) {
  throw new Error(`time-categories: ${failures} Check(s) fehlgeschlagen`);
}
console.log("time-categories.test.ts: alle Checks ok");
