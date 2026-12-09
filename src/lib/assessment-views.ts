/**
 * Gespeicherte Views für die Leistungsseite (/assessments) — zentrale, unit-testbare
 * Logik für Serialisierung/Vergleich/Migration (keine Tauri-/Svelte-Imports, damit
 * `pnpm test` das File direkt mit Node laden kann; spiegelt die Rust-Typen in
 * src-tauri/src/assessment_views.rs, Feldnamen bleiben snake_case).
 *
 * Eine View speichert den kompletten Filter- + Sortierzustand der Seite. Die Sortierung
 * liegt als Kennung vor (keine Funktionsreferenz); der Komparator wird hier zentral aus
 * der Kennung abgeleitet (assessmentComparator).
 *
 * Filtermodell: Pro Facet (Klasse/Fach/Art) eine Menge von Werten plus Modus
 * ("include" = nur diese, "exclude" = ohne diese). Leere Menge = keine Einschränkung.
 * Die Suche ist eine whitespace-getrennte Begriffsliste, AND-verknüpft, jeder Begriff
 * ein case-insensitiver Substring — keine Query Language, keine Operatoren.
 *
 * Kompatibilität: Gespeicherte Views in der Altform (class_id/subject_id/kind als
 * Einzelwert) werden über migrateStoredFilters beim Laden migriert (zentraler Lesepfad,
 * gespiegelt in Rust via serde-Deserialisierung) und nie verworfen.
 */

/** Sortier-Kennungen der Leistungsseite. */
export const ASSESSMENT_SORTS = ["date_desc"] as const;
export type AssessmentSort = (typeof ASSESSMENT_SORTS)[number];

/** Default-Sortierung: neueste zuerst. */
export const DEFAULT_SORT: AssessmentSort = "date_desc";

/** Modus eines Facet-Filters: "include" = nur diese Werte (IN), "exclude" = ohne diese (NOT IN). */
export type FilterMode = "include" | "exclude";

/** Filterzustand einer View — spiegelt ViewFilters (Rust). */
export interface AssessmentViewFilters {
  class_ids: number[];
  class_mode: FilterMode;
  subject_ids: number[];
  subject_mode: FilterMode;
  kind_ids: string[];
  kind_mode: FilterMode;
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

/** Default-Zustand der Seite: alle Facets leer (keine Einschränkung) + include, ohne Archiv. */
export const DEFAULT_VIEW_FILTERS: AssessmentViewFilters = {
  class_ids: [],
  class_mode: "include",
  subject_ids: [],
  subject_mode: "include",
  kind_ids: [],
  kind_mode: "include",
  search: null,
  include_archived: false,
};

/** UI-Filterzustand der Seite (pro Facet Auswahl + Modus; Suche als Freitext). */
export interface AssessmentUiState {
  classIds: number[];
  classMode: FilterMode;
  subjectIds: number[];
  subjectMode: FilterMode;
  kindIds: string[];
  kindMode: FilterMode;
  search: string;
  includeArchived: boolean;
}

// --- Kanonisierung ---

/** Eindeutige, aufsteigend sortierte Kopie einer ID-Menge. */
function canonIds(ids: readonly number[]): number[] {
  return [...new Set(ids)].sort((a, b) => a - b);
}

/** Eindeutige, sortierte Kopie einer Art-Menge (getrimmt, leere verworfen). */
function canonKinds(kinds: readonly string[]): string[] {
  return [...new Set(kinds.map((k) => k.trim()).filter((k) => k !== ""))].sort((a, b) =>
    a.localeCompare(b),
  );
}

/** Kanonische Form eines Suchstrings: Whitespace-Folgen zu einem Leerzeichen,
 *  getrimmt; leer -> null. */
function canonSearch(search: string | null | undefined): string | null {
  const normalized = (search ?? "").trim().replace(/\s+/g, " ");
  return normalized === "" ? null : normalized;
}

/** Degeneriert ein Facet mit Modus "exclude" und leerer Menge zu "include" (ungültig -> Default). */
function canonMode(ids: readonly unknown[], mode: FilterMode): FilterMode {
  return mode === "exclude" && ids.length === 0 ? "include" : mode;
}

/** Normalisiert Filter zum Vergleich/zur Speicherung: Arrays deduplizieren + sortieren,
 *  exclude+leer degeneriert zu include+leer, Suchbegriffe trimmen, leer -> null. */
export function normalizeFilters(filters: AssessmentViewFilters): AssessmentViewFilters {
  return {
    class_ids: canonIds(filters.class_ids),
    class_mode: canonMode(filters.class_ids, filters.class_mode),
    subject_ids: canonIds(filters.subject_ids),
    subject_mode: canonMode(filters.subject_ids, filters.subject_mode),
    kind_ids: canonKinds(filters.kind_ids),
    kind_mode: canonMode(filters.kind_ids, filters.kind_mode),
    search: canonSearch(filters.search),
    include_archived: filters.include_archived,
  };
}

// --- Migration der Altform (zentraler Lesepfad, gespiegelt in Rust) ---

function asMode(value: unknown): FilterMode {
  return value === "exclude" ? "exclude" : "include";
}

function asIdList(value: unknown, legacy: unknown): number[] {
  if (Array.isArray(value)) return value.filter((v): v is number => typeof v === "number");
  if (typeof legacy === "number") return [legacy];
  return [];
}

function asKindList(value: unknown, legacy: unknown): string[] {
  if (Array.isArray(value)) {
    return value.filter((v): v is string => typeof v === "string" && v.trim() !== "");
  }
  if (typeof legacy === "string" && legacy.trim() !== "") return [legacy];
  return [];
}

/**
 * Migriert einen geladenen Filterzustand in das aktuelle Modell. Akzeptiert die Altform
 * (class_id/subject_id: number|null, kind: string|null) und die neue Form
 * (class_ids/subject_ids/kind_ids + *_mode). Altform: class_id: number -> class_ids: [id],
 * class_mode: "include"; null -> [], "include".
 */
export function migrateStoredFilters(raw: unknown): AssessmentViewFilters {
  const r = (raw ?? {}) as Record<string, unknown>;
  return normalizeFilters({
    class_ids: asIdList(r.class_ids, r.class_id),
    class_mode: asMode(r.class_mode),
    subject_ids: asIdList(r.subject_ids, r.subject_id),
    subject_mode: asMode(r.subject_mode),
    kind_ids: asKindList(r.kind_ids, r.kind),
    kind_mode: asMode(r.kind_mode),
    search: typeof r.search === "string" ? r.search : null,
    include_archived: r.include_archived === true,
  });
}

/** Migriert eine geladene View (Filter in Altform -> neues Modell). */
export function migrateStoredView(raw: unknown): AssessmentView {
  const r = (raw ?? {}) as Record<string, unknown>;
  return {
    id: typeof r.id === "string" ? r.id : "",
    name: typeof r.name === "string" ? r.name : "",
    filters: migrateStoredFilters(r.filters),
    sort: typeof r.sort === "string" ? r.sort : DEFAULT_SORT,
  };
}

// --- Vergleich ---

/** Gleiche Mengen (kanonisch sortiert) — Reihenfolge der Arrays ist egal. */
function sameSet<T>(a: readonly T[], b: readonly T[]): boolean {
  if (a.length !== b.length) return false;
  return a.every((value, i) => value === b[i]);
}

/** Gleichheit zweier Filterzustände (nach Normalisierung; „leichte Abweichung“ zählt nicht). */
export function filtersEqual(a: AssessmentViewFilters, b: AssessmentViewFilters): boolean {
  const x = normalizeFilters(a);
  const y = normalizeFilters(b);
  return (
    sameSet(x.class_ids, y.class_ids) &&
    x.class_mode === y.class_mode &&
    sameSet(x.subject_ids, y.subject_ids) &&
    x.subject_mode === y.subject_mode &&
    sameSet(x.kind_ids, y.kind_ids) &&
    x.kind_mode === y.kind_mode &&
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

/** Ist der Zustand der Default (alle Facets leer + include, ohne Archiv, DEFAULT_SORT)? */
export function isDefaultState(filters: AssessmentViewFilters, sort: string): boolean {
  return sort === DEFAULT_SORT && filtersEqual(filters, DEFAULT_VIEW_FILTERS);
}

// --- UI-State <-> kanonische Filter ---

/** UI-Filterzustand der Seite -> kanonische View-Filter (für Speichern/Vergleich). */
export function uiStateToFilters(state: AssessmentUiState): AssessmentViewFilters {
  return normalizeFilters({
    class_ids: state.classIds,
    class_mode: state.classMode,
    subject_ids: state.subjectIds,
    subject_mode: state.subjectMode,
    kind_ids: state.kindIds,
    kind_mode: state.kindMode,
    search: state.search,
    include_archived: state.includeArchived,
  });
}

/** Kanonische View-Filter -> UI-Filterzustand der Seite (für Anwenden einer View). */
export function filtersToUiState(filters: AssessmentViewFilters): AssessmentUiState {
  const f = normalizeFilters(filters);
  return {
    classIds: f.class_ids,
    classMode: f.class_mode,
    subjectIds: f.subject_ids,
    subjectMode: f.subject_mode,
    kindIds: f.kind_ids,
    kindMode: f.kind_mode,
    search: f.search ?? "",
    includeArchived: f.include_archived,
  };
}

// --- Matching (clientseitige Filterung der Liste) ---

/** Suchbegriffe: whitespace-getrennt, getrimmt, case-insensitiv; leer -> keine Einschränkung. */
export function searchTerms(search: string | null | undefined): string[] {
  return (search ?? "")
    .split(/\s+/)
    .map((term) => term.trim().toLowerCase())
    .filter((term) => term !== "");
}

/** AND-Suche: jeder Begriff muss als Substring im Titel vorkommen (case-insensitive). */
export function matchesSearch(title: string | null | undefined, search: string | null): boolean {
  const terms = searchTerms(search);
  if (terms.length === 0) return true;
  const haystack = (title ?? "").toLowerCase();
  return terms.every((term) => haystack.includes(term));
}

/** Facet-Matching: leere Menge = keine Einschränkung; include = IN, exclude = NOT IN. */
export function facetMatches<T>(value: T, ids: readonly T[], mode: FilterMode): boolean {
  if (ids.length === 0) return true;
  return mode === "exclude" ? !ids.includes(value) : ids.includes(value);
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
