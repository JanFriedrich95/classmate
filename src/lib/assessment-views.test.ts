/**
 * Unit-Tests für die View-Logik der Leistungsseite (assessment-views.ts).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import {
  ALL_FILTER,
  DEFAULT_SORT,
  DEFAULT_VIEW_FILTERS,
  assessmentComparator,
  filtersEqual,
  filtersToUiState,
  findActiveView,
  isAssessmentSort,
  isDefaultState,
  normalizeFilters,
  uiStateToFilters,
  viewMatchesState,
  type AssessmentView,
  type AssessmentViewFilters,
} from "./assessment-views.ts";

let failures = 0;

function ok(name: string, cond: boolean): void {
  if (!cond) {
    failures++;
    console.error(`FAIL: ${name}`);
  }
}

function eq<T>(name: string, actual: T, expected: T): void {
  if (actual !== expected) {
    failures++;
    console.error(`FAIL: ${name} — expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`);
  }
}

function filters(partial: Partial<AssessmentViewFilters> = {}): AssessmentViewFilters {
  return { ...DEFAULT_VIEW_FILTERS, ...partial };
}

function view(partial: Partial<AssessmentView> = {}): AssessmentView {
  return { id: "v1", name: "View", filters: filters(), sort: DEFAULT_SORT, ...partial };
}

// --- Normalisierung / Gleichheit ---
ok("Suche wird getrimmt, leer -> null", normalizeFilters(filters({ search: "  x " })).search === "x");
ok("Whitespace-Suche -> null", normalizeFilters(filters({ search: "   " })).search === null);
ok("null-Suche bleibt null", normalizeFilters(filters({ search: null })).search === null);
ok("gleiche Filter sind gleich", filtersEqual(filters({ search: "x" }), filters({ search: " x " })));
ok("unterschiedliche Klasse -> ungleich", !filtersEqual(filters({ class_id: 1 }), filters({ class_id: 2 })));
ok("Archiv-Flag unterscheidet", !filtersEqual(filters(), filters({ include_archived: true })));
ok("Default ist Default", isDefaultState(DEFAULT_VIEW_FILTERS, DEFAULT_SORT));
ok("leere Suche ist Default", isDefaultState(filters({ search: "" }), DEFAULT_SORT));
ok("gesetzte Klasse ist nicht Default", !isDefaultState(filters({ class_id: 3 }), DEFAULT_SORT));
ok("andere Sortierung ist nicht Default", !isDefaultState(filters(), "date_asc"));

// --- UI-State <-> kanonische Filter ---
const ui = { classFilter: "7", subjectFilter: ALL_FILTER, kindFilter: "Klausur", search: " Thema ", includeArchived: true };
const canon = uiStateToFilters(ui);
eq("UI->Filter class_id", canon.class_id, 7);
eq("UI->Filter subject_id (ALL -> null)", canon.subject_id, null);
eq("UI->Filter kind", canon.kind, "Klausur");
eq("UI->Filter search getrimmt", canon.search, "Thema");
eq("UI->Filter include_archived", canon.include_archived, true);
const back = filtersToUiState(canon);
eq("Filter->UI classFilter", back.classFilter, "7");
eq("Filter->UI subjectFilter", back.subjectFilter, ALL_FILTER);
eq("Filter->UI kindFilter", back.kindFilter, "Klausur");
eq("Filter->UI search", back.search, "Thema");
eq("Filter->UI includeArchived", back.includeArchived, true);
ok("Hin- und Rückweg ist stabil", filtersEqual(uiStateToFilters(back), canon));
ok("UI-Default -> kanonischer Default", filtersEqual(uiStateToFilters({
  classFilter: ALL_FILTER, subjectFilter: ALL_FILTER, kindFilter: ALL_FILTER, search: "  ", includeArchived: false,
}), DEFAULT_VIEW_FILTERS));

// --- viewMatchesState / findActiveView (zentral für Seite + Sidebar) ---
const v = view({ filters: filters({ class_id: 7, kind: "Klausur", search: "Thema", include_archived: true }) });
ok("View matcht exakt", viewMatchesState(v, canon, DEFAULT_SORT));
ok("leichte Abweichung matcht nicht", !viewMatchesState(v, filters({ class_id: 8 }), DEFAULT_SORT));
ok("andere Sortierung matcht nicht", !viewMatchesState(v, canon, "date_asc"));
ok("Suche getrimmt matcht", viewMatchesState(v, { ...canon, search: "  Thema  " }, DEFAULT_SORT));
const views = [view({ id: "a", name: "A", filters: filters({ class_id: 5 }) }), v];
eq("findActiveView findet passende", findActiveView(views, canon, DEFAULT_SORT)?.id, "v1");
ok("findActiveView ohne Treffer -> null", findActiveView(views, filters(), DEFAULT_SORT) === null);

// --- Sortier-Kennung -> Komparator ---
ok("date_desc ist bekannte Kennung", isAssessmentSort("date_desc"));
ok("date_asc ist unbekannt", !isAssessmentSort("date_asc"));
const rows = [
  { id: 1, date: "2026-01-10" },
  { id: 2, date: "2026-03-01" },
  { id: 3, date: "2026-03-01" },
];
const sorted = [...rows].sort(assessmentComparator("date_desc"));
eq("date_desc: neueste zuerst, bei gleichem Datum höhere ID zuerst", sorted[0].id, 3);
eq("date_desc: zweite", sorted[1].id, 2);
eq("date_desc: älteste zuletzt", sorted[2].id, 1);
const sortedUnknown = [...rows].sort(assessmentComparator("kaputt"));
eq("unbekannte Kennung fällt auf date_desc zurück", sortedUnknown[0].id, 3);

if (failures > 0) {
  throw new Error(`assessment-views: ${failures} Check(s) fehlgeschlagen`);
}
