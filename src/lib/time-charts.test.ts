/**
 * Unit-Tests für die Auswertungs-Aggregationen (time-charts.ts).
 * Laufen mit dem Node-Built-in-Testrunner: pnpm test (node --test "src/lib/*.test.ts").
 */
import type { TimeCategory, TimeEntry } from "./ipc.js";
import {
  categoryDistribution,
  dailyTotals,
  daysOfYear,
  isoWeekOf,
  mondayOfIsoWeek,
  monthlySeries,
  rollingMonthKeys,
  sumByDimension,
  weeklySeries,
  yearMonthKeys,
  yearsOf,
} from "./time-charts.ts";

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

// Die sechs Seed-Kategorien (IDs 1..6, Migration 0019) in ID-Reihenfolge.
const CATEGORIES: TimeCategory[] = [
  { id: 1, name: "unterricht" },
  { id: 2, name: "vorbereitung" },
  { id: 3, name: "nachbereitung" },
  { id: 4, name: "korrektur" },
  { id: 5, name: "konferenz" },
  { id: 6, name: "sonstiges" },
];

let nextId = 1;
function entry(partial: Partial<TimeEntry> & { date: string; duration_minutes: number; category_id: number }): TimeEntry {
  return {
    id: nextId++,
    start_time: null,
    end_time: null,
    class_id: null,
    subject_id: null,
    exam_id: null,
    note: null,
    ...partial,
  };
}

// --- Monate ---
eq("rollingMonthKeys 12 Monate endet im Ankermonat", rollingMonthKeys("2026-03-15").at(-1), "2026-03");
eq("rollingMonthKeys startet 11 Monate früher", rollingMonthKeys("2026-03-15")[0], "2025-04");
eq("rollingMonthKeys über Jahresgrenze", rollingMonthKeys("2026-01-10", 3), ["2025-11", "2025-12", "2026-01"]);
eq("yearMonthKeys Länge", yearMonthKeys(2026).length, 12);
eq("yearMonthKeys Dezember", yearMonthKeys(2026).at(-1), "2026-12");
eq("yearsOf enthält Datensatz- und Fallback-Jahr, absteigend", yearsOf(
  [entry({ date: "2024-05-01", duration_minutes: 30, category_id: 1 })],
  2026,
), [2026, 2024]);

// --- ISO-Woche ---
eq("isoWeekOf Jahresanfang 2024", isoWeekOf("2024-01-01"), { weekYear: 2024, week: 1 });
eq("isoWeekOf 2023-01-01 liegt in 2022-W52", isoWeekOf("2023-01-01"), { weekYear: 2022, week: 52 });
eq("isoWeekOf 2020-12-31 ist 2020-W53", isoWeekOf("2020-12-31"), { weekYear: 2020, week: 53 });
eq("isoWeekOf 2026-03-04 ist 2026-W10", isoWeekOf("2026-03-04"), { weekYear: 2026, week: 10 });
eq("mondayOfIsoWeek 2026-W10", mondayOfIsoWeek(2026, 10), "2026-03-02");
eq("mondayOfIsoWeek 2022-W52 (Jahresgrenze)", mondayOfIsoWeek(2022, 52), "2022-12-26");

// --- Aggregationen ---
const entries = [
  entry({ date: "2026-03-02", duration_minutes: 45, category_id: 1, subject_id: 1, class_id: 10 }),
  entry({ date: "2026-03-03", duration_minutes: 30, category_id: 4, subject_id: 1, class_id: 10 }),
  entry({ date: "2026-03-09", duration_minutes: 60, category_id: 1, subject_id: 2, class_id: null }),
  entry({ date: "2026-02-10", duration_minutes: 90, category_id: 4, subject_id: 2, class_id: 10 }),
];

const months = ["2026-02", "2026-03"];
const series = monthlySeries(entries, months, CATEGORIES);
eq("monthlySeries eine Reihe je Kategorie", series.length, 6);
const unterricht = series.find((s) => s.category_id === 1);
eq("monthlySeries Unterricht Februar", unterricht?.data[0], 0);
eq("monthlySeries Unterricht März", unterricht?.data[1], 105);
const korrektur = series.find((s) => s.category_id === 4);
eq("monthlySeries Korrektur Februar", korrektur?.data[0], 90);
eq("monthlySeries Korrektur März", korrektur?.data[1], 30);

const weeks = weeklySeries(entries);
eq("weeklySeries belegte Wochen", weeks.map((w) => w.key), ["2026-W07", "2026-W10", "2026-W11"]);
eq("weeklySeries Summe W10", weeks.find((w) => w.key === "2026-W10")?.minutes, 75);
eq("weeklySeries Summe W07", weeks.find((w) => w.key === "2026-W07")?.minutes, 90);
eq("weeklySeries Summe W11", weeks.find((w) => w.key === "2026-W11")?.minutes, 60);
eq("weeklySeries leer ohne Einträge", weeklySeries([]), []);

const dist = categoryDistribution(entries, CATEGORIES);
eq("categoryDistribution Unterricht gesamt", dist.find((d) => d.category_id === 1)?.minutes, 105);
eq("categoryDistribution Korrektur gesamt", dist.find((d) => d.category_id === 4)?.minutes, 120);
eq("categoryDistribution alle Kategorien présentes", dist.length, 6);

const bySubject = sumByDimension(entries, "subject_id");
eq("sumByDimension Fach-Sortierung", bySubject.map((s) => s.id), [2, 1]);
eq("sumByDimension Fach 2 Minuten", bySubject[0]?.minutes, 150);

const byClass = sumByDimension(entries, "class_id");
eq("sumByDimension Klasse 10 Minuten", byClass.find((c) => c.id === 10)?.minutes, 165);
eq("sumByDimension ohne Klasse", byClass.find((c) => c.id === null)?.minutes, 60);

eq("dailyTotals", dailyTotals(entries)["2026-03-02"], 45);
eq("daysOfYear Länge (kein Schaltjahr)", daysOfYear(2026).length, 365);
eq("daysOfYear Länge (Schaltjahr)", daysOfYear(2028).length, 366);
eq("daysOfYear erster/letzter Tag", [daysOfYear(2026)[0], daysOfYear(2026).at(-1)], ["2026-01-01", "2026-12-31"]);

if (failures > 0) {
  throw new Error(`time-charts: ${failures} Check(s) fehlgeschlagen`);
}
console.log("time-charts.test.ts: alle Checks ok");
