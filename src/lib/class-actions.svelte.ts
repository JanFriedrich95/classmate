import {
  classSchemeImpact,
  deleteClass,
  errorMessage,
  listGradingSchemes,
  duplicateClass,
  setClassArchived,
  updateClass,
  updateClassColor,
  type Class,
  type GradingScheme,
  type SchemeChangeImpact,
} from "$lib/ipc";
import { classesState } from "$lib/classes-state.svelte.js";
import { effectiveClassColor } from "$lib/class-colors";

export type ClassActionsOptions = {
  /** Nach jeder Mutation (Liste neu geladen) — z. B. zusätzliche Seiten-Daten nachladen. */
  onChanged?: () => void | Promise<void>;
  /** Navigation nach Mutation — z. B. zur Detailansicht der neuen/wiederhergestellten Klasse. */
  onNavigate?: (classId: number) => void | Promise<void>;
  /** Nach dem Löschen einer Klasse — z. B. von deren Detailseite weg navigieren. */
  onDeleted?: (classId: number) => void | Promise<void>;
};

/**
 * Klassen-Aktionen (Bearbeiten, Löschen, Archivieren, Duplizieren, Wiederherstellen) inkl.
 * Dialog-Zustand als Runes-Composable. Wird von der Klassenübersicht (/classes) und der
 * Archiv-Seite (/classes/archive) je einmal instanziiert; die Dialoge rendert die Komponente
 * `class-action-dialogs.svelte`. Nach jeder Mutation wird der gemeinsame Klassenbestand
 * (classesState) neu geladen, damit Sidebar und Seiten synchron bleiben.
 */
export function createClassActions(options: ClassActionsOptions = {}) {
  const state = $state({
    // Notenschemata für den Edit-Dialog (lazy geladen).
    schemes: [] as GradingScheme[],
    // Edit-Dialog einer bestehenden Klasse (Name + Fach (Pflicht) + Schema + Farbe).
    classToEdit: null as Class | null,
    editClassName: "",
    editClassSubjectId: null as number | null,
    editClassSchemeId: null as number | null,
    /** null = Fachfarbe (Default); sonst Hex-Farbcode aus der Palette als Override. */
    editClassColor: null as string | null,
    editClassError: null as string | null,
    editSchemeImpact: null as SchemeChangeImpact | null,
    // Lösch-Bestätigung einer Klasse.
    classToDelete: null as Class | null,
    // Bestätigung zum Archivieren.
    archiveTarget: null as Class | null,
    archiveError: null as string | null,
    // Duplizierungs-Dialog: Defaults werden bei jedem Öffnen zurückgesetzt.
    duplicateTarget: null as Class | null,
    duplicateName: "",
    duplicateCopyGrades: false,
    duplicateCopyComments: false,
    duplicateArchiveSource: false,
    duplicateError: null as string | null,
    duplicateSaving: false,
    duplicateCreated: false,
    duplicateConfirmOpen: false,
    // Bestätigung zum Wiederherstellen einer archivierten Klasse.
    restoreTarget: null as Class | null,
    restoreError: null as string | null,
    restoreSaving: false,
    // Fehler der Lösch-Dialoge (Klasse/Schüler-Platzhalter, hier Klasse).
    dialogError: null as string | null,
  });

  /** Lädt den Klassenbestand neu und ruft die Callbacks der Seite auf. */
  async function afterMutation() {
    await classesState.reload();
    await options.onChanged?.();
  }

  /** Mapping zwischen number|null-IDs und den string-Werten der Selects (UI-Grenze). */
  function idToValue(id: number | null): string {
    return id === null ? "" : String(id);
  }

  function valueToId(value: string): number | null {
    return value === "" ? null : Number(value);
  }

  /** Effektive Farbe der aktuell bearbeiteten Klasse im Dialog (Override ?? Fachfarbe). */
  function editEffectiveColor(): string {
    const cls = state.classToEdit;
    if (!cls) return "#6b7280";
    const subjectColor = classesState.subjectById(state.editClassSubjectId ?? cls.subject_id)?.color
      ?? classesState.subjectById(cls.subject_id)?.color
      ?? "#6b7280";
    return effectiveClassColor(state.editClassColor, subjectColor);
  }

  /** Öffnet den Edit-Dialog einer Klasse (Name + Fach + Schema + Farbe; Schemata lazy laden). */
  async function openEditClass(cls: Class) {
    state.classToEdit = cls;
    state.editClassName = cls.name;
    state.editClassSubjectId = cls.subject_id;
    state.editClassSchemeId = cls.grading_scheme_id;
    state.editClassColor = cls.color;
    state.editClassError = null;
    state.editSchemeImpact = null;
    if (state.schemes.length === 0) {
      try {
        state.schemes = await listGradingSchemes();
      } catch {
        state.schemes = [];
      }
    }
  }

  /** Prüft beim Schema-Wechsel die Auswirkung auf bestehende Noten (Warnung, kein Blocker). */
  async function checkSchemeImpact() {
    const cls = state.classToEdit;
    const schemeId = state.editClassSchemeId;
    if (!cls || schemeId === null || schemeId === cls.grading_scheme_id) {
      state.editSchemeImpact = null;
      return;
    }
    try {
      state.editSchemeImpact = await classSchemeImpact(cls.id, schemeId);
    } catch {
      state.editSchemeImpact = null;
    }
  }

  async function handleUpdateClass(event: SubmitEvent) {
    event.preventDefault();
    const cls = state.classToEdit;
    const schemeId = state.editClassSchemeId;
    const subjectId = state.editClassSubjectId;
    if (!cls || schemeId === null || subjectId === null) return;
    const name = state.editClassName.trim();
    if (!name) {
      state.editClassError = "Bitte einen Klassennamen eingeben.";
      return;
    }
    try {
      await updateClass(cls.id, name, subjectId, schemeId);
      // Farbe nur anfassen, wenn sie sich geändert hat (null = zurück auf Fachfarbe).
      if (state.editClassColor !== cls.color) {
        await updateClassColor(cls.id, state.editClassColor);
      }
      state.classToEdit = null;
      state.editSchemeImpact = null;
      state.editClassError = null;
      await afterMutation();
    } catch (e) {
      state.editClassError = errorMessage(e);
    }
  }

  /** Öffnet die Lösch-Bestätigung einer Klasse. */
  function openDelete(cls: Class) {
    state.classToDelete = cls;
    state.dialogError = null;
  }

  async function handleDeleteClass() {
    const cls = state.classToDelete;
    if (!cls) return;
    state.dialogError = null;
    try {
      await deleteClass(cls.id);
      state.classToDelete = null;
      await afterMutation();
      await options.onDeleted?.(cls.id);
    } catch (e) {
      state.dialogError = errorMessage(e);
    }
  }

  /** Öffnet die Bestätigung zum Archivieren. */
  function openArchiveConfirm(cls: Class) {
    state.archiveTarget = cls;
    state.archiveError = null;
  }

  /** Öffnet den Duplizierungs-Dialog mit allen Defaults der Quellklasse. */
  function openDuplicate(cls: Class) {
    state.duplicateTarget = cls;
    state.duplicateName = cls.name;
    state.duplicateCopyGrades = false;
    state.duplicateCopyComments = false;
    state.duplicateArchiveSource = false;
    state.duplicateError = null;
    state.duplicateSaving = false;
    state.duplicateCreated = false;
    state.duplicateConfirmOpen = false;
  }

  /** Öffnet die Bestätigung zum Wiederherstellen einer archivierten Klasse. */
  function openRestore(cls: Class) {
    state.restoreTarget = cls;
    state.restoreError = null;
    state.restoreSaving = false;
  }

  /** Archiviert die Klasse nach Bestätigung; sie wandert aus allen Standard-Ansichten ins Archiv. */
  async function handleArchive() {
    const cls = state.archiveTarget;
    if (!cls) return;
    state.archiveError = null;
    try {
      await setClassArchived(cls.id, true);
      state.archiveTarget = null;
      await afterMutation();
    } catch (e) {
      state.archiveError = errorMessage(e);
    }
  }

  /** Validiert nur die Pflichtangabe; Namensgleichheit ist ausdrücklich zulässig. */
  function validDuplicateName(): boolean {
    if (state.duplicateName.trim()) return true;
    state.duplicateError = "Bitte einen Klassennamen eingeben.";
    return false;
  }

  /** Führt den Backend-Aufruf aus; nur diese Funktion verändert den Klassenbestand. */
  async function persistDuplicate() {
    const cls = state.duplicateTarget;
    if (!cls || state.duplicateCreated || !validDuplicateName()) return;
    state.duplicateSaving = true;
    state.duplicateError = null;
    try {
      const created = await duplicateClass(
        cls.id,
        state.duplicateName.trim(),
        state.duplicateCopyGrades,
        state.duplicateCopyComments,
        state.duplicateArchiveSource,
      );
      // Die Klasse ist jetzt bereits angelegt. Selbst wenn Nachladen oder Navigation
      // fehlschlagen, bleibt der Dialog mit Fehler und Eingaben offen, aber das
      // Absenden ist gesperrt, damit kein zweites Duplikat entstehen kann.
      state.duplicateCreated = true;
      await afterMutation();
      await options.onNavigate?.(created.id);
      state.duplicateTarget = null;
      state.duplicateConfirmOpen = false;
      state.duplicateCreated = false;
    } catch (e) {
      state.duplicateError = state.duplicateCreated
        ? `Die Klasse wurde bereits angelegt. ${errorMessage(e)}`
        : errorMessage(e);
    } finally {
      state.duplicateSaving = false;
    }
  }

  /**
   * Absenden des Hauptdialogs: ohne Originalarchivierung sofort duplizieren. Mit
   * Originalarchivierung öffnet nur die zweite Bestätigung; hier erfolgt kein Backend-Aufruf.
   */
  async function handleDuplicate(event: SubmitEvent) {
    event.preventDefault();
    if (!state.duplicateTarget || state.duplicateCreated || !validDuplicateName()) return;
    if (state.duplicateArchiveSource) {
      state.duplicateError = null;
      state.duplicateConfirmOpen = true;
      return;
    }
    await persistDuplicate();
  }

  /** Explizite Bestätigung der Originalarchivierung und damit Auslöser des Backend-Aufrufs. */
  async function confirmDuplicateArchive() {
    await persistDuplicate();
  }

  /** Schließt nur die Bestätigung; sämtliche Hauptdialog-Eingaben bleiben erhalten. */
  function cancelDuplicateArchive() {
    state.duplicateConfirmOpen = false;
  }

  /**
   * Wiederherstellen: setzt archived zurück auf 0. Eine namensbedingte Sperre gibt es
   * nicht (Migration 0024: Klassennamen sind nicht mehr eindeutig) — der Name darf
   * auch dann derselbe sein wie den einer anderen Klasse.
   */
  async function handleRestore() {
    const cls = state.restoreTarget;
    if (!cls) return;
    state.restoreSaving = true;
    state.restoreError = null;
    try {
      await setClassArchived(cls.id, false);
      state.restoreTarget = null;
      await afterMutation();
      await options.onNavigate?.(cls.id);
    } catch (e) {
      state.restoreError = errorMessage(e);
    } finally {
      state.restoreSaving = false;
    }
  }

  return {
    state,
    idToValue,
    valueToId,
    openEditClass,
    editEffectiveColor,
    checkSchemeImpact,
    handleUpdateClass,
    openDelete,
    handleDeleteClass,
    openArchiveConfirm,
    handleArchive,
    openDuplicate,
    handleDuplicate,
    confirmDuplicateArchive,
    cancelDuplicateArchive,
    openRestore,
    handleRestore,
  };
}

export type ClassActions = ReturnType<typeof createClassActions>;
