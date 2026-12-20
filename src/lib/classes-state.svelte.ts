import { errorMessage, listClasses, listSubjects, type Class, type Subject } from "$lib/ipc";
import { effectiveClassColor } from "$lib/class-colors";

/**
 * Gemeinsamer Klassenbestand (aktiv + archiviert) als Runes-Singleton — inkl. Fächern.
 *
 * Sidebar (Klassen-Untermenü), Klassenübersicht (/classes), Archiv (/classes/archive) und
 * Dashboard lesen dieselbe reaktive Liste; nach jeder Mutation (Anlegen, Bearbeiten, Löschen,
 * Archivieren, Duplizieren, Wiederherstellen, Fachfarbe ändern) wird einmal `reload()`
 * aufgerufen und alle Verbraucher aktualisieren sich.
 */
function createClassesState() {
  let classes = $state<Class[]>([]);
  let subjects = $state<Subject[]>([]);
  let loaded = $state(false);
  let error = $state<string | null>(null);
  // Staleness-Guard: nur die zuletzt gestartete Ladung darf State schreiben.
  let seq = 0;

  /** Lädt Klassen- und Fachliste (inkl. Archiv) frisch. */
  async function reload(): Promise<void> {
    const current = ++seq;
    try {
      const [all, allSubjects] = await Promise.all([listClasses(true), listSubjects()]);
      if (current !== seq) return;
      classes = all;
      subjects = allSubjects;
      loaded = true;
      error = null;
    } catch (e) {
      if (current !== seq) return;
      error = errorMessage(e);
    }
  }

  /** Fach nach ID (für Anzeige von Fachname/-farbe einer Klasse). */
  function subjectById(id: number): Subject | undefined {
    return subjects.find((s) => s.id === id);
  }

  /** Effektive Farbe einer Klasse: Klassen-Override ?? Fachfarbe (einzige Auflösungsstelle). */
  function colorOf(cls: Class): string {
    return effectiveClassColor(cls.color, subjectById(cls.subject_id)?.color ?? "#6b7280");
  }

  return {
    /** Alle Klassen inkl. archivierter. */
    get all() {
      return classes;
    },
    /** Nur aktive Klassen (Sidebar-Untermenü, Klassenübersicht). */
    get active() {
      return classes.filter((c) => !c.archived);
    },
    /** Nur archivierte Klassen (Archiv-Seite). */
    get archived() {
      return classes.filter((c) => c.archived);
    },
    /** Alle Fächer (mit Farbe), z. B. für /config und die Fach-Auswahl in Dialogen. */
    get subjects() {
      return subjects;
    },
    subjectById,
    colorOf,
    get loaded() {
      return loaded;
    },
    get error() {
      return error;
    },
    reload,
  };
}

export const classesState = createClassesState();
