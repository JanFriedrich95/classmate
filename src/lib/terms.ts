// Halbjahre (Modell B) — Frontend-Helfer: Filterwerte, Grenz-Optionen und Labels.
// Die Ableitung selbst passiert ausschließlich im Backend (terms::term_of_date) —
// innerhalb des Schuljahres (August bis Juli): HJ1 = August bis Grenze, HJ2 = danach
// bis Juli (Default-Grenze „01-31“: November liegt im HJ1). Hier gibt es nur Anzeige/Parameter.
//
// Reine Funktionen OHNE Abhängigkeiten (wie points-units.ts), damit sie per
// Node-Testrunner (node --test, pnpm test) ohne Bundler geprüft werden können.

/** Halbjahr-Filterwert, wie vom Backend erwartet („hj1“/„hj2“); `null` = alle (ungefiltert). */
export type TermFilter = "hj1" | "hj2";

/** Default-Halbjahresgrenze (spiegelt DEFAULT_TERM_BOUNDARY in src-tauri/src/terms.rs). */
export const DEFAULT_TERM_BOUNDARY = "01-31";

/** Deutsche Monatsnamen (Index 0 = Januar). */
export const MONTH_NAMES_DE = [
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

/**
 * Tag ohne Jahr im Format „MM-TT“ (Halbjahresgrenze) als „TT. Monat“ — z. B. „01-31“
 * wird zu „31. Januar“. Bei ungültigem Format wird die Eingabe unverändert zurückgegeben.
 */
export function formatMonthDayDe(mmtt: string): string {
  const [mm, dd] = mmtt.split("-");
  const month = MONTH_NAMES_DE[Number(mm) - 1];
  if (!month || !dd) return mmtt;
  return `${Number(dd)}. ${month}`;
}

/** Ist `value` ein gültiger Halbjahr-Filter? */
export function isTermFilter(value: unknown): value is TermFilter {
  return value === "hj1" || value === "hj2";
}

/** Anzeige-Label eines Halbjahr-Filters für die Chips: „Alle“ / „HJ1“ / „HJ2“. */
export function termFilterChipLabel(term: TermFilter | null): string {
  return term === "hj1" ? "HJ1" : term === "hj2" ? "HJ2" : "Alle";
}

/** Anzeige-Label für PDF/Erklärtexte: „Halbjahr 1“ / „Halbjahr 2“ / „Ganzjährig“. */
export function termFilterLabel(term: TermFilter | null): string {
  return term === "hj1" ? "Halbjahr 1" : term === "hj2" ? "Halbjahr 2" : "Ganzjährig";
}

/**
 * Alle möglichen Halbjahresgrenzen als Select-Optionen („MM-TT“), inkl. 29. Februar —
 * die Grenze hat kein Jahr und gilt dauerhaft. Sortiert nach Monat/Tag, Anzeige „31. Januar“.
 */
export const TERM_BOUNDARY_OPTIONS: { value: string; label: string }[] = (() => {
  // Tage je Monat ohne Jahr; Februar mit 29 (Schaltjahr — die Grenze gilt dauerhaft).
  const daysInMonth = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  const options: { value: string; label: string }[] = [];
  for (let m = 1; m <= 12; m++) {
    for (let d = 1; d <= daysInMonth[m - 1]; d++) {
      const value = `${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
      options.push({ value, label: formatMonthDayDe(value) });
    }
  }
  return options;
})();

/** Label einer Grenze „MM-TT“ zur Anzeige, z. B. „31. Januar“. */
export function formatBoundaryLabel(boundary: string): string {
  return formatMonthDayDe(boundary);
}
