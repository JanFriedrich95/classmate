/**
 * Gespeicherte Views für die Leistungsseite (/assessments) — zentrale, unit-testbare
 * Logik für Serialisierung/Vergleich (keine Tauri-/Svelte-Imports, damit `pnpm test`
 * das File direkt mit Node laden kann; Spiegelt die Rust-Typen in
 * src-tauri/src/assessment_views.rs, Feldnamen bleiben snake_case).
 *
 * Eine View speichert den kompletten Filter- + Sortierzustand der Seite. Die Sortierung
 * liegt als Kennung vor (keine Funktionsreferenz); der Komparator wird hier zentral aus
 * der Kennung abgeleitet (assessmentComparator).
 */

/** Sortier-Kennungen der Leistungsseite. */
export const ASSESSMENT_SORTS = ["date_desc"] as const;
export type AssessmentSort = (typeof ASSESSMENT_SORTS)[number];

/** Default-Sortierung: neueste zuerst. */
export const DEFAULT_SORT: AssessmentSort = "date_desc";

/** Sentinel-Wert der Filter-Selects für „keine Einschränkung“. */
export const ALL_FILTER = "all";

/** Filterzustand einer View — spiegelt ViewFilters (Rust). */
export interface AssessmentViewFilters {
  class_id: number | null;
  subject_id: number | null;
  kind: string | null;
  search: string | null;
  include_archived: boolean;
}

/** Gespeicherte View — spiegelt AssessmentView (Rust). */
export interface AssessmentView {
  id: string;
  name: string;
  filters: AssessmentViewFilters;
  sort: string;
}

/** Default-Zustand der Seite: alle Filter offen, ohne Archiv. */
export const DEFAULT_VIEW_FILTERS: AssessmentViewFilters = {
  class_id: null,
  subject_id: null,
  kind: null,
  search: null,
  include_archived: false,
};

/** UI-Filterzustand der Seite (Select-Werte als String, Sentinel ALL_FILTER). */
export interface AssessmentUiState {
  classFilter: string;
  subjectFilter: string;
  kindFilter: string;
  search: string;
  includeArchived: boolean;
}

/** Normalisiert Filter zum Vergleich: Suche getrimmt, leer -> null. */
export function normalizeFilters(filters: AssessmentViewFilters): AssessmentViewFilters {
  const search = (filters.search ?? "").trim();
  return { ...filters, search: search === "" ? null : search };
}

/** Gleichheit zweier Filterzustände (nach Normalisierung; „leichte Abweichung“ zählt nicht). */
export function filtersEqual(a: AssessmentViewFilters, b: AssessmentViewFilters): boolean {
  const x = normalizeFilters(a);
  const y = normalizeFilters(b);
  return (
    x.class_id === y.class_id &&
    x.subject_id === y.subject_id &&
    x.kind === y.kind &&
    x.search === y.search &&
    x.include_archived === y.include_archived
  );
}

/** Ist der gegebene Zustand identisch mit der gespeicherten View? Zentrale Abgleichslogik
 *  für Seite (Badge) und Sidebar (aktiver Eintrag) — nicht doppelt implementieren. */
export function viewMatchesState(
  view: AssessmentView,
  filters: AssessmentViewFilters,
  sort: string,
): boolean {
  return view.sort === sort && filtersEqual(view.filters, filters);
}

/** Liefert die aktive View zum aktuellen Zustand (erste passende), sonst null. */
export function findActiveView(
  views: readonly AssessmentView[],
  filters: AssessmentViewFilters,
  sort: string,
): AssessmentView | null {
  return views.find((v) => viewMatchesState(v, filters, sort)) ?? null;
}

/** Ist der Zustand der Default (alle Filter offen, ohne Archiv, DEFAULT_SORT)? */
export function isDefaultState(filters: AssessmentViewFilters, sort: string): boolean {
  return sort === DEFAULT_SORT && filtersEqual(filters, DEFAULT_VIEW_FILTERS);
}

/** UI-Filterzustand der Seite -> kanonische View-Filter (für Speichern/Vergleich). */
export function uiStateToFilters(state: AssessmentUiState): AssessmentViewFilters {
  const toId = (value: string): number | null => (value === ALL_FILTER ? null : Number(value));
  const search = state.search.trim();
  return {
    class_id: toId(state.classFilter),
    subject_id: toId(state.subjectFilter),
    kind: state.kindFilter === ALL_FILTER ? null : state.kindFilter,
    search: search === "" ? null : search,
    include_archived: state.includeArchived,
  };
}

/** Kanonische View-Filter -> UI-Filterzustand der Seite (für Anwenden einer View). */
export function filtersToUiState(filters: AssessmentViewFilters): AssessmentUiState {
  return {
    classFilter: filters.class_id === null ? ALL_FILTER : String(filters.class_id),
    subjectFilter: filters.subject_id === null ? ALL_FILTER : String(filters.subject_id),
    kindFilter: filters.kind ?? ALL_FILTER,
    search: filters.search ?? "",
    includeArchived: filters.include_archived,
  };
}

/** Ist `sort` eine bekannte Sortier-Kennung? */
export function isAssessmentSort(sort: string): sort is AssessmentSort {
  return (ASSESSMENT_SORTS as readonly string[]).includes(sort);
}

/**
 * Komparator je Sortier-Kennung — die einzige Stelle, die eine Kennung in eine
 * Vergleichsfunktion übersetzt. „date_desc“: neueste zuerst (Datum absteigend, dann ID
 * absteigend). Unbekannte Kennung fällt deterministisch auf „date_desc“ zurück.
 */
export function assessmentComparator<T extends { date: string; id: number }>(
  sort: string,
): (a: T, b: T) => number {
  if (sort === "date_desc") {
    return (a, b) => b.date.localeCompare(a.date) || b.id - a.id;
  }
  // Unbekannte Kennung: deterministisch auf „date_desc“ zurückfallen.
  return (a, b) => b.date.localeCompare(a.date) || b.id - a.id;
}
