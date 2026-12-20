import {
  classSchemeImpact,
  deleteClass,
  errorMessage,
  listGradingSchemes,
  promoteClass,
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
 * Klassen-Aktionen (Bearbeiten, Löschen, Archivieren, Hochstufen, Wiederherstellen) inkl.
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
    // Hochstufen-Dialog (neuer Name vorbelegt, z. B. 10a -> 11a).
    promoteTarget: null as Class | null,
    promoteName: "",
    promoteError: null as string | null,
    promoteSaving: false,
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

  /** Schlägt den Namen für das Hochstufen vor: führende Zahl wird erhöht („10a“ -> „11a“). */
  function suggestNextClassName(name: string): string {
    const match = name.match(/^(.*?)(\d+)(.*)$/s);
    if (match) return `${match[1]}${Number(match[2]) + 1}${match[3]}`;
    return `${name} (neu)`;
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

  /** Öffnet den Hochstufen-Dialog; der neue Name ist vorbelegt (editierbar), z. B. 10a -> 11a. */
  function openPromote(cls: Class) {
    state.promoteTarget = cls;
    state.promoteName = suggestNextClassName(cls.name);
    state.promoteError = null;
    state.promoteSaving = false;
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

  /**
   * Hochstufen: legt die neue Klasse transaktional im Backend an (Schüler werden als neue
   * Datensätze übernommen, Noten/Leistungen bleiben an der archivierten Klasse) und
   * navigiert anschließend zur neuen Klasse.
   */
  async function handlePromote(event: SubmitEvent) {
    event.preventDefault();
    const cls = state.promoteTarget;
    if (!cls) return;
    const newName = state.promoteName.trim();
    if (!newName) {
      state.promoteError = "Bitte einen Namen für die neue Klasse eingeben.";
      return;
    }
    // Kein Namens-Vergleich mit der Quellklasse und keine Dublettenprüfung:
    // Klassennamen sind seit Migration 0024 nicht mehr eindeutig.
    state.promoteSaving = true;
    state.promoteError = null;
    try {
      const created = await promoteClass(cls.id, newName);
      state.promoteTarget = null;
      await afterMutation();
      await options.onNavigate?.(created.id);
    } catch (e) {
      state.promoteError = errorMessage(e);
    } finally {
      state.promoteSaving = false;
    }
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
    openPromote,
    handlePromote,
    openRestore,
    handleRestore,
  };
}

export type ClassActions = ReturnType<typeof createClassActions>;
