<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import {
    addClass,
    addIndividualGrade,
    addStudent,
    addStudentsBulk,
    classOverview,
    classSchemeImpact,
    deleteClass,
    deleteIndividualGrade,
    deleteStudent,
    errorMessage,
    listClasses,
    listGradingSchemes,
    listIndividualGrades,
    listStudents,
    listSubjects,
    promoteClass,
    setClassArchived,
    updateClass,
    updateIndividualGrade,
    updateStudent,
    weightPercent,
    type Class,
    type ClassOverview,
    type ClassOverviewColumn,
    type ClassOverviewRow,
    type GradeType,
    type GradingScheme,
    type IndividualGrade,
    type SchemeChangeImpact,
    type Student,
    type Subject,
  } from "$lib/ipc";
  import {
    compareBestFirst,
    formatSchemeValue,
    parseSchemeValueInput,
    schemeScaleLabel,
    schemeValueError,
  } from "$lib/grading-model.js";
  import { scoreColorClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { formatWeightingWithPercent } from "$lib/weighting-model.js";
  import WeightingInfo from "$lib/components/weighting-info.svelte";
  import { cn } from "$lib/utils.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Textarea } from "$lib/components/ui/textarea/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import ListPlusIcon from "@lucide/svelte/icons/list-plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import CheckIcon from "@lucide/svelte/icons/check";
  import XIcon from "@lucide/svelte/icons/x";
  import ArrowUpIcon from "@lucide/svelte/icons/arrow-up";
  import ArrowDownIcon from "@lucide/svelte/icons/arrow-down";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import ChartColumnIcon from "@lucide/svelte/icons/chart-column";
  import ArchiveIcon from "@lucide/svelte/icons/archive";
  import ArchiveRestoreIcon from "@lucide/svelte/icons/archive-restore";
  import GraduationCapIcon from "@lucide/svelte/icons/graduation-cap";

  type View = "students" | "overview";

  const viewTabs: { id: View; label: string }[] = [
    { id: "students", label: "Schüler" },
    { id: "overview", label: "Übersicht" },
  ];

  let classes = $state<Class[]>([]);
  let students = $state<Student[]>([]);
  let subjects = $state<Subject[]>([]);
  let schemes = $state<GradingScheme[]>([]);
  let overview = $state<ClassOverview | null>(null);

  let selectedClassId = $state<number | null>(null);
  let view = $state<View>("students");

  // ---------- Archiv / Hochstufen ----------

  /** Tab der Klassenliste: aktive Klassen oder Archiv. */
  type ClassTab = "active" | "archive";
  let classTab = $state<ClassTab>("active");

  // Klasse, für die das Archiv-Menü (Archivieren/Hochstufen) geöffnet ist.
  let classMenu = $state<Class | null>(null);
  // Klasse, deren Archivierung bestätigt werden soll.
  let archiveTarget = $state<Class | null>(null);
  // Klasse, die hochgestuft werden soll (Dialog mit neuem Namen).
  let promoteTarget = $state<Class | null>(null);
  let promoteName = $state("");
  let promoteError = $state<string | null>(null);
  let promoteSaving = $state(false);
  // Klasse, die aus dem Archiv wiederhergestellt werden soll.
  let restoreTarget = $state<Class | null>(null);
  let restoreError = $state<string | null>(null);
  let restoreSaving = $state(false);
  // Fehler der Archiv-Aktionen (steht im jeweiligen Dialog).
  let archiveError = $state<string | null>(null);
  // Statistik je archivierter Klasse (Schüler/Leistungen/Schnitt), Schlüssel class.id.
  interface ArchiveStat {
    students: number;
    exams: number;
    average: number | null;
  }
  let archiveStats = $state<Record<number, ArchiveStat>>({});
  let archiveStatsSeq = 0;

  let error = $state<string | null>(null);
  // Pro Bereich ein eigener Fehler-State, damit die Meldung inline am betroffenen Formular steht.
  let classError = $state<string | null>(null);
  let studentError = $state<string | null>(null);
  // Fehler der Lösch-Dialoge (Klasse/Schüler).
  let dialogError = $state<string | null>(null);

  let newClassName = $state("");
  // Notenschema für die neue Klasse (Default: erstes 'grade'-Schema, z. B. „Noten (1-6)“).
  let newClassSchemeId = $state<number | null>(null);

  // Edit-Dialog einer bestehenden Klasse (Name + Schema; Schema-Wechsel nur mit Warnung).
  let classToEdit = $state<Class | null>(null);
  let editClassName = $state("");
  let editClassSchemeId = $state<number | null>(null);
  let editClassError = $state<string | null>(null);
  // Auswirkung eines Schema-Wechsels auf bestehende Noten (Warnung), null = nicht geprüft/kein Wechsel.
  let editSchemeImpact = $state<SchemeChangeImpact | null>(null);
  let newStudentFirstName = $state("");
  let newStudentLastName = $state("");

  // Element-Ref des Vorname-Felds (bind:ref auf der Input-Komponente, die intern
  // bind:this am nativen <input> nutzt): Nach dem Anlegen Fokus zurücksetzen.
  let firstNameInput = $state<HTMLInputElement | null>(null);

  // Inline-Umbenennen eines Schülers.
  let editingStudentId = $state<number | null>(null);
  let editFirstName = $state("");
  let editLastName = $state("");

  // Lösch-Kandidaten für die Bestätigungsdialoge.
  let studentToDelete = $state<Student | null>(null);
  let classToDelete = $state<Class | null>(null);

  // Bulk-Import über Modal ("Liste einfügen").
  let bulkOpen = $state(false);
  let bulkText = $state("");
  let bulkSeparator = $state("newline");
  let bulkError = $state<string | null>(null);
  let bulkImporting = $state(false);

  // ---------- Einzelnoten-Dialog (pro Schüler) ----------

  // Schülerzeile, für die der Dialog geöffnet ist; null = Dialog zu.
  let gradesStudent = $state<ClassOverviewRow | null>(null);
  let gradesOpen = $state(false);
  let individualGrades = $state<IndividualGrade[]>([]);
  let gradesListError = $state<string | null>(null);

  // Erfassungsformular.
  let formSubjectId = $state<number | null>(null);
  let formValue = $state("");
  let formWeighting = $state<number | null>(1);
  let formGradeType = $state<GradeType>("muendlich");
  let formDate = $state(todayIso());
  let formNote = $state("");
  let formError = $state<string | null>(null);
  let formSaving = $state(false);
  // ID der Einzelnote, die gerade gelöscht wird (deaktiviert deren Icon).
  let deletingGradeId = $state<number | null>(null);
  // Edit-Flow: ID der Einzelnote, die gerade im Formular bearbeitet wird (null = neu anlegen).
  let editingGradeId = $state<number | null>(null);
  // Bisherige Gewichtung der bearbeiteten Einzelnote (replaceWeight für die Prozentanzeige).
  let editingGradeWeight = $state<number | null>(null);
  // Live aufgelöste Prozentwirkung der Gewichtung im Formular (debounced via Backend).
  let gradePercent = $state<number | null>(null);
  // Prozentwirkung je Zeile der Einzelnoten-Liste, Schlüssel grade.id.
  let gradePercents = $state<Record<number, number | null>>({});
  let percentTimer: ReturnType<typeof setTimeout> | undefined;

  const gradeTypeOptions: { value: GradeType; label: string }[] = [
    { value: "muendlich", label: "Mündlich" },
    { value: "heft", label: "Heft" },
    { value: "sonstige", label: "Sonstige" },
  ];

  function gradeTypeLabel(type: GradeType): string {
    return gradeTypeOptions.find((o) => o.value === type)?.label ?? type;
  }

  /** Heutiges Datum als ISO-String (JJJJ-MM-TT) in lokaler Zeit. */
  function todayIso(): string {
    const now = new Date();
    const year = now.getFullYear();
    const month = String(now.getMonth() + 1).padStart(2, "0");
    const day = String(now.getDate()).padStart(2, "0");
    return `${year}-${month}-${day}`;
  }

  /** ISO-Datum (JJJJ-MM-TT) als TT.MM.JJJJ. */
  function formatDate(iso: string): string {
    const [year, month, day] = iso.split("-");
    return `${day}.${month}.${year}`;
  }

  /**
   * Parst die Noten-Eingabe (deutsches Komma erlaubt) — gespiegelt zu valid_grade_value
   * im Backend: gültige Zahl auf der Skala des Notenschemas der Klasse (Wertebereich +
   * Schritt-Raster, z. B. 1–6 in 0,25-Schritten oder 15–0 in ganzen Punkten).
   * Liefert null bei ungültiger Eingabe.
   */
  function parseGradeInput(raw: string): number | null {
    const scheme = selectedScheme;
    if (!scheme) return null;
    return parseSchemeValueInput(raw, scheme);
  }

  // Mapping zwischen number|null-IDs und den string-Werten der Selects (UI-Grenze).
  function idToValue(id: number | null): string {
    return id === null ? "" : String(id);
  }

  function valueToId(value: string): number | null {
    return value === "" ? null : Number(value);
  }

  const separatorOptions = [
    { value: "newline", label: "Zeilen" },
    { value: "comma", label: "Komma" },
  ];

  /** Ein geparster Eintrag der eingefügten Liste; `valid=false` bei fehlerhafter Zeile. */
  interface ParsedStudent {
    firstName: string;
    lastName: string;
    line: string;
    valid: boolean;
  }

  /**
   * Zerlegt den Text in Einheiten (Zeilen bzw. bei "Komma" zusätzlich kommagetrennt),
   * trimmt sie und ignoriert Leerzeilen. Jede Einheit wird am ersten Leerzeichen in
   * Vorname/Nachname geteilt (Rest = Nachname, damit mehrteilige Nachnamen funktionieren).
   * Einheiten ohne Leerzeichen sind fehlerhaft (`valid=false`) und werden nicht angelegt.
   */
  function parseStudentList(text: string, separator: string): ParsedStudent[] {
    const units =
      separator === "comma" ? text.split("\n").flatMap((line) => line.split(",")) : text.split("\n");
    const parsed: ParsedStudent[] = [];
    for (const raw of units) {
      const line = raw.trim();
      if (!line) continue;
      const splitAt = line.search(/\s/);
      if (splitAt <= 0) {
        parsed.push({ firstName: "", lastName: "", line, valid: false });
      } else {
        parsed.push({
          firstName: line.slice(0, splitAt),
          lastName: line.slice(splitAt).trim(),
          line,
          valid: true,
        });
      }
    }
    return parsed;
  }

  const parsedStudents = $derived(parseStudentList(bulkText, bulkSeparator));
  const validStudents = $derived(parsedStudents.filter((s) => s.valid));
  const invalidCount = $derived(parsedStudents.length - validStudents.length);

  const selectedClass = $derived(classes.find((c) => c.id === selectedClassId) ?? null);

  /** Aufteilung der geladenen Klassen (inkl. Archiv) in aktive und archivierte. */
  const activeClasses = $derived(classes.filter((c) => !c.archived));
  const archivedClasses = $derived(classes.filter((c) => c.archived));

  /** Ist die gewählte Klasse archiviert? (Steuert das Archiv-Badge im Kopfbereich.) */
  const selectedIsArchived = $derived(selectedClass?.archived ?? false);

  /** Schlägt den Namen für das Hochstufen vor: führende Zahl wird erhöht („10a“ -> „11a“). */
  function suggestNextClassName(name: string): string {
    const match = name.match(/^(.*?)(\d+)(.*)$/s);
    if (match) return `${match[1]}${Number(match[2]) + 1}${match[3]}`;
    return `${name} (neu)`;
  }

  /** Notenschema der gewählten Klasse (Bewertungssystem für Anzeige, Validierung, Sortierung). */
  const selectedScheme = $derived(
    schemes.find((s) => s.id === (overview?.grading_scheme_id ?? selectedClass?.grading_scheme_id)) ?? null,
  );

  /** Default-Schema für die Klassenanlage: erstes 'grade'-Schema (Seed: „Noten (1-6)“). */
  const defaultSchemeId = $derived(
    schemes.find((s) => s.kind === "grade")?.id ?? schemes[0]?.id ?? null,
  );

  // ---------- Übersicht-Tab: Statistik, Sortierung, Filter (nur client-seitig) ----------

  type SortKey = "name" | "average" | "missing";
  type SortDir = "asc" | "desc";

  // `sort = null` ist der Default-Zustand: Nachname aufsteigend.
  let sort = $state<{ key: SortKey; dir: SortDir } | null>(null);
  let overviewQuery = $state("");
  let onlyMissing = $state(false);

  /** Schülerzeile angereichert um abgeleitete Werte (Kopie, die geladenen Daten bleiben unverändert). */
  interface OverviewRowView extends ClassOverviewRow {
    missing: number;
  }

  function compareNames(a: ClassOverviewRow, b: ClassOverviewRow): number {
    return (
      a.last_name.localeCompare(b.last_name, "de", { sensitivity: "base" }) ||
      a.first_name.localeCompare(b.first_name, "de", { sensitivity: "base" })
    );
  }

  // Pro Schüler: Anzahl fehlender Noten. Der gewichtete Schnitt (`average`) und der
  // Klassenschnitt (`class_average`) werden im Rust-Backend berechnet (KA-Noten mit
  // exams.weighting, Einzelnoten mit grades.weighting — jede Note genau einmal).
  const overviewRows: OverviewRowView[] = $derived(
    (overview?.rows ?? []).map((row) => ({
      ...row,
      missing: row.values.filter((v) => v === null).length,
    })),
  );

  // Kachel-Werte, ebenfalls rein aus den ohnehin geladenen Daten berechnet.
  const studentCount = $derived(overview?.rows.length ?? 0);
  const examCount = $derived(overview?.columns.length ?? 0);
  const classAverage = $derived(overview?.class_average ?? null);
  const filledCells = $derived(
    overview ? overview.rows.reduce((acc, row) => acc + row.values.filter((v) => v !== null).length, 0) : 0,
  );
  const totalCells = $derived(studentCount * examCount);
  const completeness = $derived(totalCells > 0 ? (filledCells / totalCells) * 100 : null);

  // Auswahlliste der Kachel „Leistungen“: Offen-Zustand des Popovers.
  let examsPopoverOpen = $state(false);

  // Leistungen der Klasse chronologisch absteigend (neueste zuerst, bei gleichem Datum höhere ID zuerst).
  // filter/sort arbeiten auf einer Kopie, die geladenen Daten bleiben unverändert.
  const examColumnsDesc = $derived(
    [...(overview?.columns ?? [])].sort(
      (a, b) => b.date.localeCompare(a.date) || b.exam_id - a.exam_id,
    ),
  );

  /** Klick auf einen Listeneintrag: Overlay schließen, dann zur Detailansicht der Leistung navigieren. */
  async function openExamDetail(column: ClassOverviewColumn) {
    examsPopoverOpen = false;
    await goto(`/assessments/${column.exam_id}`);
  }

  // Effektive Sortierung (Default: Nachname aufsteigend).
  const activeSort = $derived(sort ?? { key: "name" as SortKey, dir: "asc" as SortDir });

  /**
   * Dreizustand pro Spalte: asc -> desc -> zurück auf Default (Name asc).
   * Von Default (Name asc) aus toggelt der Klick auf „Schüler" direkt nach desc;
   * bei den berechneten Spalten startet der erste Klick bei asc.
   */
  function toggleSort(key: SortKey) {
    const effective = sort ?? { key: "name" as SortKey, dir: "asc" as SortDir };
    if (effective.key !== key) {
      sort = { key, dir: "asc" };
    } else if (effective.dir === "asc") {
      sort = { key, dir: "desc" };
    } else {
      sort = null;
    }
  }

  // Gefilterte und sortierte Zeilen fürs Rendern; die geladenen Daten werden nicht verändert.
  const visibleRows = $derived.by(() => {
    const query = overviewQuery.trim().toLowerCase();
    let rows = overviewRows.filter((row) => {
      if (query) {
        const haystack = `${row.first_name} ${row.last_name}`.toLowerCase();
        if (!haystack.includes(query)) return false;
      }
      if (onlyMissing && row.missing === 0) return false;
      return true;
    });
    const { key, dir } = activeSort;
    const factor = dir === "asc" ? 1 : -1;
    // Richtungslogik des Schemas: asc = beste zuerst (grade: aufsteigend, points: absteigend).
    const schemeKind = selectedScheme?.kind ?? "grade";
    return [...rows].sort((a, b) => {
      if (key === "name") return factor * compareNames(a, b);
      if (key === "missing") return factor * (a.missing - b.missing) || compareNames(a, b);
      // Schnitt: Schüler ohne Noten immer zuletzt, sonst richtungsabhängig nach Schema.
      const cmp = compareBestFirst(schemeKind, a.average, b.average);
      return factor * cmp || compareNames(a, b);
    });
  });

  // Staleness-Guard: nur die zuletzt gestartete Ladung darf State schreiben.
  let classDataSeq = 0;

  // Start: Klassen (inkl. Archiv), Fächer und Notenschemata laden, erste aktive Klasse vorbelegen.
  // State wird erst nach dem ersten await gelesen/geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        const [loadedClasses, loadedSubjects, loadedSchemes] = await Promise.all([
          listClasses(true),
          listSubjects(),
          listGradingSchemes(),
        ]);
        classes = loadedClasses;
        subjects = loadedSubjects;
        schemes = loadedSchemes;
        // Default für die Klassenanlage: erstes 'grade'-Schema (z. B. „Noten (1-6)“).
        newClassSchemeId ??= loadedSchemes.find((s) => s.kind === "grade")?.id ?? loadedSchemes[0]?.id ?? null;
        if (selectedClassId === null && loadedClasses.length > 0) {
          // Optionaler Query-Param (z. B. vom Dashboard): Klasse vorwählen, wenn sie existiert.
          const requested = Number(page.url.searchParams.get("class"));
          const requestedClass = loadedClasses.find((c) => c.id === requested) ?? null;
          const initial = requestedClass ?? loadedClasses.find((c) => !c.archived) ?? null;
          if (initial) {
            selectedClassId = initial.id;
            classTab = initial.archived ? "archive" : "active";
          }
        }
      } catch (e) {
        error = errorMessage(e);
      }
    })();
  });

  /** Lädt die Klassenliste (inkl. Archiv) frisch — nach allen Mutationen aufrufen. */
  async function reloadClasses() {
    classes = await listClasses(true);
  }

  // Statistik der archivierten Klassen nachladen, sobald der Archiv-Tab aktiv ist.
  $effect(() => {
    if (classTab !== "archive") return;
    const ids = archivedClasses.map((c) => c.id);
    const seq = ++archiveStatsSeq;
    void (async () => {
      const entries = await Promise.all(
        ids.map(async (id) => {
          try {
            const overview = await classOverview(id);
            return [
              id,
              {
                students: overview.rows.length,
                exams: overview.columns.length,
                average: overview.class_average,
              },
            ] as const;
          } catch {
            return [id, null] as const;
          }
        }),
      );
      if (seq !== archiveStatsSeq) return;
      const next: Record<number, ArchiveStat> = {};
      for (const [id, stat] of entries) if (stat) next[id] = stat;
      archiveStats = next;
    })();
  });

  // Abhängige Daten der gewählten Klasse nachladen: Schüler und Notenmatrix.
  $effect(() => {
    void reloadClassData(selectedClassId);
  });

  async function reloadClassData(classId: number | null) {
    const seq = ++classDataSeq;
    if (classId === null) {
      students = [];
      overview = null;
      return;
    }
    try {
      const [loadedStudents, loadedOverview] = await Promise.all([
        listStudents(classId),
        classOverview(classId),
      ]);
      if (seq !== classDataSeq) return;
      students = loadedStudents;
      overview = loadedOverview;
      error = null;
    } catch (e) {
      if (seq !== classDataSeq) return;
      error = errorMessage(e);
    }
  }

  function selectClass(id: number) {
    selectedClassId = id;
    editingStudentId = null;
    studentError = null;
  }

  async function handleAddClass(event: SubmitEvent) {
    event.preventDefault();
    const name = newClassName.trim();
    if (!name) {
      classError = "Bitte einen Klassennamen eingeben.";
      return;
    }
    try {
      const created = await addClass(name, newClassSchemeId ?? defaultSchemeId);
      await reloadClasses();
      selectedClassId = created.id;
      classTab = "active";
      newClassName = "";
      classError = null;
      error = null;
    } catch (e) {
      classError = errorMessage(e);
    }
  }

  /** Öffnet den Edit-Dialog einer Klasse (Name + Notenschema). */
  function openEditClass(cls: Class) {
    classToEdit = cls;
    editClassName = cls.name;
    editClassSchemeId = cls.grading_scheme_id;
    editClassError = null;
    editSchemeImpact = null;
  }

  /** Prüft beim Schema-Wechsel die Auswirkung auf bestehende Noten (Warnung, kein Blocker). */
  async function checkSchemeImpact() {
    const cls = classToEdit;
    const schemeId = editClassSchemeId;
    if (!cls || schemeId === null || schemeId === cls.grading_scheme_id) {
      editSchemeImpact = null;
      return;
    }
    try {
      editSchemeImpact = await classSchemeImpact(cls.id, schemeId);
    } catch {
      editSchemeImpact = null;
    }
  }

  async function handleUpdateClass(event: SubmitEvent) {
    event.preventDefault();
    const cls = classToEdit;
    const schemeId = editClassSchemeId;
    if (!cls || schemeId === null) return;
    const name = editClassName.trim();
    if (!name) {
      editClassError = "Bitte einen Klassennamen eingeben.";
      return;
    }
    try {
      await updateClass(cls.id, name, schemeId);
      classToEdit = null;
      editSchemeImpact = null;
      await reloadClasses();
      editClassError = null;
      error = null;
      if (selectedClassId === cls.id) await reloadClassData(cls.id);
    } catch (e) {
      editClassError = errorMessage(e);
    }
  }

  async function handleDeleteClass() {
    const cls = classToDelete;
    if (!cls) return;
    dialogError = null;
    try {
      await deleteClass(cls.id);
      classToDelete = null;
      await reloadClasses();
      if (selectedClassId === cls.id) {
        // Nach dem Löschen die erste aktive Klasse wählen (Archiv-Tab nur bei Bedarf).
        const firstActive = classes.find((c) => !c.archived);
        selectedClassId = firstActive ? firstActive.id : null;
        classTab = "active";
      }
      error = null;
    } catch (e) {
      dialogError = errorMessage(e);
    }
  }

  // ---------- Archivieren / Hochstufen / Wiederherstellen ----------

  /** Öffnet das Archiv-Menü einer aktiven Klasse (Optionen: archivieren, hochstufen). */
  function openClassMenu(cls: Class) {
    classMenu = cls;
    archiveError = null;
  }

  /** Öffnet die Bestätigung zum Archivieren. */
  function openArchiveConfirm(cls: Class) {
    archiveTarget = cls;
    archiveError = null;
  }

  /** Öffnet den Hochstufen-Dialog; der neue Name ist vorbelegt (editierbar), z. B. 10a -> 11a. */
  function openPromote(cls: Class) {
    promoteTarget = cls;
    promoteName = suggestNextClassName(cls.name);
    promoteError = null;
    promoteSaving = false;
  }

  /** Öffnet die Bestätigung zum Wiederherstellen einer archivierten Klasse. */
  function openRestore(cls: Class) {
    restoreTarget = cls;
    restoreError = null;
    restoreSaving = false;
  }

  /** Archiviert die Klasse nach Bestätigung; sie wandert aus allen Standard-Ansichten ins Archiv. */
  async function handleArchive() {
    const cls = archiveTarget;
    if (!cls) return;
    archiveError = null;
    try {
      await setClassArchived(cls.id, true);
      archiveTarget = null;
      classMenu = null;
      await reloadClasses();
      if (selectedClassId === cls.id) {
        const firstActive = classes.find((c) => !c.archived);
        selectedClassId = firstActive ? firstActive.id : null;
        classTab = "active";
      }
      error = null;
    } catch (e) {
      archiveError = errorMessage(e);
    }
  }

  /**
   * Hochstufen: legt die neue Klasse transaktional im Backend an (Schüler werden als neue
   * Datensätze übernommen, Noten/Leistungen bleiben an der archivierten Klasse) und wählt
   * die neue Klasse anschließend aus.
   */
  async function handlePromote(event: SubmitEvent) {
    event.preventDefault();
    const cls = promoteTarget;
    if (!cls) return;
    const newName = promoteName.trim();
    if (!newName) {
      promoteError = "Bitte einen Namen für die neue Klasse eingeben.";
      return;
    }
    if (newName === cls.name) {
      promoteError = `Der Name muss sich von „${cls.name}“ unterscheiden — bitte z. B. die nächsthöhere Jahrgangsstufe wählen.`;
      return;
    }
    promoteSaving = true;
    promoteError = null;
    try {
      const created = await promoteClass(cls.id, newName);
      promoteTarget = null;
      classMenu = null;
      await reloadClasses();
      selectedClassId = created.id;
      classTab = "active";
      error = null;
    } catch (e) {
      promoteError = errorMessage(e);
    } finally {
      promoteSaving = false;
    }
  }

  /**
   * Wiederherstellen: setzt archived zurück auf 0. Ist der Name inzwischen an eine andere
   * Klasse vergeben, meldet das Backend den UNIQUE-Konflikt als Fehlermeldung im Dialog.
   */
  async function handleRestore() {
    const cls = restoreTarget;
    if (!cls) return;
    restoreSaving = true;
    restoreError = null;
    try {
      await setClassArchived(cls.id, false);
      restoreTarget = null;
      await reloadClasses();
      selectedClassId = cls.id;
      classTab = "active";
      error = null;
    } catch (e) {
      restoreError = errorMessage(e);
    } finally {
      restoreSaving = false;
    }
  }

  async function handleAddStudent(event: SubmitEvent) {
    event.preventDefault();
    const classId = selectedClassId;
    if (classId === null) {
      studentError = "Bitte zuerst eine Klasse auswählen.";
      return;
    }
    try {
      await addStudent(classId, newStudentFirstName, newStudentLastName);
      // Felder leeren und Fokus zurück auf das Vorname-Feld für die nächste Erfassung.
      newStudentFirstName = "";
      newStudentLastName = "";
      studentError = null;
      error = null;
      await reloadClassData(classId);
      firstNameInput?.focus();
    } catch (e) {
      studentError = errorMessage(e);
    }
  }

  function openBulkDialog() {
    bulkError = null;
    bulkOpen = true;
  }

  async function handleBulkImport(event: SubmitEvent) {
    event.preventDefault();
    const classId = selectedClassId;
    if (classId === null) {
      bulkError = "Bitte zuerst eine Klasse auswählen.";
      return;
    }
    if (validStudents.length === 0) {
      bulkError = "Keine gültigen Schüler in der Liste.";
      return;
    }
    bulkImporting = true;
    bulkError = null;
    try {
      // Nur die gültigen Zeilen werden übernommen; die Command läuft in einer Transaktion.
      await addStudentsBulk(
        classId,
        validStudents.map((s) => ({ firstName: s.firstName, lastName: s.lastName })),
      );
      bulkOpen = false;
      bulkText = "";
      error = null;
      await reloadClassData(classId);
    } catch (e) {
      bulkError = errorMessage(e);
    } finally {
      bulkImporting = false;
    }
  }

  function startEditStudent(student: Student) {
    editingStudentId = student.id;
    editFirstName = student.first_name;
    editLastName = student.last_name;
    studentError = null;
  }

  function cancelEditStudent() {
    editingStudentId = null;
    studentError = null;
  }

  async function handleSaveStudent(student: Student) {
    const classId = selectedClassId;
    if (classId === null) return;
    if (!editFirstName.trim() || !editLastName.trim()) {
      studentError = "Vor- und Nachname dürfen nicht leer sein.";
      return;
    }
    try {
      await updateStudent(student.id, classId, editFirstName, editLastName);
      editingStudentId = null;
      studentError = null;
      error = null;
      await reloadClassData(classId);
    } catch (e) {
      studentError = errorMessage(e);
    }
  }

  async function handleDeleteStudent() {
    const student = studentToDelete;
    if (!student) return;
    dialogError = null;
    try {
      await deleteStudent(student.id);
      studentToDelete = null;
      if (editingStudentId === student.id) editingStudentId = null;
      error = null;
      await reloadClassData(selectedClassId);
    } catch (e) {
      dialogError = errorMessage(e);
    }
  }

  // ---------- Einzelnoten-Dialog ----------

  /** Öffnet den Dialog für einen Schüler und lädt dessen Einzelnoten. */
  async function openGradesDialog(row: ClassOverviewRow) {
    gradesStudent = row;
    gradesOpen = true;
    individualGrades = [];
    gradesListError = null;
    formError = null;
    editingGradeId = null;
    editingGradeWeight = null;
    resetGradeForm();
    await loadIndividualGrades(row.student_id);
  }

  function resetGradeForm() {
    formSubjectId = null;
    formValue = "";
    formWeighting = 1;
    formGradeType = "muendlich";
    formDate = todayIso();
    formNote = "";
    gradePercent = null;
    scheduleGradePercent();
  }

  /**
   * Ruft die aufgelöste Prozentwirkung der Gewichtung im Formular debounced ab
   * (Backend-Command weight_percent; replaceWeight im Edit-Flow, damit die bisherige
   * Gewichtung ersetzt statt doppelt gezählt wird).
   */
  function scheduleGradePercent() {
    const classId = selectedClassId;
    const student = gradesStudent;
    const subjectId = formSubjectId;
    const w = formWeighting;
    clearTimeout(percentTimer);
    if (
      classId === null ||
      !student ||
      subjectId === null ||
      w === null ||
      !Number.isFinite(w) ||
      w <= 0
    ) {
      gradePercent = null;
      return;
    }
    percentTimer = setTimeout(() => {
      void (async () => {
        try {
          gradePercent = await weightPercent(classId, subjectId, w, student.student_id, editingGradeWeight);
        } catch {
          gradePercent = null;
        }
      })();
    }, 200);
  }

  async function loadIndividualGrades(studentId: number) {
    try {
      individualGrades = await listIndividualGrades(studentId);
      gradesListError = null;
      // Prozentwirkung je Zeile (pro Schüler/Fach, bestehende Gewichtung ersetzt sich selbst).
      const classId = selectedClassId;
      if (classId !== null) {
        const entries = await Promise.all(
          individualGrades.map(
            async (g) =>
              [
                g.id,
                await weightPercent(classId, g.subject_id, g.weighting, studentId, g.weighting).catch(
                  () => null,
                ),
              ] as const,
          ),
        );
        gradePercents = Object.fromEntries(entries);
      }
    } catch (e) {
      gradesListError = errorMessage(e);
    }
  }

  /** Lädt eine Einzelnote in das Formular zum nachträglichen Bearbeiten (Gewicht änderbar). */
  function startEditGrade(grade: IndividualGrade) {
    editingGradeId = grade.id;
    editingGradeWeight = grade.weighting;
    formSubjectId = grade.subject_id;
    formValue = String(grade.value).replace(".", ",");
    formWeighting = grade.weighting;
    formGradeType = grade.grade_type;
    formDate = grade.date;
    formNote = grade.note ?? "";
    formError = null;
    scheduleGradePercent();
  }

  function cancelEditGrade() {
    editingGradeId = null;
    editingGradeWeight = null;
    resetGradeForm();
  }

  /** Validiert das Formular lokal (wie im Backend) und legt die Einzelnote an bzw. speichert die Bearbeitung. */
  async function handleAddIndividualGrade(event: SubmitEvent) {
    event.preventDefault();
    const student = gradesStudent;
    const classId = selectedClassId;
    if (!student || classId === null) return;
    const subjectId = formSubjectId;
    if (subjectId === null) {
      formError = "Bitte ein Fach auswählen.";
      return;
    }
    const value = parseGradeInput(formValue);
    if (value === null) {
      formError = selectedScheme
        ? schemeValueError(selectedScheme)
        : "Notenwert ist ungültig.";
      return;
    }
    const weighting = formWeighting;
    if (weighting === null || !Number.isFinite(weighting) || weighting <= 0) {
      formError = "Gewichtung muss eine positive Zahl sein (größer als 0).";
      return;
    }
    if (!formDate) {
      formError = "Bitte ein Datum angeben.";
      return;
    }
    formSaving = true;
    formError = null;
    const payload = {
      classId,
      studentId: student.student_id,
      subjectId,
      value,
      weighting,
      gradeType: formGradeType,
      date: formDate,
      note: formNote.trim() || null,
    };
    try {
      if (editingGradeId !== null) {
        await updateIndividualGrade({ gradeId: editingGradeId, ...payload });
      } else {
        await addIndividualGrade(payload);
      }
      // Erfassungsfelder zurücksetzen (Fach/Typ bleiben für die nächste Erfassung stehen).
      editingGradeId = null;
      editingGradeWeight = null;
      formValue = "";
      formNote = "";
      formWeighting = 1;
      formDate = todayIso();
      await loadIndividualGrades(student.student_id);
      // Übersicht neu laden, damit der Schüler-Schnitt die neue Note enthält.
      await reloadClassData(classId);
      error = null;
    } catch (e) {
      formError = errorMessage(e);
    } finally {
      formSaving = false;
    }
  }

  async function handleDeleteIndividualGrade(grade: IndividualGrade) {
    const student = gradesStudent;
    if (!student) return;
    deletingGradeId = grade.id;
    gradesListError = null;
    try {
      await deleteIndividualGrade(grade.id);
      await loadIndividualGrades(student.student_id);
      if (selectedClassId !== null) await reloadClassData(selectedClassId);
      error = null;
    } catch (e) {
      gradesListError = errorMessage(e);
    } finally {
      deletingGradeId = null;
    }
  }

  /** Wert gemäß dem Notenschema der Klasse formatieren (Noten: 1 Nachkommastelle, Punkte: ganz/2 Stellen); „–“ wenn keine vorliegt. */
  function formatGrade(value: number | null): string {
    return formatSchemeValue(selectedScheme?.kind ?? "grade", value);
  }

  /**
   * Farbklasse für einen Notenwert/Schnitt gemäß dem Schema der Klasse (grün = gut bis rot =
   * schlecht). null = keine Färbung (fehlende Note oder Toggle in den Einstellungen aus).
   */
  function gradeColorClass(value: number | null): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorClass(value, selectedScheme);
  }

  /** Prozent als ganze Zahl mit Leerzeichen („43 %“); „–“ wenn nicht berechenbar. */
  function formatPercent(value: number | null): string {
    if (value === null) return "–";
    return `${Math.round(value)} %`;
  }
</script>

<svelte:head>
  <title>ClassMate — Klassen</title>
</svelte:head>

{#if error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error}
  </p>
{/if}

<div class="grid items-start gap-4 lg:grid-cols-[16rem_minmax(0,1fr)]">
  <section class="rounded-md border bg-background" aria-label="Klassenliste">
    <div class="flex items-center gap-1 border-b px-3 py-2">
      <h2 class="mr-auto text-sm font-semibold">Klassen</h2>
      <div class="flex items-center gap-0.5 rounded-md border p-0.5" role="tablist" aria-label="Klassenansicht">
        <button
          type="button"
          role="tab"
          aria-selected={classTab === "active"}
          class={cn(
            "rounded-sm px-2 py-0.5 text-xs",
            classTab === "active" ? "bg-muted font-medium" : "text-muted-foreground hover:bg-muted/50",
          )}
          onclick={() => (classTab = "active")}
        >
          Aktiv ({activeClasses.length})
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={classTab === "archive"}
          class={cn(
            "rounded-sm px-2 py-0.5 text-xs",
            classTab === "archive" ? "bg-muted font-medium" : "text-muted-foreground hover:bg-muted/50",
          )}
          onclick={() => (classTab = "archive")}
        >
          Archiv ({archivedClasses.length})
        </button>
      </div>
    </div>
    <div class="flex flex-col gap-2 p-3">
      {#if classTab === "active"}
        <form class="flex flex-col gap-1" onsubmit={handleAddClass}>
          <div class="flex items-center gap-1">
            <Input
              bind:value={newClassName}
              placeholder="z. B. 10a"
              aria-label="Name der neuen Klasse"
              class="h-8"
            />
            <Button type="submit" size="icon-sm" aria-label="Klasse anlegen" title="Klasse anlegen">
              <PlusIcon />
            </Button>
          </div>
          <Select.Root
            type="single"
            items={schemes.map((s) => ({ value: String(s.id), label: s.name }))}
            value={idToValue(newClassSchemeId)}
            onValueChange={(value) => {
              newClassSchemeId = valueToId(value);
            }}
          >
            <Select.Trigger size="sm" class="w-full" aria-label="Notenschema der neuen Klasse">
              <Select.Value placeholder="Notenschema wählen…" />
            </Select.Trigger>
            <Select.Content>
              {#each schemes as scheme (scheme.id)}
                <Select.Item value={String(scheme.id)} label={scheme.name}>{scheme.name}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </form>
        {#if classError}
          <p role="alert" class="text-xs text-destructive">{classError}</p>
        {/if}
        {#if activeClasses.length > 0}
          <ul class="flex flex-col gap-0.5">
            {#each activeClasses as cls (cls.id)}
              <li class="flex items-center gap-1">
                <button
                  type="button"
                  class={cn(
                    "flex-1 truncate rounded-md px-2 py-1.5 text-left text-sm hover:bg-muted",
                    selectedClassId === cls.id && "bg-muted font-medium",
                  )}
                  aria-current={selectedClassId === cls.id ? "true" : undefined}
                  onclick={() => selectClass(cls.id)}
                >
                  {cls.name}
                </button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onclick={() => openClassMenu(cls)}
                  aria-label={`Klasse ${cls.name} archivieren oder hochstufen`}
                  title={`Klasse ${cls.name} archivieren oder hochstufen`}
                >
                  <ArchiveIcon />
                </Button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onclick={() => openEditClass(cls)}
                  aria-label={`Klasse ${cls.name} bearbeiten`}
                  title={`Klasse ${cls.name} bearbeiten`}
                >
                  <PencilIcon />
                </Button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onclick={() => {
                    classToDelete = cls;
                    dialogError = null;
                  }}
                  aria-label={`Klasse ${cls.name} löschen`}
                  title={`Klasse ${cls.name} löschen`}
                >
                  <Trash2Icon />
                </Button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="text-sm text-muted-foreground">Noch keine aktiven Klassen angelegt.</p>
        {/if}
      {:else}
        {#if archivedClasses.length > 0}
          <ul class="flex flex-col gap-0.5">
            {#each archivedClasses as cls (cls.id)}
              {@const stat = archiveStats[cls.id]}
              <li class="flex items-center gap-1">
                <button
                  type="button"
                  class={cn(
                    "flex-1 truncate rounded-md px-2 py-1.5 text-left text-sm hover:bg-muted",
                    selectedClassId === cls.id && "bg-muted font-medium",
                  )}
                  aria-current={selectedClassId === cls.id ? "true" : undefined}
                  onclick={() => selectClass(cls.id)}
                  title="Archivierte Klasse ansehen"
                >
                  <span class="truncate">{cls.name}</span>
                  {#if stat}
                    <span class="block truncate text-xs text-muted-foreground">
                      {stat.students} Schüler · {stat.exams}
                      {stat.exams === 1 ? "Leistung" : "Leistungen"} · Schnitt {formatGrade(stat.average)}
                    </span>
                  {/if}
                </button>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  onclick={() => openRestore(cls)}
                  aria-label={`Klasse ${cls.name} wiederherstellen`}
                  title={`Klasse ${cls.name} wiederherstellen (aktiv)`}
                >
                  <ArchiveRestoreIcon />
                </Button>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="text-sm text-muted-foreground">
            Keine archivierten Klassen. Archivierte Klassen verschwinden aus allen Standard-Ansichten
            und sind hier voll einsehbar.
          </p>
        {/if}
      {/if}
    </div>
  </section>

  {#if selectedClass}
    <section class="overflow-hidden rounded-md border bg-background" aria-label={`Klasse ${selectedClass.name}`}>
      <div class="flex flex-wrap items-center gap-1 border-b px-3 py-2">
        <h2 class="mr-auto text-sm font-semibold">{selectedClass.name}</h2>
        {#if selectedIsArchived}
          <span
            class="rounded-md border border-amber-500/50 bg-amber-500/10 px-1.5 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-400"
            title="Diese Klasse ist archiviert: Sie erscheint nicht in den Standard-Ansichten (Dashboard, Dropdowns), ist hier aber voll einsehbar und bearbeitbar."
          >
            Archiviert
          </span>
        {/if}
        {#if selectedScheme}
          <span
            class="rounded-md border px-1.5 py-0.5 text-xs text-muted-foreground"
            title={`Notenschema: ${schemeScaleLabel(selectedScheme)}`}
          >
            {selectedScheme.name}
          </span>
        {/if}
        {#each viewTabs as tab (tab.id)}
          <Button
            variant={view === tab.id ? "secondary" : "ghost"}
            size="sm"
            aria-pressed={view === tab.id}
            onclick={() => (view = tab.id)}
          >
            {tab.label}
          </Button>
        {/each}
      </div>

      {#if view === "students"}
        <div class="flex flex-col gap-3 p-3">
          <form class="flex flex-wrap items-center gap-2" onsubmit={handleAddStudent}>
            <Input
              bind:ref={firstNameInput}
              bind:value={newStudentFirstName}
              placeholder="Vorname"
              aria-label="Vorname"
              required
              class="h-8 w-40"
            />
            <Input
              bind:value={newStudentLastName}
              placeholder="Nachname"
              aria-label="Nachname"
              required
              class="h-8 w-40"
            />
            <Button type="submit" size="sm" disabled={selectedClassId === null}>
              <PlusIcon /> Schüler anlegen
            </Button>
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={selectedClassId === null}
              onclick={openBulkDialog}
            >
              <ListPlusIcon /> Liste einfügen
            </Button>
          </form>
          {#if studentError}
            <p role="alert" class="text-xs text-destructive">{studentError}</p>
          {/if}
          {#if students.length > 0}
            <Table>
              <TableHeader>
                <TableRow class="hover:bg-transparent">
                  <TableHead class="h-8 px-2 text-xs">Name</TableHead>
                  <TableHead class="h-8 px-2 text-right text-xs">Aktionen</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {#each students as student (student.id)}
                  <TableRow>
                    {#if editingStudentId === student.id}
                      <TableCell class="px-2 py-1">
                        <div class="flex items-center gap-1">
                          <Input
                            bind:value={editFirstName}
                            aria-label="Vorname"
                            class="h-7 w-32"
                          />
                          <Input
                            bind:value={editLastName}
                            aria-label="Nachname"
                            class="h-7 w-32"
                          />
                        </div>
                      </TableCell>
                      <TableCell class="px-2 py-1 text-right">
                        <Button
                          variant="ghost"
                          size="icon-sm"
                          onclick={() => void handleSaveStudent(student)}
                          aria-label={`${student.first_name} ${student.last_name} speichern`}
                          title="Speichern"
                        >
                          <CheckIcon />
                        </Button>
                        <Button
                          variant="ghost"
                          size="icon-sm"
                          onclick={cancelEditStudent}
                          aria-label="Bearbeiten abbrechen"
                          title="Abbrechen"
                        >
                          <XIcon />
                        </Button>
                      </TableCell>
                    {:else}
                      <TableCell class="px-2 py-1 whitespace-nowrap">
                        {student.last_name}, {student.first_name}
                      </TableCell>
                      <TableCell class="px-2 py-1 text-right whitespace-nowrap">
                        <Button
                          variant="ghost"
                          size="icon-sm"
                          href={`/classes/${selectedClassId}/students/${student.id}/score`}
                          aria-label={`Score-Seite von ${student.first_name} ${student.last_name} öffnen`}
                          title="Score ansehen (Gesamtübersicht aller Noten)"
                        >
                          <ChartColumnIcon />
                        </Button>
                        <Button
                          variant="ghost"
                          size="icon-sm"
                          onclick={() => startEditStudent(student)}
                          aria-label={`${student.first_name} ${student.last_name} umbenennen`}
                          title="Umbenennen"
                        >
                          <PencilIcon />
                        </Button>
                        <Button
                          variant="ghost"
                          size="icon-sm"
                          onclick={() => {
                            studentToDelete = student;
                            dialogError = null;
                          }}
                          aria-label={`${student.first_name} ${student.last_name} löschen`}
                          title="Löschen"
                        >
                          <Trash2Icon />
                        </Button>
                      </TableCell>
                    {/if}
                  </TableRow>
                {/each}
              </TableBody>
            </Table>
          {:else}
            <p class="text-sm text-muted-foreground">Noch keine Schüler in dieser Klasse.</p>
          {/if}
        </div>
      {:else}
        {#if overview}
          {#if overview.columns.length === 0}
            <p class="p-3 text-sm text-muted-foreground">
              Keine Leistungen für diese Klasse angelegt.
            </p>
          {:else if overview.rows.length === 0}
            <p class="p-3 text-sm text-muted-foreground">Keine Schüler in dieser Klasse.</p>
          {:else}
            <div class="flex flex-col gap-3 p-3">
              <div class="grid grid-cols-2 gap-3 lg:grid-cols-4">
                <Card.Root size="sm">
                  <Card.Content class="gap-1">
                    <p class="text-2xl font-semibold leading-none tabular-nums">{studentCount}</p>
                    <Card.Description class="text-xs">Schüler in der Klasse</Card.Description>
                  </Card.Content>
                </Card.Root>
                <Popover.Root bind:open={examsPopoverOpen}>
                  <Popover.Trigger
                    class="relative cursor-pointer transition-colors hover:bg-muted/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                    aria-label="Leistungen der Klasse auswählen"
                  >
                    {#snippet child({ props })}
                      <Card.Root size="sm" {...props}>
                        <Card.Content class="gap-1">
                          <p class="text-2xl font-semibold leading-none tabular-nums">{examCount}</p>
                          <Card.Description class="text-xs">Leistungen</Card.Description>
                          <ChevronDownIcon
                            class="absolute top-2 right-2 size-3.5 text-muted-foreground"
                          />
                        </Card.Content>
                      </Card.Root>
                    {/snippet}
                  </Popover.Trigger>
                  <Popover.Content side="bottom" align="start" class="w-72 min-w-64 gap-0 p-1">
                    <p class="px-2 pt-1.5 pb-1 text-xs font-medium text-muted-foreground">
                      Leistungen
                    </p>
                    <ul class="flex max-h-72 flex-col overflow-y-auto">
                      {#each examColumnsDesc as col (col.exam_id)}
                        <li>
                          <button
                            type="button"
                            class="flex w-full items-baseline gap-2 rounded-sm px-2 py-1.5 text-left hover:bg-muted focus-visible:bg-muted focus-visible:outline-none"
                            onclick={() => void openExamDetail(col)}
                          >
                            <span class="text-sm font-medium whitespace-nowrap">{col.kind}</span>
                            <span class="truncate text-xs text-muted-foreground">
                              {col.subject_name} · {col.date}
                            </span>
                          </button>
                        </li>
                      {/each}
                    </ul>
                  </Popover.Content>
                </Popover.Root>
                <Card.Root size="sm">
                  <Card.Content class="gap-1">
                    <p
                      class={cn(
                        "-mx-1 rounded-md px-1 text-2xl font-semibold leading-none tabular-nums",
                        gradeColorClass(classAverage),
                      )}
                    >
                      {formatGrade(classAverage)}
                    </p>
                    <Card.Description class="text-xs">Klassenschnitt (gewichtet, KA + Einzelnoten)</Card.Description>
                  </Card.Content>
                </Card.Root>
                <Card.Root size="sm">
                  <Card.Content class="gap-1">
                    <p class="text-2xl font-semibold leading-none tabular-nums">{formatPercent(completeness)}</p>
                    <Card.Description class="text-xs">Vollständigkeit</Card.Description>
                    <p class="text-xs text-muted-foreground tabular-nums">{filledCells} / {totalCells}</p>
                  </Card.Content>
                </Card.Root>
              </div>

              <div class="flex flex-wrap items-center gap-3">
                <Input
                  bind:value={overviewQuery}
                  placeholder="Schüler suchen …"
                  aria-label="Schüler nach Vor- oder Nachname filtern"
                  class="h-8 w-56"
                />
                <div class="flex items-center gap-2">
                  <Switch id="only-missing" bind:checked={onlyMissing} size="sm" />
                  <Label for="only-missing" class="text-sm font-normal text-muted-foreground">
                    Nur Schüler mit fehlenden Noten
                  </Label>
                </div>
              </div>

              {#if visibleRows.length > 0}
                <div class="rounded-md border [&>[data-slot=table-container]]:max-h-[65vh] [&>[data-slot=table-container]]:overflow-y-auto">
                  <Table>
                    <TableHeader>
                      <TableRow class="hover:bg-transparent">
                        <TableHead
                          class="sticky top-0 z-10 h-auto w-56 bg-muted/50 px-3 py-1.5 font-medium"
                          aria-sort={activeSort.key === "name"
                            ? activeSort.dir === "asc"
                              ? "ascending"
                              : "descending"
                            : "none"}
                        >
                          <button
                            type="button"
                            class="inline-flex cursor-pointer items-center gap-1"
                            onclick={() => toggleSort("name")}
                          >
                            Schüler
                            {#if activeSort.key === "name"}
                              {#if activeSort.dir === "asc"}
                                <ArrowUpIcon class="size-3.5" />
                              {:else}
                                <ArrowDownIcon class="size-3.5" />
                              {/if}
                            {/if}
                          </button>
                        </TableHead>
                        {#each overview.columns as col (col.exam_id)}
                          <TableHead
                            class="sticky top-0 z-10 h-auto bg-muted/50 px-3 py-1.5 text-center font-medium whitespace-nowrap"
                          >
                            {col.subject_name} · {col.kind} · {col.date} ·
                            <span class="tabular-nums">{formatWeightingWithPercent(col.weighting, col.weight_percent)}</span>
                            <WeightingInfo />
                          </TableHead>
                        {/each}
                        <TableHead
                          class="sticky top-0 z-10 h-auto bg-muted/50 px-3 py-1.5 text-center font-medium"
                          aria-sort={activeSort.key === "average"
                            ? activeSort.dir === "asc"
                              ? "ascending"
                              : "descending"
                            : "none"}
                        >
                          <button
                            type="button"
                            class="inline-flex cursor-pointer items-center gap-1"
                            onclick={() => toggleSort("average")}
                            title="Gewichteter Schnitt über alle Noten des Schülers (Klassenarbeiten und Einzelnoten zusammen)"
                          >
                            Schnitt (KA + Einzelnoten)
                            {#if activeSort.key === "average"}
                              {#if activeSort.dir === "asc"}
                                <ArrowUpIcon class="size-3.5" />
                              {:else}
                                <ArrowDownIcon class="size-3.5" />
                              {/if}
                            {/if}
                          </button>
                        </TableHead>
                        <TableHead
                          class="sticky top-0 z-10 h-auto bg-muted/50 px-3 py-1.5 text-center font-medium"
                          aria-sort={activeSort.key === "missing"
                            ? activeSort.dir === "asc"
                              ? "ascending"
                              : "descending"
                            : "none"}
                        >
                          <button
                            type="button"
                            class="inline-flex cursor-pointer items-center gap-1"
                            onclick={() => toggleSort("missing")}
                          >
                            Fehlend
                            {#if activeSort.key === "missing"}
                              {#if activeSort.dir === "asc"}
                                <ArrowUpIcon class="size-3.5" />
                              {:else}
                                <ArrowDownIcon class="size-3.5" />
                              {/if}
                            {/if}
                          </button>
                        </TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {#each visibleRows as row (row.student_id)}
                        <TableRow class="hover:bg-muted">
                          <TableCell class="w-56 max-w-56 px-3 py-1.5">
                            <div class="flex items-center gap-0.5">
                              <button
                                type="button"
                                class="min-w-0 flex-1 truncate rounded-sm text-left underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                                onclick={() => void openGradesDialog(row)}
                                title={`${row.first_name} ${row.last_name}: Einzelnoten erfassen`}
                              >
                                {row.last_name}, {row.first_name}
                              </button>
                              <Button
                                variant="ghost"
                                size="icon-sm"
                                href={`/classes/${selectedClassId}/students/${row.student_id}/score`}
                                aria-label={`Score-Seite von ${row.first_name} ${row.last_name} öffnen`}
                                title="Score ansehen (Gesamtübersicht aller Noten)"
                              >
                                <ChartColumnIcon />
                              </Button>
                            </div>
                          </TableCell>
                          {#each row.values as value, i (i)}
                            <TableCell
                              class={cn(
                                "px-3 py-1.5 text-center tabular-nums",
                                value === null && "text-muted-foreground",
                                gradeColorClass(value),
                              )}
                            >
                              {formatGrade(value)}
                            </TableCell>
                          {/each}
                          <TableCell
                            class={cn(
                              "px-3 py-1.5 text-center tabular-nums",
                              row.average === null && "text-muted-foreground",
                              gradeColorClass(row.average),
                            )}
                          >
                            {formatGrade(row.average)}
                          </TableCell>
                          <TableCell class="px-3 py-1.5 text-center tabular-nums">
                            {row.missing}
                          </TableCell>
                        </TableRow>
                      {/each}
                    </TableBody>
                  </Table>
                </div>
              {:else}
                <p
                  class="rounded-md border border-dashed px-3 py-6 text-center text-sm text-muted-foreground"
                >
                  Keine Schüler passen zu den aktuellen Filtern.
                </p>
              {/if}
            </div>
          {/if}
        {:else}
          <p class="p-3 text-sm text-muted-foreground">Übersicht wird geladen …</p>
        {/if}
      {/if}
    </section>
  {:else}
    <section class="rounded-md border border-dashed bg-background px-3 py-6 text-center text-sm text-muted-foreground">
      Klasse anlegen oder auswählen, um Schüler und die Übersicht zu bearbeiten.
    </section>
  {/if}
</div>

{#if classToEdit}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label="Klasse bearbeiten"
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{classToEdit.name}“ bearbeiten</h2>
      <form class="mt-3 flex flex-col gap-3" onsubmit={handleUpdateClass}>
        <div class="flex flex-col gap-1.5">
          <Label for="edit-class-name" class="text-xs text-muted-foreground">Klassenname</Label>
          <Input id="edit-class-name" bind:value={editClassName} aria-label="Klassenname" class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="edit-class-scheme" class="text-xs text-muted-foreground">Notenschema</Label>
          <Select.Root
            type="single"
            items={schemes.map((s) => ({ value: String(s.id), label: s.name }))}
            value={idToValue(editClassSchemeId)}
            onValueChange={(value) => {
              editClassSchemeId = valueToId(value);
              void checkSchemeImpact();
            }}
          >
            <Select.Trigger id="edit-class-scheme" size="sm" class="w-full" aria-label="Notenschema der Klasse">
              <Select.Value placeholder="Notenschema wählen…" />
            </Select.Trigger>
            <Select.Content>
              {#each schemes as scheme (scheme.id)}
                <Select.Item value={String(scheme.id)} label={scheme.name}>{scheme.name}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        {#if editSchemeImpact && editSchemeImpact.out_of_range > 0}
          <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-2 py-1.5 text-xs text-destructive">
            Achtung: {editSchemeImpact.out_of_range} von {editSchemeImpact.total_grades} bestehenden Noten
            liegen außerhalb des Wertebereichs des neuen Schemas. Der Wechsel ist möglich, die betroffenen
            Noten bleiben gespeichert, sind aber ggf. nicht mehr gültig.
          </p>
        {/if}
        {#if editClassError}
          <p role="alert" class="text-xs text-destructive">{editClassError}</p>
        {/if}
        <div class="flex justify-end gap-2">
          <Button type="button" variant="outline" size="sm" onclick={() => (classToEdit = null)}>Abbrechen</Button>
          <Button type="submit" size="sm">Speichern</Button>
        </div>
      </form>
    </div>
  </div>
{/if}

{#if classToDelete}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label="Klasse löschen bestätigen"
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{classToDelete.name}“ löschen?</h2>
      <p class="mt-1 text-sm text-muted-foreground">
        Alle Schüler, Leistungen und Noten dieser Klasse werden mitgelöscht.
      </p>
      {#if dialogError}
        <p role="alert" class="mt-2 text-xs text-destructive">{dialogError}</p>
      {/if}
      <div class="mt-4 flex justify-end gap-2">
        <Button variant="outline" size="sm" onclick={() => (classToDelete = null)}>Abbrechen</Button>
        <Button variant="destructive" size="sm" onclick={() => void handleDeleteClass()}>
          Löschen
        </Button>
      </div>
    </div>
  </div>
{/if}

{#if classMenu}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label={`Klasse ${classMenu.name} archivieren oder hochstufen`}
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{classMenu.name}“</h2>
      <p class="mt-1 text-sm text-muted-foreground">
        Archivieren oder ins nächste Schuljahr hochstufen?
      </p>
      {#if archiveError}
        <p role="alert" class="mt-2 text-xs text-destructive">{archiveError}</p>
      {/if}
      <div class="mt-4 flex flex-col gap-2">
        <Button
          type="button"
          variant="outline"
          size="sm"
          class="justify-start"
          onclick={() => {
            const cls = classMenu;
            classMenu = null;
            if (cls) openArchiveConfirm(cls);
          }}
        >
          <ArchiveIcon /> Archivieren…
        </Button>
        <Button
          type="button"
          variant="outline"
          size="sm"
          class="justify-start"
          onclick={() => {
            const cls = classMenu;
            classMenu = null;
            if (cls) openPromote(cls);
          }}
        >
          <GraduationCapIcon /> Hochstufen…
        </Button>
        <Button type="button" variant="ghost" size="sm" onclick={() => (classMenu = null)}>Abbrechen</Button>
      </div>
    </div>
  </div>
{/if}

{#if archiveTarget}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label={`Klasse ${archiveTarget.name} archivieren bestätigen`}
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{archiveTarget.name}“ archivieren?</h2>
      <div class="mt-1 text-sm text-muted-foreground">
        <p>Folgen:</p>
        <ul class="mt-1 list-disc pl-5">
          <li>Die Klasse verschwindet aus allen Standard-Ansichten (Dashboard, Klassenliste, Dropdowns).</li>
          <li>Im Archiv-Bereich bleibt sie mit allen Schülern, Leistungen und Noten voll einsehbar.</li>
          <li>Die Daten bleiben unverändert erhalten und können weiterhin bearbeitet werden.</li>
        </ul>
      </div>
      {#if archiveError}
        <p role="alert" class="mt-2 text-xs text-destructive">{archiveError}</p>
      {/if}
      <div class="mt-4 flex justify-end gap-2">
        <Button variant="outline" size="sm" onclick={() => (archiveTarget = null)}>Abbrechen</Button>
        <Button size="sm" onclick={() => void handleArchive()}>Archivieren</Button>
      </div>
    </div>
  </div>
{/if}

{#if promoteTarget}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label={`Klasse ${promoteTarget.name} hochstufen`}
  >
    <div class="w-full max-w-md rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{promoteTarget.name}“ hochstufen</h2>
      <form class="mt-3 flex flex-col gap-3" onsubmit={handlePromote}>
        <div class="flex flex-col gap-1.5">
          <Label for="promote-name" class="text-xs text-muted-foreground">
            Name der neuen Klasse (muss sich von „{promoteTarget.name}“ unterscheiden)
          </Label>
          <Input
            id="promote-name"
            bind:value={promoteName}
            aria-label="Name der neuen Klasse"
            class="h-8"
          />
        </div>
        <div class="rounded-md border bg-muted/40 px-2.5 py-2 text-xs text-muted-foreground">
          <p class="font-medium text-foreground">Konsequenzen:</p>
          <ul class="mt-1 list-disc pl-4">
            <li>Alle Schüler werden als <strong>neue Datensätze</strong> in die neue Klasse übernommen.</li>
            <li>Noten und Leistungen bleiben vollständig an der alten Klasse — die neue Klasse startet <strong>ohne Bewertungen</strong>.</li>
            <li>Das Notenschema wird übernommen.</li>
            <li>Die alte Klasse „{promoteTarget.name}“ wird <strong>archiviert</strong> (nur noch im Archiv sichtbar).</li>
          </ul>
        </div>
        {#if promoteError}
          <p role="alert" class="text-xs text-destructive">{promoteError}</p>
        {/if}
        <div class="flex justify-end gap-2">
          <Button type="button" variant="outline" size="sm" onclick={() => (promoteTarget = null)}>
            Abbrechen
          </Button>
          <Button type="submit" size="sm" disabled={promoteSaving}>
            {promoteSaving ? "Wird hochgestuft …" : "Hochstufen"}
          </Button>
        </div>
      </form>
    </div>
  </div>
{/if}

{#if restoreTarget}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label={`Klasse ${restoreTarget.name} wiederherstellen bestätigen`}
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Klasse „{restoreTarget.name}“ wiederherstellen?</h2>
      <p class="mt-1 text-sm text-muted-foreground">
        Die Klasse wird wieder in allen Standard-Ansichten (Dashboard, Klassenliste, Dropdowns)
        angezeigt. Alle Daten bleiben erhalten.
      </p>
      {#if restoreError}
        <p role="alert" class="mt-2 text-xs text-destructive">{restoreError}</p>
      {/if}
      <div class="mt-4 flex justify-end gap-2">
        <Button variant="outline" size="sm" onclick={() => (restoreTarget = null)}>Abbrechen</Button>
        <Button size="sm" disabled={restoreSaving} onclick={() => void handleRestore()}>
          {restoreSaving ? "Wird wiederhergestellt …" : "Wiederherstellen"}
        </Button>
      </div>
    </div>
  </div>
{/if}

{#if studentToDelete}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label="Schüler löschen bestätigen"
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Schüler löschen?</h2>
      <p class="mt-1 text-sm text-muted-foreground">
        {studentToDelete.first_name} {studentToDelete.last_name} wird entfernt.
        Alle Noten dieses Schülers werden mitgelöscht.
      </p>
      {#if dialogError}
        <p role="alert" class="mt-2 text-xs text-destructive">{dialogError}</p>
      {/if}
      <div class="mt-4 flex justify-end gap-2">
        <Button variant="outline" size="sm" onclick={() => (studentToDelete = null)}>Abbrechen</Button>
        <Button variant="destructive" size="sm" onclick={() => void handleDeleteStudent()}>
          Löschen
        </Button>
      </div>
    </div>
  </div>
{/if}

<Dialog.Root bind:open={bulkOpen}>
  <Dialog.Content class="sm:max-w-xl">
    <Dialog.Header>
      <Dialog.Title>Schülerliste einfügen</Dialog.Title>
      <Dialog.Description>
        Pro Zeile ein Schüler: Vorname, dann Leerzeichen, dann Nachname (z.&nbsp;B. „tim cook“).
        Leerzeilen werden ignoriert; fehlerhafte Zeilen werden markiert und nicht übernommen.
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleBulkImport}>
      <div class="flex flex-col gap-1.5">
        <Label for="bulk-separator" class="text-xs text-muted-foreground">Trennzeichen</Label>
        <Select.Root
          type="single"
          items={separatorOptions}
          bind:value={bulkSeparator}
        >
          <Select.Trigger id="bulk-separator" size="sm" class="w-40">
            <Select.Value />
          </Select.Trigger>
          <Select.Content>
            {#each separatorOptions as option (option.value)}
              <Select.Item value={option.value} label={option.label}>{option.label}</Select.Item>
            {/each}
          </Select.Content>
        </Select.Root>
      </div>
      <div class="flex flex-col gap-1.5">
        <Label for="bulk-text" class="text-xs text-muted-foreground">Schülerliste</Label>
        <Textarea
          id="bulk-text"
          bind:value={bulkText}
          rows={8}
          placeholder={"tim cook\nsundar pijay\napple nerd\nangela merkel"}
          aria-label="Schülerliste"
          class="max-h-56"
        />
      </div>
      {#if parsedStudents.length > 0}
        <div class="flex flex-col gap-1.5">
          <p class="text-xs text-muted-foreground">
            {validStudents.length}
            {validStudents.length === 1 ? "Schüler wird" : "Schüler werden"} angelegt{#if invalidCount > 0}
              , {invalidCount}
              {invalidCount === 1 ? "fehlerhafte Zeile wird" : "fehlerhafte Zeilen werden"} übersprungen
            {/if}.
          </p>
          <div class="max-h-48 overflow-y-auto rounded-md border">
            <Table>
              <TableHeader>
                <TableRow class="hover:bg-transparent">
                  <TableHead class="h-8 px-2 text-xs">Vorname</TableHead>
                  <TableHead class="h-8 px-2 text-xs">Nachname</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {#each parsedStudents as student, i (i)}
                  <TableRow class={!student.valid ? "text-destructive" : undefined}>
                    <TableCell class="px-2 py-1 text-sm">
                      {student.valid ? student.firstName : student.line}
                    </TableCell>
                    <TableCell class="px-2 py-1 text-sm">
                      {student.valid ? student.lastName : "— fehlerhaft, kein Name trennbar"}
                    </TableCell>
                  </TableRow>
                {/each}
              </TableBody>
            </Table>
          </div>
        </div>
      {/if}
      {#if bulkError}
        <p role="alert" class="text-xs text-destructive">{bulkError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (bulkOpen = false)}>Abbrechen</Button>
        <Button type="submit" disabled={validStudents.length === 0 || bulkImporting}>
          {bulkImporting ? "Wird angelegt …" : "Übernehmen"}
        </Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={gradesOpen} onOpenChange={(open) => { if (!open) gradesStudent = null; }}>
  <Dialog.Content class="max-h-[85vh] overflow-y-auto sm:max-w-[42rem]">
    <Dialog.Header>
      <Dialog.Title>
        Einzelnoten{gradesStudent ? ` — ${gradesStudent.first_name} ${gradesStudent.last_name}` : ""}
      </Dialog.Title>
      <Dialog.Description>
        Klasse {selectedClass?.name ?? "—"} · Noten ohne Klassenarbeitsbezug (z.&nbsp;B. mündliche
        Noten). Sie fließen mit ihrer Gewichtung in den Schüler-Schnitt ein.
        {#if selectedScheme}
          Schema „{selectedScheme.name}“: {schemeScaleLabel(selectedScheme)}.
        {/if}
      </Dialog.Description>
      {#if gradesStudent && selectedClassId !== null}
        <a
          href={`/classes/${selectedClassId}/students/${gradesStudent.student_id}/score`}
          class="inline-flex items-center gap-1 text-sm text-primary underline-offset-2 hover:underline"
        >
          <ChartColumnIcon class="size-4" />
          Score ansehen — Gesamtübersicht aller Noten je Fach
        </a>
      {/if}
    </Dialog.Header>
    {#if gradesStudent}
      <form class="flex flex-col gap-3" onsubmit={handleAddIndividualGrade}>
        <div class="grid grid-cols-2 gap-3">
          <div class="flex flex-col gap-1.5">
            <Label for="grade-subject" class="text-xs text-muted-foreground">Fach</Label>
            <Select.Root
              type="single"
              items={subjects.map((s) => ({ value: String(s.id), label: s.name }))}
              value={idToValue(formSubjectId)}
              onValueChange={(value) => {
                formSubjectId = valueToId(value);
                scheduleGradePercent();
              }}
            >
              <Select.Trigger id="grade-subject" size="sm" class="w-full">
                <Select.Value placeholder="Fach wählen…" />
              </Select.Trigger>
              <Select.Content>
                {#each subjects as subject (subject.id)}
                  <Select.Item value={String(subject.id)} label={subject.name}>{subject.name}</Select.Item>
                {/each}
              </Select.Content>
            </Select.Root>
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="grade-type" class="text-xs text-muted-foreground">Notentyp</Label>
            <Select.Root
              type="single"
              items={gradeTypeOptions}
              bind:value={formGradeType}
            >
              <Select.Trigger id="grade-type" size="sm" class="w-full">
                <Select.Value />
              </Select.Trigger>
              <Select.Content>
                {#each gradeTypeOptions as option (option.value)}
                  <Select.Item value={option.value} label={option.label}>{option.label}</Select.Item>
                {/each}
              </Select.Content>
            </Select.Root>
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="grade-value" class="text-xs text-muted-foreground">Note</Label>
            <Input
              id="grade-value"
              type="text"
              inputmode="decimal"
              placeholder={selectedScheme ? `z. B. ${selectedScheme.kind === "points" ? "12" : "2,5"}` : "z. B. 2,5"}
              aria-label={selectedScheme ? `Notenwert (${schemeScaleLabel(selectedScheme)})` : "Notenwert"}
              bind:value={formValue}
              class="h-8"
            />
          </div>
          <div class="flex flex-col gap-1.5">
            <div class="flex items-center gap-1">
              <Label for="grade-weighting" class="text-xs text-muted-foreground">Gewichtung</Label>
              <WeightingInfo />
            </div>
            <div class="flex items-center gap-1.5">
              <Input
                id="grade-weighting"
                type="number"
                step="any"
                min="0"
                aria-label="Gewichtung"
                bind:value={formWeighting}
                oninput={scheduleGradePercent}
                class="h-8"
              />
              {#if gradePercent !== null}
                <span class="text-xs text-muted-foreground tabular-nums whitespace-nowrap">
                  ({Math.round(gradePercent * 100)} %)
                </span>
              {/if}
            </div>
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="grade-date" class="text-xs text-muted-foreground">Datum</Label>
            <Input id="grade-date" type="date" bind:value={formDate} required class="h-8" />
          </div>
          <div class="flex flex-col gap-1.5">
            <Label for="grade-note" class="text-xs text-muted-foreground">Notiz</Label>
            <Input
              id="grade-note"
              bind:value={formNote}
              placeholder="optional"
              aria-label="Notiz"
              class="h-8"
            />
          </div>
        </div>
        {#if formError}
          <p role="alert" class="text-xs text-destructive">{formError}</p>
        {/if}
        <Dialog.Footer>
          {#if editingGradeId !== null}
            <Button type="button" variant="outline" onclick={cancelEditGrade}>Abbrechen</Button>
          {/if}
          <Button type="submit" disabled={formSaving}>
            {formSaving ? "Wird gespeichert …" : editingGradeId !== null ? "Speichern" : "Note anlegen"}
          </Button>
        </Dialog.Footer>
      </form>

      <div class="flex flex-col gap-2 border-t pt-3">
        <h3 class="text-sm font-semibold">Einzelnoten des Schülers</h3>
        {#if gradesListError}
          <p role="alert" class="text-xs text-destructive">{gradesListError}</p>
        {/if}
        {#if individualGrades.length > 0}
          <div class="max-h-64 overflow-y-auto rounded-md border">
            <Table>
              <TableHeader>
                <TableRow class="hover:bg-transparent">
                  <TableHead class="h-8 px-2 text-xs">Datum</TableHead>
                  <TableHead class="h-8 px-2 text-xs">Fach</TableHead>
                  <TableHead class="h-8 px-2 text-xs">Typ</TableHead>
                  <TableHead class="h-8 px-2 text-right text-xs">Note</TableHead>
                  <TableHead class="h-8 px-2 text-right text-xs">
                    <span class="inline-flex items-center justify-end gap-1">
                      Gewichtung <WeightingInfo />
                    </span>
                  </TableHead>
                  <TableHead class="h-8 px-2 text-right text-xs">Aktionen</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {#each individualGrades as grade (grade.id)}
                  <TableRow title={grade.note ?? undefined}>
                    <TableCell class="px-2 py-1 text-sm whitespace-nowrap">{formatDate(grade.date)}</TableCell>
                    <TableCell class="px-2 py-1 text-sm">
                      {grade.subject_name}
                      {#if grade.note}
                        <span class="block truncate text-xs text-muted-foreground">{grade.note}</span>
                      {/if}
                    </TableCell>
                    <TableCell class="px-2 py-1 text-sm whitespace-nowrap">{gradeTypeLabel(grade.grade_type)}</TableCell>
                    <TableCell
                      class={cn("px-2 py-1 text-right text-sm tabular-nums", gradeColorClass(grade.value))}
                    >
                      {formatGrade(grade.value)}
                    </TableCell>
                    <TableCell class="px-2 py-1 text-right text-sm tabular-nums">
                      {formatWeightingWithPercent(grade.weighting, gradePercents[grade.id] ?? null)}
                    </TableCell>
                    <TableCell class="px-2 py-1 text-right whitespace-nowrap">
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        disabled={deletingGradeId === grade.id || editingGradeId === grade.id}
                        onclick={() => startEditGrade(grade)}
                        aria-label={`Einzelnote vom ${formatDate(grade.date)} in ${grade.subject_name} bearbeiten`}
                        title="Bearbeiten"
                      >
                        <PencilIcon />
                      </Button>
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        disabled={deletingGradeId === grade.id || editingGradeId === grade.id}
                        onclick={() => void handleDeleteIndividualGrade(grade)}
                        aria-label={`Einzelnote vom ${formatDate(grade.date)} in ${grade.subject_name} löschen`}
                        title="Löschen"
                      >
                        <Trash2Icon />
                      </Button>
                    </TableCell>
                  </TableRow>
                {/each}
              </TableBody>
            </Table>
          </div>
        {:else}
          <p class="text-sm text-muted-foreground">Noch keine Einzelnoten erfasst.</p>
        {/if}
      </div>
    {/if}
  </Dialog.Content>
</Dialog.Root>
