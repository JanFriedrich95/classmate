// Zentrale Datums-Formatierung — EIN Ort für die deutschen Datumsformate,
// überall wiederverwendet (statt inline in jeder Seite dupliziert).
// Eingabe jeweils ISO-Datum JJJJ-MM-TT (wie aus dem Backend).

/** ISO-Datum (JJJJ-MM-TT) als TT.MM.JJJJ (deutsches Langformat, z. B. „30.11.2026“). */
export function formatDateDe(iso: string): string {
  const [year, month, day] = iso.split("-");
  return `${day}.${month}.${year}`;
}

/** ISO-Datum (JJJJ-MM-TT) als TT.MM. (deutsches Kurzformat, z. B. „30.11.“ in Tabellenköpfen). */
export function formatDateShortDe(iso: string): string {
  const [, month, day] = iso.split("-");
  return `${day}.${month}.`;
}

// Manuelle deutsche Namen statt Intl.DateTimeFormat: deterministisch ohne ICU-Abhängigkeit
// (Node-Testrunner, WebView), identisch in jeder Umgebung.
const WEEKDAYS_DE = [
  "Sonntag",
  "Montag",
  "Dienstag",
  "Mittwoch",
  "Donnerstag",
  "Freitag",
  "Samstag",
] as const;
const MONTHS_DE = [
  "Januar",
  "Februar",
  "März",
  "April",
  "Mai",
  "Juni",
  "Juli",
  "August",
  "September",
  "Oktober",
  "November",
  "Dezember",
] as const;

function parseIso(iso: string): { year: number; month: number; day: number } {
  const [year, month, day] = iso.split("-").map(Number);
  return { year, month, day };
}

/** Wochentag-Index (0 = Sonntag) zu einem ISO-Datum, über Date.UTC (keine lokale Zeitzone). */
function weekdayOf(iso: string): number {
  const { year, month, day } = parseIso(iso);
  return new Date(Date.UTC(year, month - 1, day)).getUTCDay();
}

/** ISO-Datum als „Mittwoch, 9. Dezember 2026“ (voller Langformat mit Wochentag). */
export function formatDateLongDe(iso: string): string {
  const { month, day } = parseIso(iso);
  return `${WEEKDAYS_DE[weekdayOf(iso)]}, ${day}. ${MONTHS_DE[month - 1]} ${parseIso(iso).year}`;
}

/** ISO-Datum als „Mittwoch, 9. Dezember“ (Wochentag + Langformat ohne Jahr, z. B. Tagesgruppen). */
export function formatDateWeekdayDe(iso: string): string {
  const { month, day } = parseIso(iso);
  return `${WEEKDAYS_DE[weekdayOf(iso)]}, ${day}. ${MONTHS_DE[month - 1]}`;
}
