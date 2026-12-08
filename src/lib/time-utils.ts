/**
 * Reine Hilfsfunktionen für die Zeiterfassung (/time) — ohne Abhängigkeiten,
 * damit sie per Node-Testrunner (node --test, pnpm test) geprüft werden können.
 *
 * Datumsangaben sind überall ISO JJJJ-MM-TT; Uhrzeiten HH:MM. Alle Berechnungen
 * arbeiten in der lokalen Zeitzone des Browsers (bewusst: die App ist lokal, es
 * gibt keine Server-Zeitzone).
 */

import type { TimeEntryCategory } from "./ipc.js";

// ---------- Kategorien ----------

/** Alle erlaubten Kategorien in fester Reihenfolge (Dropdowns, Farbskala). */
export const TIME_CATEGORIES: TimeEntryCategory[] = [
  "unterricht",
  "vorbereitung",
  "nachbereitung",
  "korrektur",
  "konferenz",
  "sonstiges",
];

/** Deutsche Anzeige-Labels je Kategorie. */
export const TIME_CATEGORY_LABELS: Record<TimeEntryCategory, string> = {
  unterricht: "Unterricht",
  vorbereitung: "Vorbereitung",
  nachbereitung: "Nachbereitung",
  korrektur: "Korrektur",
  konferenz: "Konferenz",
  sonstiges: "Sonstiges",
};

// ---------- Datum ----------

/** Heutiges Datum als ISO JJJJ-MM-TT (lokale Zeit). */
export function todayIso(): string {
  const now = new Date();
  return toIsoDate(now);
}

/** Date-Objekt als ISO JJJJ-MM-TT (lokale Zeit, nicht UTC). */
export function toIsoDate(d: Date): string {
  const year = d.getFullYear();
  const month = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${year}-${month}-${day}`;
}

/** Parst ISO JJJJ-MM-TT zu einem lokalen Date (Mitternacht). Wirft bei ungültigem Format. */
export function parseIsoDate(iso: string): Date {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!match) throw new Error(`Ungültiges Datum „${iso}“ (erwartet JJJJ-MM-TT).`);
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const d = new Date(year, month - 1, day);
  if (d.getFullYear() !== year || d.getMonth() !== month - 1 || d.getDate() !== day) {
    throw new Error(`Ungültiges Datum „${iso}“ (Kalendertag existiert nicht).`);
  }
  return d;
}

/** Addiert `days` Tage auf ein ISO-Datum und liefert ISO zurück. */
export function addDaysIso(iso: string, days: number): string {
  const d = parseIsoDate(iso);
  d.setDate(d.getDate() + days);
  return toIsoDate(d);
}

/** ISO-Datum des Montags der Woche, in der `iso` liegt (Woche = Mo–So). */
export function mondayOfWeek(iso: string): string {
  const d = parseIsoDate(iso);
  const day = d.getDay(); // 0 = So, 1 = Mo, …
  const diff = (day + 6) % 7; // Tage seit Montag
  d.setDate(d.getDate() - diff);
  return toIsoDate(d);
}

/** Die 7 ISO-Daten (Mo–So) der Woche, in der `iso` liegt. */
export function weekDays(iso: string): string[] {
  const monday = mondayOfWeek(iso);
  return Array.from({ length: 7 }, (_, i) => addDaysIso(monday, i));
}

/** ISO-Datum des ersten Tags des Monats von `yyyyMm` (JJJJ-MM). */
export function firstOfMonth(yyyyMm: string): string {
  return `${yyyyMm}-01`;
}

/** ISO-Datum des letzten Tags des Monats von `yyyyMm` (JJJJ-MM). */
export function lastOfMonth(yyyyMm: string): string {
  const [year, month] = yyyyMm.split("-").map(Number);
  return toIsoDate(new Date(year, month, 0)); // Tag 0 des Folgemonats = letzter Tag
}

/** JJJJ-MM des Monats, in dem `iso` liegt. */
export function monthOfIso(iso: string): string {
  return iso.slice(0, 7);
}

/** JJJJ-MM des Folgemonats (bzw. Vormonats bei negativem delta). */
export function shiftMonth(yyyyMm: string, delta: number): string {
  const [year, month] = yyyyMm.split("-").map(Number);
  const d = new Date(year, month - 1 + delta, 1);
  const m = String(d.getMonth() + 1).padStart(2, "0");
  return `${d.getFullYear()}-${m}`;
}

/**
 * Alle Tage des Monats `yyyyMm` als 6 Wochen à 7 Tage (Mo–So), inkl. der
 * Randtage aus Vor-/Folgemonat. Flach, Index 0 = Montag der ersten Woche.
 */
export function monthGridDays(yyyyMm: string): string[] {
  const first = firstOfMonth(yyyyMm);
  const monday = mondayOfWeek(first);
  return Array.from({ length: 42 }, (_, i) => addDaysIso(monday, i));
}

/** Wochentagsnamen Mo–So (Index 0 = Montag). */
export const WEEKDAY_NAMES_DE = ["Mo", "Di", "Mi", "Do", "Fr", "Sa", "So"] as const;

/** Deutscher Monatsname (1-basiert, z. B. 1 = „Januar“). */
export function monthNameDe(month1: number): string {
  return [
    "Januar", "Februar", "März", "April", "Mai", "Juni",
    "Juli", "August", "September", "Oktober", "November", "Dezember",
  ][month1 - 1];
}

// ---------- Uhrzeit ----------

/** Prüft HH:MM (00:00 bis 23:59). */
export function isValidHhmm(value: string): boolean {
  const match = /^([01]\d|2[0-3]):([0-5]\d)$/.exec(value);
  return match !== null;
}

/** HH:MM in Minuten seit Mitternacht. */
export function hhmmToMinutes(value: string): number {
  return Number(value.slice(0, 2)) * 60 + Number(value.slice(3, 5));
}

/** Minuten seit Mitternacht als HH:MM. */
export function minutesToHhmm(minutes: number): string {
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return `${String(h).padStart(2, "0")}:${String(m).padStart(2, "0")}`;
}

/**
 * Fensterdauer in Minuten zwischen start und end (HH:MM). Mitternachtüberschreitung:
 * end < start wird als +24 h interpretiert (identisch zur Backend-Validierung).
 */
export function timeWindowMinutes(start: string, end: string): number {
  let window = hhmmToMinutes(end) - hhmmToMinutes(start);
  if (window < 0) window += 1440;
  return window;
}

/** Rundet Minuten seit Mitternacht auf das 15-Minuten-Raster (kaufmännisch). */
export function roundToQuarterHour(minutes: number): number {
  return Math.round(minutes / 15) * 15;
}

/** Dauer in Minuten als kompaktes Label, z. B. 90 -> „1:30 h“, 45 -> „45 Min“. */
export function formatDuration(minutes: number): string {
  if (minutes < 60) return `${minutes} Min`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m === 0 ? `${h} h` : `${h}:${String(m).padStart(2, "0")} h`;
}

// ---------- Wochen-Grid-Geometrie ----------

/** Erste sichtbare Stunde der Zeitskala (07:00). */
export const DAY_START_HOUR = 7;
/** Letzte sichtbare Stunde der Zeitskala (19:00, exklusiv). */
export const DAY_END_HOUR = 19;
/** Sichtbare Spanne in Minuten. */
export const DAY_SPAN_MINUTES = (DAY_END_HOUR - DAY_START_HOUR) * 60;

/** Minuten seit DAY_START_HOUR für eine HH:MM-Uhrzeit (Werte außerhalb der Skala erlaubt). */
export function minutesSinceDayStart(hhmm: string): number {
  return hhmmToMinutes(hhmm) - DAY_START_HOUR * 60;
}

/**
 * Position (top in %) und Höhe (in %) eines Blocks innerhalb der Tagesspalte
 * (Höhe 100 % = DAY_SPAN_MINUTES). Mitternachtüberschreitung wird über die
 * Fensterdauer (timeWindowMinutes) abgebildet.
 */
export function blockGeometry(start: string, end: string): { top: number; height: number } {
  const top = minutesSinceDayStart(start) / DAY_SPAN_MINUTES;
  const height = timeWindowMinutes(start, end) / DAY_SPAN_MINUTES;
  return { top: top * 100, height: height * 100 };
}

// ---------- Drag-Geometrie (Wochenansicht) ----------

/** Klemmt `value` auf [min, max]. */
export function clampMinutes(value: number, min: number, max: number): number {
  return Math.min(Math.max(value, min), max);
}

/**
 * Ziel-Start (Minuten seit Mitternacht) für ein Verschieben (Move): rohe Position
 * wird auf die Skala [DAY_START, DAY_END - dauer] geklemmt, dann auf das
 * 15-Minuten-Raster gerundet und erneut geklemmt (Snap darf nie über den Rand
 * hinausschieben). Dauer bleibt unverändert.
 */
export function moveTargetStart(rawStartMinutes: number, durationMinutes: number): number {
  const min = DAY_START_HOUR * 60;
  const max = DAY_END_HOUR * 60 - durationMinutes;
  const clamped = clampMinutes(rawStartMinutes, min, max);
  return clampMinutes(roundToQuarterHour(clamped), min, max);
}

/**
 * Ziel-Kante (Minuten seit Mitternacht) für ein Resize: rohe Pointer-Position wird
 * auf die Skala geklemmt, auf 15 Minuten gerundet und so geklemmt, dass die
 * Mindestdauer von 15 Minuten und die Gegenkante (`otherEdgeMinutes`) eingehalten
 * werden. edge "top" bewegt start_time, "bottom" end_time.
 */
export function resizeEdgeMinutes(
  pointerMinutes: number,
  otherEdgeMinutes: number,
  edge: "top" | "bottom",
): number {
  const snapped = roundToQuarterHour(
    clampMinutes(pointerMinutes, DAY_START_HOUR * 60, DAY_END_HOUR * 60),
  );
  if (edge === "top") return clampMinutes(snapped, DAY_START_HOUR * 60, otherEdgeMinutes - 15);
  return clampMinutes(snapped, otherEdgeMinutes + 15, DAY_END_HOUR * 60);
}

/** Echtes Überlappen zweier Halboffen-Intervalle [aStart, aEnd) und [bStart, bEnd). */
export function windowsOverlap(aStart: number, aEnd: number, bStart: number, bEnd: number): boolean {
  return aStart < bEnd && bStart < aEnd;
}

/**
 * Rechnet eine Klickposition (Pixel vom oberen Rand der Tagesspalte, bei einer
 * Spaltenhöhe von `columnHeightPx`) in ein auf 15 Minuten gerundetes
 * Startzeit-Fenster um: liefert Start- und End-HH:MM (Defaultdauer 60 Min.,
 * auf DAY_END_HOUR begrenzt).
 */
export function clickToTimeWindow(
  offsetYPx: number,
  columnHeightPx: number,
): { start: string; end: string } {
  const ratio = columnHeightPx > 0 ? offsetYPx / columnHeightPx : 0;
  const clamped = Math.min(Math.max(ratio, 0), 1);
  let startMinutes = DAY_START_HOUR * 60 + roundToQuarterHour(clamped * DAY_SPAN_MINUTES);
  // Fenster soll in der Skala Platz finden: Start maximal DAY_END_HOUR - 60 Min.
  const maxStart = DAY_END_HOUR * 60 - 60;
  if (startMinutes > maxStart) startMinutes = maxStart;
  if (startMinutes < DAY_START_HOUR * 60) startMinutes = DAY_START_HOUR * 60;
  return { start: minutesToHhmm(startMinutes), end: minutesToHhmm(startMinutes + 60) };
}
