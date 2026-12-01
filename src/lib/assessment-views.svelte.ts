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
  ALL_FILTER,
  ASSESSMENT_SORTS,
  DEFAULT_SORT,
  filtersToUiState,
  findActiveView,
  isAssessmentSort,
  isDefaultState,
  uiStateToFilters,
  type AssessmentSort,
} from "./assessment-views.js";

/**
 * Gemeinsamer Zustand der gespeicherten Leistungs-Views als Runes-Singleton — analog zu
 * classes-state.svelte.ts. Halter:
 *
 * - `views`: die gespeicherten Views (Backend: app_settings-Key „assessment_views“),
 *   geladen über list_assessment_views; nach jeder Mutation frisch synchronisiert.
 * - der AKTUELLE Filter-/Sortierzustand der Seite /assessments (UI-Form, Select-Werte als
 *   String). Er lebt hier zentral, damit Seite UND Sidebar denselben Zustand sehen:
 *   die Seite bindet ihre Filter direkt an dieses Singleton, die Sidebar liest es für die
 *   Aktiv-Erkennung und setzt es über applyView()/resetToDefault().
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

  // Aktueller Filter-/Sortierzustand der Seite /assessments.
  let classFilter = $state(ALL_FILTER);
  let subjectFilter = $state(ALL_FILTER);
  let kindFilter = $state(ALL_FILTER);
  let search = $state("");
  let includeArchived = $state(false);
  let sort = $state<AssessmentSort>(DEFAULT_SORT);
  let reloadNonce = $state(0);

  /** Kanonischer Filterzustand (View-Form) des aktuellen Seitenzustands. */
  function currentFilters(): AssessmentViewFilters {
    return uiStateToFilters({
      classFilter,
      subjectFilter,
      kindFilter,
      search,
      includeArchived,
    });
  }

  /** Die aktive View: erste gespeicherte View, deren Zustand exakt dem aktuellen entspricht. */
  const activeView = $derived(findActiveView(views, currentFilters(), sort));
  /** true, wenn der aktuelle Zustand dem Default entspricht (alle Filter offen, ohne Archiv). */
  const isDefault = $derived(isDefaultState(currentFilters(), sort));

  /** Lädt die View-Liste frisch (z. B. beim App-Start / Seitenaufruf). */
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
    classFilter = ui.classFilter;
    subjectFilter = ui.subjectFilter;
    kindFilter = ui.kindFilter;
    search = ui.search;
    includeArchived = ui.includeArchived;
    sort = isAssessmentSort(view.sort) ? view.sort : DEFAULT_SORT;
    reloadNonce++;
  }

  /** „Alle Leistungen“: setzt den Zustand auf Default und triggert das Neuladen. */
  function resetToDefault(): void {
    classFilter = ALL_FILTER;
    subjectFilter = ALL_FILTER;
    kindFilter = ALL_FILTER;
    search = "";
    includeArchived = false;
    sort = DEFAULT_SORT;
    reloadNonce++;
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
    get classFilter() {
      return classFilter;
    },
    set classFilter(value: string) {
      classFilter = value;
    },
    get subjectFilter() {
      return subjectFilter;
    },
    set subjectFilter(value: string) {
      subjectFilter = value;
    },
    get kindFilter() {
      return kindFilter;
    },
    set kindFilter(value: string) {
      kindFilter = value;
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
  };
}

export const assessmentViews = createAssessmentViewsState();

// Re-Export der Konstanten, damit Komponenten nicht zwei Module importieren müssen.
export { ALL_FILTER, ASSESSMENT_SORTS, DEFAULT_SORT };
