/**
 * Unit-Tests für die View-Logik der Leistungsseite (assessment-views.ts).
 * Laufen ohne zusätzliche Abhängigkeiten mit dem Node-Built-in-Testrunner:
 *   pnpm test   (node --test "src/lib/*.test.ts", Type-Stripping ab Node 22.18)
 * Schlägt ein Check fehl, wirft das File einen Fehler -> Exit-Code != 0.
 */
import {
  DEFAULT_SORT,
  DEFAULT_VIEW_FILTERS,
  assessmentComparator,
  facetMatches,
  filtersEqual,
  filtersToUiState,
  findActiveView,
  isAssessmentSort,
  isDefaultState,
  matchesSearch,
  migrateStoredFilters,
  migrateStoredView,
  normalizeFilters,
  searchTerms,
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

function deepEq<T>(name: string, actual: T, expected: T): void {
  if (JSON.stringify(actual) !== JSON.stringify(expected)) {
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
ok("Suche: Whitespace-Folgen kollabieren", normalizeFilters(filters({ search: "a   b\tc" })).search === "a b c");
ok("Arrays werden dedupliziert und sortiert", (() => {
  const n = normalizeFilters(filters({ class_ids: [3, 1, 3, 2] }));
  return JSON.stringify(n.class_ids) === "[1,2,3]";
})());
ok("exclude + leere Menge degeneriert zu include", (() => {
  const n = normalizeFilters(filters({ class_ids: [], class_mode: "exclude" }));
  return n.class_mode === "include";
})());
ok("exclude + nicht-leer bleibt exclude", normalizeFilters(filters({ class_ids: [1], class_mode: "exclude" })).class_mode === "exclude");
ok("gleiche Filter sind gleich", filtersEqual(filters({ search: "x" }), filters({ search: " x " })));
ok("Array-Reihenfolge ist egal", filtersEqual(filters({ class_ids: [1, 2] }), filters({ class_ids: [2, 1] })));
ok("gleiche Menge nach Dedup ist gleich", filtersEqual(filters({ subject_ids: [5, 5] }), filters({ subject_ids: [5] })));
ok("unterschiedliche Mengen -> ungleich", !filtersEqual(filters({ class_ids: [1] }), filters({ class_ids: [2] })));
ok("unterschiedliche Modus -> ungleich", !filtersEqual(filters({ class_ids: [1], class_mode: "include" }), filters({ class_ids: [1], class_mode: "exclude" })));
ok("exclude+leer == include+leer", filtersEqual(filters({ class_mode: "exclude" }), filters({ class_mode: "include" })));
ok("Art-Arrays vergleichen als Menge", filtersEqual(filters({ kind_ids: ["A", "B"] }), filters({ kind_ids: ["B", "A"] })));
ok("Archiv-Flag unterscheidet", !filtersEqual(filters(), filters({ include_archived: true })));
ok("Default ist Default", isDefaultState(DEFAULT_VIEW_FILTERS, DEFAULT_SORT));
ok("leere Suche ist Default", isDefaultState(filters({ search: "" }), DEFAULT_SORT));
ok("gesetzte Klasse ist nicht Default", !isDefaultState(filters({ class_ids: [3] }), DEFAULT_SORT));
ok("andere Sortierung ist nicht Default", !isDefaultState(filters(), "date_asc"));

// --- Migration der Altform (zentraler Lesepfad) ---
const legacy = migrateStoredFilters({ class_id: 7, subject_id: null, kind: "Klausur", search: "  Thema ", include_archived: true });
deepEq("Altform class_id -> class_ids", legacy.class_ids, [7]);
eq("Altform class_mode -> include", legacy.class_mode, "include");
deepEq("Altform subject_id null -> []", legacy.subject_ids, []);
deepEq("Altform kind -> kind_ids", legacy.kind_ids, ["Klausur"]);
eq("Altform search getrimmt", legacy.search, "Thema");
eq("Altform include_archived übernommen", legacy.include_archived, true);
const legacyNew = migrateStoredFilters({ class_ids: [2, 1], class_mode: "exclude", subject_ids: [], subject_mode: "include", kind_ids: ["X"], kind_mode: "include", search: null, include_archived: false });
deepEq("Neupform class_ids wird kanonisch sortiert", legacyNew.class_ids, [1, 2]);
eq("Neuform class_mode übernommen", legacyNew.class_mode, "exclude");
const legacyView = migrateStoredView({ id: "a", name: "A", filters: { class_id: 3, subject_id: 4, kind: null, search: null, include_archived: false }, sort: "date_desc" });
eq("View-Migration id", legacyView.id, "a");
deepEq("View-Migration class", legacyView.filters.class_ids, [3]);
deepEq("View-Migration subject", legacyView.filters.subject_ids, [4]);
deepEq("View-Migration kind null -> []", legacyView.filters.kind_ids, []);

// --- UI-State <-> kanonische Filter ---
const ui = { classIds: [7, 3], classMode: "exclude" as const, subjectIds: [], subjectMode: "include" as const, kindIds: ["Klausur"], kindMode: "include" as const, search: " Thema ", includeArchived: true };
const canon = uiStateToFilters(ui);
deepEq("UI->Filter class_ids sortiert", canon.class_ids, [3, 7]);
eq("UI->Filter class_mode", canon.class_mode, "exclude");
deepEq("UI->Filter subject_ids leer", canon.subject_ids, []);
deepEq("UI->Filter kind_ids", canon.kind_ids, ["Klausur"]);
eq("UI->Filter search getrimmt", canon.search, "Thema");
eq("UI->Filter include_archived", canon.include_archived, true);
const back = filtersToUiState(canon);
deepEq("Filter->UI classIds", back.classIds, [3, 7]);
eq("Filter->UI classMode", back.classMode, "exclude");
deepEq("Filter->UI subjectIds", back.subjectIds, []);
deepEq("Filter->UI kindIds", back.kindIds, ["Klausur"]);
eq("Filter->UI search", back.search, "Thema");
eq("Filter->UI includeArchived", back.includeArchived, true);
ok("Hin- und Rückweg ist stabil", filtersEqual(uiStateToFilters(back), canon));
ok("UI-Default -> kanonischer Default", filtersEqual(uiStateToFilters({
  classIds: [], classMode: "include", subjectIds: [], subjectMode: "include", kindIds: [], kindMode: "include", search: "  ", includeArchived: false,
}), DEFAULT_VIEW_FILTERS));

// --- AND-Suche mit mehreren Begriffen ---
deepEq("Begriffe werden gesplittet + kleingeschrieben", searchTerms("  Thema   Klausur "), ["thema", "klausur"]);
deepEq("leere Suche -> keine Begriffe", searchTerms("   "), []);
deepEq("null-Suche -> keine Begriffe", searchTerms(null), []);
ok("AND: alle Begriffe müssen stimmen", matchesSearch("Klassenarbeit Thema 1", "thema arbeit"));
ok("AND: case-insensitive", matchesSearch("KLASSENARBEIT", "klassenarbeit"));
ok("AND: ein fehlender Begriff genügt zum Ausschluss", !matchesSearch("Klassenarbeit", "thema xyz"));
ok("leere Suche matcht alles", matchesSearch("egal", "  "));
ok("null-Titel wird als leer behandelt", !matchesSearch(null, "x") && matchesSearch(null, null));

// --- Facet-Matching (include/exclude) ---
ok("leere Menge matcht alles (beide Modi)", facetMatches(5, [], "include") && facetMatches(5, [], "exclude"));
ok("include: IN", facetMatches(5, [5, 6], "include") && !facetMatches(7, [5, 6], "include"));
ok("exclude: NOT IN", facetMatches(7, [5, 6], "exclude") && !facetMatches(5, [5, 6], "exclude"));
ok("exclude mit leerer Menge matcht alles (kanonisch include)", facetMatches(5, [], "exclude"));

// --- viewMatchesState / findActiveView (zentral für Seite + Sidebar) ---
const v = view({ filters: filters({ class_ids: [7], kind_ids: ["Klausur"], search: "Thema", include_archived: true }) });
ok("View matcht exakt", viewMatchesState(v, filters({ class_ids: [7], kind_ids: ["Klausur"], search: "Thema", include_archived: true }), DEFAULT_SORT));
ok("Array-Reihenfolge matcht", viewMatchesState(v, filters({ class_ids: [7], kind_ids: ["Klausur"], search: "  Thema  ", include_archived: true }), DEFAULT_SORT));
ok("leichte Abweichung matcht nicht", !viewMatchesState(v, filters({ class_ids: [8], kind_ids: ["Klausur"], search: "Thema", include_archived: true }), DEFAULT_SORT));
ok("Modus-Abweichung matcht nicht", !viewMatchesState(v, filters({ class_ids: [7], class_mode: "exclude", kind_ids: ["Klausur"], search: "Thema", include_archived: true }), DEFAULT_SORT));
ok("andere Sortierung matcht nicht", !viewMatchesState(v, filters({ class_ids: [7], kind_ids: ["Klausur"], search: "Thema", include_archived: true }), "date_asc"));
const views = [view({ id: "a", name: "A", filters: filters({ class_ids: [5] }) }), v];
eq("findActiveView findet passende", findActiveView(views, filters({ class_ids: [7], kind_ids: ["Klausur"], search: "Thema", include_archived: true }), DEFAULT_SORT)?.id, "v1");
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
