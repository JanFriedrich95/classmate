/**
 * Reine Aggregations-Hilfen für die Auswertungs-Ansicht (/time, „Auswertung“).
 * Ohne Abhängigkeiten (kein chart.js, kein DOM), damit sie per Node-Testrunner
 * geprüft werden können (pnpm test). Die Charts bekommen fertige Datenreihen.
 */

import type { TimeCategory, TimeEntry } from "./ipc.js";
import { parseIsoDate, shiftMonth } from "./time-utils.ts";

// ---------- Monate ----------

/** Die `count` Monate (JJJJ-MM) endend mit dem Monat von `anchorIso`, aufsteigend. */
export function rollingMonthKeys(anchorIso: string, count = 12): string[] {
  const anchor = anchorIso.slice(0, 7);
  return Array.from({ length: count }, (_, i) => shiftMonth(anchor, i - (count - 1)));
}

/** Alle 12 Monate (JJJJ-MM) des Kalenderjahrs, aufsteigend. */
export function yearMonthKeys(year: number): string[] {
  return Array.from({ length: 12 }, (_, i) => `${year}-${String(i + 1).padStart(2, "0")}`);
}

/** Alle im Datensatz vorkommenden Jahre (absteigend), plus `fallbackYear`, ohne Dubletten. */
export function yearsOf(entries: TimeEntry[], fallbackYear: number): number[] {
  const years = new Set<number>([fallbackYear]);
  for (const entry of entries) years.add(Number(entry.date.slice(0, 4)));
  return [...years].sort((a, b) => b - a);
}

/**
 * Gestapelte Monatsreihe: für jeden Monat aus `months` die Minuten je Kategorie.
 * Rückgabe: ein Eintrag je Kategorie aus `categories` (ID-Reihenfolge) mit einem
 * Datenpunkt pro Monat — direkt als Chart.js-Datasets verwendbar.
 */
export function monthlySeries(
  entries: TimeEntry[],
  months: string[],
  categories: TimeCategory[],
): { category_id: number; data: number[] }[] {
  const perMonth = new Map<string, Map<number, number>>();
  for (const month of months) perMonth.set(month, new Map());
  for (const entry of entries) {
    const month = entry.date.slice(0, 7);
    const bucket = perMonth.get(month);
    if (!bucket) continue;
    bucket.set(entry.category_id, (bucket.get(entry.category_id) ?? 0) + entry.duration_minutes);
  }
  return categories.map((category) => ({
    category_id: category.id,
    data: months.map((month) => perMonth.get(month)?.get(category.id) ?? 0),
  }));
}

// ---------- ISO-Kalenderwochen ----------

/** ISO-Kalenderwoche eines Datums: { weekYear, week } (z. B. 2023-01-01 -> 2022-W52). */
export function isoWeekOf(iso: string): { weekYear: number; week: number } {
  const d = parseIsoDate(iso);
  const day = d.getDay() || 7; // 1 = Mo … 7 = So
  d.setDate(d.getDate() + 4 - day); // Donnerstag der Woche bestimmt das ISO-Jahr
  const weekYear = d.getFullYear();
  const jan4 = new Date(weekYear, 0, 4);
  const jan4Day = jan4.getDay() || 7;
  const week1Monday = new Date(weekYear, 0, 4 - (jan4Day - 1));
  const week = Math.round((d.getTime() - week1Monday.getTime()) / (7 * 86400000)) + 1;
  return { weekYear, week };
}

/** Montag (ISO-Datum) der ISO-Kalenderwoche `week` im ISO-Jahr `weekYear`. */
export function mondayOfIsoWeek(weekYear: number, week: number): string {
  const jan4 = new Date(weekYear, 0, 4);
  const jan4Day = jan4.getDay() || 7;
  const week1Monday = new Date(weekYear, 0, 4 - (jan4Day - 1));
  const monday = new Date(week1Monday.getTime() + (week - 1) * 7 * 86400000);
  const m = String(monday.getMonth() + 1).padStart(2, "0");
  const day = String(monday.getDate()).padStart(2, "0");
  return `${monday.getFullYear()}-${m}-${day}`;
}

/**
 * Wochen-Summen: ein Eintrag je belegter ISO-Kalenderwoche, aufsteigend sortiert.
 * `key` ist „JJJJ-Www“ (z. B. „2025-W07"), `weekStart` der Montag als ISO-Datum.
 */
export function weeklySeries(entries: TimeEntry[]): { key: string; weekStart: string; minutes: number }[] {
  const perWeek = new Map<string, { weekStart: string; minutes: number }>();
  for (const entry of entries) {
    const { weekYear, week } = isoWeekOf(entry.date);
    const key = `${weekYear}-W${String(week).padStart(2, "0")}`;
    const bucket = perWeek.get(key) ?? { weekStart: mondayOfIsoWeek(weekYear, week), minutes: 0 };
    bucket.minutes += entry.duration_minutes;
    perWeek.set(key, bucket);
  }
  return [...perWeek.entries()]
    .map(([key, value]) => ({ key, ...value }))
    .sort((a, b) => a.weekStart.localeCompare(b.weekStart));
}

// ---------- Kategorie-Verteilung ----------

/** Minuten je Kategorie (alle Kategorien aus `categories` enthalten, auch mit 0). */
export function categoryDistribution(
  entries: TimeEntry[],
  categories: TimeCategory[],
): { category_id: number; minutes: number }[] {
  const totals = new Map<number, number>();
  for (const entry of entries) {
    totals.set(entry.category_id, (totals.get(entry.category_id) ?? 0) + entry.duration_minutes);
  }
  return categories.map((category) => ({ category_id: category.id, minutes: totals.get(category.id) ?? 0 }));
}

// ---------- Aufschlüsselung nach Fach / Klasse ----------

/**
 * Summen-Minuten je Ausprägung eines Dimensionsfelds (subject_id oder class_id),
 * absteigend sortiert. Einträge ohne Verknüpfung landen unter `null` („—“).
 */
export function sumByDimension(
  entries: TimeEntry[],
  field: "subject_id" | "class_id",
): { id: number | null; minutes: number }[] {
  const totals = new Map<number | null, number>();
  for (const entry of entries) {
    const id = entry[field];
    totals.set(id, (totals.get(id) ?? 0) + entry.duration_minutes);
  }
  return [...totals.entries()]
    .map(([id, minutes]) => ({ id, minutes }))
    .sort((a, b) => b.minutes - a.minutes || String(a.id).localeCompare(String(b.id)));
}

// ---------- Tages-Heatmap ----------

/** Gesamtminuten je ISO-Datum (nur Tage mit Einträgen). */
export function dailyTotals(entries: TimeEntry[]): Record<string, number> {
  const totals: Record<string, number> = {};
  for (const entry of entries) {
    totals[entry.date] = (totals[entry.date] ?? 0) + entry.duration_minutes;
  }
  return totals;
}

/** Alle ISO-Daten eines Kalenderjahrs (JJJJ-MM-TT), aufsteigend. */
export function daysOfYear(year: number): string[] {
  const days: string[] = [];
  const d = new Date(year, 0, 1);
  while (d.getFullYear() === year) {
    const m = String(d.getMonth() + 1).padStart(2, "0");
    const day = String(d.getDate()).padStart(2, "0");
    days.push(`${year}-${m}-${day}`);
    d.setDate(d.getDate() + 1);
  }
  return days;
}
