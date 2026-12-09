import {
  deleteAssessmentView,
  errorMessage,
  listAssessmentViews,
  renameAssessmentView,
  saveAssessmentView,
  type AssessmentView,
  type AssessmentViewFilters,
} from "./ipc.js";
import {
  DEFAULT_SORT,
  filtersToUiState,
  findActiveView,
  isAssessmentSort,
  isDefaultState,
  uiStateToFilters,
  type AssessmentSort,
  type FilterMode,
} from "./assessment-views.js";

/**
 * Gemeinsamer Zustand der gespeicherten Leistungs-Views als Runes-Singleton — analog zu
 * classes-state.svelte.ts. Halter:
 *
 * - `views`: die gespeicherten Views (Backend: app_settings-Key „assessment_views“),
 *   geladen über list_assessment_views; nach jeder Mutation frisch synchronisiert.
 * - der AKTUELLE Filter-/Sortierzustand der Seite /assessments (UI-Form, pro Facet
 *   Auswahl-Liste + Modus). Er lebt hier zentral, damit Seite UND Sidebar denselben Zustand
 *   sehen: die Seite bindet ihre Filter-Popover direkt an dieses Singleton, die Sidebar liest
 *   es für die Aktiv-Erkennung und setzt es über applyView()/resetToDefault().
 * - `reloadNonce`: wird bei applyView()/resetToDefault() gebumpt; die Seite liest ihn in
 *   ihrem Lade-Effekt und triggert so das Neuladen der Leistungen (list_exams).
 *
 * Die Abgleichslogik (View matcht aktuellen Zustand / Default-Erkennung) liegt zentral in
 * assessment-views.ts und wird hier nur konsumiert.
 */
function createAssessmentViewsState() {
  let views = $state<AssessmentView[]>([]);
  let loaded = $state(false);
  let error = $state<string | null>(null);

  // Aktueller Filter-/Sortierzustand der Seite /assessments: pro Facet (Klasse/Fach/Art)
  // eine Multiselect-Menge plus Modus ("include"/"exclude"); leere Menge = keine
  // Einschränkung. Leer + "exclude" ist ungültig und wird kanonisch zu include.
  let classIds = $state<number[]>([]);
  let classMode = $state<FilterMode>("include");
  let subjectIds = $state<number[]>([]);
  let subjectMode = $state<FilterMode>("include");
  let kindIds = $state<string[]>([]);
  let kindMode = $state<FilterMode>("include");
  let search = $state("");
  let includeArchived = $state(false);
  let sort = $state<AssessmentSort>(DEFAULT_SORT);
  let reloadNonce = $state(0);

  /** Kanonischer Filterzustand (View-Form) des aktuellen Seitenzustands. */
  function currentFilters(): AssessmentViewFilters {
    return uiStateToFilters({
      classIds,
      classMode,
      subjectIds,
      subjectMode,
      kindIds,
      kindMode,
      search,
      includeArchived,
    });
  }

  /** Die aktive View: erste gespeicherte View, deren Zustand exakt dem aktuellen entspricht. */
  const activeView = $derived(findActiveView(views, currentFilters(), sort));
  /** true, wenn der aktuelle Zustand dem Default entspricht (alle Facets leer, ohne Archiv). */
  const isDefault = $derived(isDefaultState(currentFilters(), sort));

  /** Lädt die View-Liste frisch (z. B. beim App-Start / Seitenaufruf). listAssessmentViews
   *  migriert gespeicherte Altform-Views zentral (assessment-views.ts). */
  async function reload(): Promise<void> {
    try {
      views = await listAssessmentViews();
      loaded = true;
      error = null;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  /** Speichert den aktuellen Filter-/Sortierzustand als neue View (Name Pflicht, eindeutig). */
  async function saveCurrentAsView(name: string): Promise<AssessmentView> {
    const created = await saveAssessmentView(name, currentFilters(), sort);
    await reload();
    return created;
  }

  /** Benennt eine View um und synchronisiert die Liste. */
  async function renameView(viewId: string, newName: string): Promise<void> {
    await renameAssessmentView(viewId, newName);
    await reload();
  }

  /** Löscht eine View und synchronisiert die Liste. */
  async function removeView(viewId: string): Promise<void> {
    await deleteAssessmentView(viewId);
    await reload();
  }

  /** Wendet eine View auf den Seitenzustand an und triggert das Neuladen (reloadNonce). */
  function applyView(view: AssessmentView): void {
    const ui = filtersToUiState(view.filters);
    classIds = ui.classIds;
    classMode = ui.classMode;
    subjectIds = ui.subjectIds;
    subjectMode = ui.subjectMode;
    kindIds = ui.kindIds;
    kindMode = ui.kindMode;
    search = ui.search;
    includeArchived = ui.includeArchived;
    sort = isAssessmentSort(view.sort) ? view.sort : DEFAULT_SORT;
    reloadNonce++;
  }

  /** „Alle Leistungen“: setzt den Zustand auf Default und triggert das Neuladen. */
  function resetToDefault(): void {
    classIds = [];
    classMode = "include";
    subjectIds = [];
    subjectMode = "include";
    kindIds = [];
    kindMode = "include";
    search = "";
    includeArchived = false;
    sort = DEFAULT_SORT;
    reloadNonce++;
  }

  /** Setzt ein einzelnes Facet zurück (Chip-Reset: leere Menge + include). */
  function resetFacet(facet: "class" | "subject" | "kind"): void {
    if (facet === "class") {
      classIds = [];
      classMode = "include";
    } else if (facet === "subject") {
      subjectIds = [];
      subjectMode = "include";
    } else {
      kindIds = [];
      kindMode = "include";
    }
  }

  /** Setzt alle Facet-Filter und die Suche zurück (globaler „Filter zurücksetzen“);
   *  Archiv-Flag und Sortierung bleiben unverändert. */
  function resetFilters(): void {
    resetFacet("class");
    resetFacet("subject");
    resetFacet("kind");
    search = "";
  }

  return {
    get views() {
      return views;
    },
    get loaded() {
      return loaded;
    },
    get error() {
      return error;
    },
    get classIds() {
      return classIds;
    },
    set classIds(value: number[]) {
      classIds = value;
    },
    get classMode() {
      return classMode;
    },
    set classMode(value: FilterMode) {
      classMode = value;
    },
    get subjectIds() {
      return subjectIds;
    },
    set subjectIds(value: number[]) {
      subjectIds = value;
    },
    get subjectMode() {
      return subjectMode;
    },
    set subjectMode(value: FilterMode) {
      subjectMode = value;
    },
    get kindIds() {
      return kindIds;
    },
    set kindIds(value: string[]) {
      kindIds = value;
    },
    get kindMode() {
      return kindMode;
    },
    set kindMode(value: FilterMode) {
      kindMode = value;
    },
    get search() {
      return search;
    },
    set search(value: string) {
      search = value;
    },
    get includeArchived() {
      return includeArchived;
    },
    set includeArchived(value: boolean) {
      includeArchived = value;
    },
    get sort() {
      return sort;
    },
    set sort(value: AssessmentSort) {
      sort = value;
    },
    get reloadNonce() {
      return reloadNonce;
    },
    get activeView() {
      return activeView;
    },
    get isDefault() {
      return isDefault;
    },
    currentFilters,
    reload,
    saveCurrentAsView,
    renameView,
    removeView,
    applyView,
    resetToDefault,
    resetFacet,
    resetFilters,
  };
}

export const assessmentViews = createAssessmentViewsState();
