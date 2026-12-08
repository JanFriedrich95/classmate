/**
 * Reine Aggregations-Hilfen für die Auswertungs-Ansicht (/time, „Auswertung“).
 * Ohne Abhängigkeiten (kein chart.js, kein DOM), damit sie per Node-Testrunner
 * geprüft werden können (pnpm test). Die Charts bekommen fertige Datenreihen.
 */

import type { TimeEntry, TimeEntryCategory } from "./ipc.js";
import { parseIsoDate, shiftMonth, TIME_CATEGORIES } from "./time-utils.ts";

// ---------- Farben ----------

/**
 * Feste Farbskala je Kategorie für die Charts (Tailwind-500-Shades, passend zur
 * .time-cat-Skala in app.css: blue/violet/emerald/amber/rose/cyan). Funktioniert auf
 * hellem und dunklem Hintergrund; Achsen/Grid/Tooltip kommen dagegen theme-abhängig
 * aus den CSS-Variablen (siehe time-chart-theme.ts).
 */
export const CATEGORY_CHART_COLORS: Record<TimeEntryCategory, string> = {
  unterricht: "#3b82f6", // blue-500
  vorbereitung: "#8b5cf6", // violet-500
  nachbereitung: "#10b981", // emerald-500
  korrektur: "#f59e0b", // amber-500
  konferenz: "#f43f5e", // rose-500
  sonstiges: "#06b6d4", // cyan-500
};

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
 * Rückgabe: ein Eintrag je Kategorie (Reihenfolge = TIME_CATEGORIES) mit einem
 * Datenpunkt pro Monat — direkt als Chart.js-Datasets verwendbar.
 */
export function monthlySeries(
  entries: TimeEntry[],
  months: string[],
): { category: TimeEntryCategory; data: number[] }[] {
  const perMonth = new Map<string, Map<TimeEntryCategory, number>>();
  for (const month of months) perMonth.set(month, new Map());
  for (const entry of entries) {
    const month = entry.date.slice(0, 7);
    const bucket = perMonth.get(month);
    if (!bucket) continue;
    bucket.set(entry.category, (bucket.get(entry.category) ?? 0) + entry.duration_minutes);
  }
  return TIME_CATEGORIES.map((category) => ({
    category,
    data: months.map((month) => perMonth.get(month)?.get(category) ?? 0),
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

/** Minuten je Kategorie (alle Kategorien enthalten, auch mit 0). */
export function categoryDistribution(entries: TimeEntry[]): { category: TimeEntryCategory; minutes: number }[] {
  const totals = new Map<TimeEntryCategory, number>();
  for (const entry of entries) {
    totals.set(entry.category, (totals.get(entry.category) ?? 0) + entry.duration_minutes);
  }
  return TIME_CATEGORIES.map((category) => ({ category, minutes: totals.get(category) ?? 0 }));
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
