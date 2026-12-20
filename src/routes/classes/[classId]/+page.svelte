<script lang="ts">
  import { tick } from "svelte";
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import {
    addIndividualGrade,
    addStudent,
    addStudentsBulk,
    classOverview,
    deleteExamGrade,
    deleteIndividualGrade,
    deleteStudent,
    errorMessage,
    getTermSettings,
    listExamKinds,
    listGradingSchemes,
    listIndividualGrades,
    listStudents,
    setGrade,
    setGradeNote,
    updateExam,
    updateIndividualGrade,
    updateStudent,
    updateStudentComment,
    weightPercent,
    type ClassOverview,
    type ClassOverviewCell,
    type ClassOverviewColumn,
    type ClassOverviewRow,
    type ExamKind,
    type GradeType,
    type GradingScheme,
    type IndividualGrade,
    type Student,
    type TermSettings,
  } from "$lib/ipc";
  import { type TermFilter } from "$lib/terms.js";
  import { NAME_DELIMITER, parseStudentList, type ParsedStudent } from "$lib/student-import.js";
  import { handleGridKeydown } from "$lib/grid-navigation.js";
  import { quarterChars } from "$lib/quarter-chars.svelte.js";
  import TermFilterChips from "$lib/components/term-filter-chips.svelte";
  import EmptyState from "$lib/components/empty-state.svelte";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { createClassActions } from "$lib/class-actions.svelte.js";
  import ClassActionDialogs from "$lib/components/class-action-dialogs.svelte";
  import {
    compareBestFirst,
    formatNumDe,
    formatSchemeValue,
    parseSchemeValueInput,
    schemeScaleLabel,
    schemeValueError,
  } from "$lib/grading-model.js";
  import { scoreColorClass, scoreColorTextClass } from "$lib/score-color.js";
  import { appSettings, DEFAULT_NAME_COL_WIDTH } from "$lib/app-settings.svelte.js";
  import { formatWeighting, formatWeightingWithPercent } from "$lib/weighting-model.js";
  import { formatDateDe as formatDate, formatDateShortDe } from "$lib/date-format.js";
  import { examKindIcon } from "$lib/exam-kinds.js";
  import WeightingInfo from "$lib/components/weighting-info.svelte";
  import { cn } from "$lib/utils.js";
  import { compareStudentsByName, sortStudentsByName } from "$lib/utils/sortStudents.js";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Textarea } from "$lib/components/ui/textarea/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import { Checkbox } from "$lib/components/ui/checkbox/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import * as DropdownMenu from "$lib/components/ui/dropdown-menu/index.js";
  import { Separator } from "$lib/components/ui/separator/index.js";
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
  import ClipboardListIcon from "@lucide/svelte/icons/clipboard-list";
  import CalculatorIcon from "@lucide/svelte/icons/calculator";
  import SigmaIcon from "@lucide/svelte/icons/sigma";

  import EllipsisIcon from "@lucide/svelte/icons/ellipsis";
  import EllipsisVerticalIcon from "@lucide/svelte/icons/ellipsis-vertical";
  import ArchiveIcon from "@lucide/svelte/icons/archive";
  import ArchiveRestoreIcon from "@lucide/svelte/icons/archive-restore";
  import GraduationCapIcon from "@lucide/svelte/icons/graduation-cap";
  import UsersIcon from "@lucide/svelte/icons/users";
  import NotebookPenIcon from "@lucide/svelte/icons/notebook-pen";
  import MessageSquareIcon from "@lucide/svelte/icons/message-square";
  import StickyNoteIcon from "@lucide/svelte/icons/sticky-note";
  import EyeIcon from "@lucide/svelte/icons/eye";
  import EyeOffIcon from "@lucide/svelte/icons/eye-off";

  /** Ziel eines Schüler-Kommentars — Verwaltungs-Dialog (Student) und Raster-Zeile (ClassOverviewRow) teilen diese Struktur. */
  interface CommentTarget {
    id: number;
    first_name: string;
    last_name: string;
    comment: string | null;
  }

  let students = $state<Student[]>([]);
  let schemes = $state<GradingScheme[]>([]);
  let overview = $state<ClassOverview | null>(null);
  // Leistungsarten für die Icon-Auflösung der Spaltenköpfe (exam_kinds.icon, Migration 0014).
  let examKinds = $state<ExamKind[]>([]);

  /** Klassen-ID aus der Route /classes/[classId]; null bei ungültiger ID. */
  const selectedClassId = $derived(Number(page.params.classId) || null);

  let error = $state<string | null>(null);
  // Pro Bereich ein eigener Fehler-State, damit die Meldung inline am betroffenen Formular steht.
  let studentError = $state<string | null>(null);
  // Noteneingabe direkt im Raster (input_mode 'direct', Migration 0008): Eingabepuffer je
  // Zelle, Schlüssel `${student_id}:${exam_id}`; leer = keine Note. Speichern per onBlur.
  let gradeDrafts = $state<Record<string, string>>({});
  let cellError = $state<string | null>(null);

  // ---------- Kommentare (Migration 0009) ----------

  // Schüler-Kommentar: Popover je Schüler (Schlüssel student_id), Entwurf + Offen-Zustand.
  let commentOpen = $state<Record<number, boolean>>({});
  let commentDrafts = $state<Record<number, string>>({});
  let commentSaving = $state<number | null>(null);
  let commentError = $state<string | null>(null);
  // Noten-Kommentar im Raster: Popover je Zelle (Schlüssel `${student_id}:${exam_id}`).
  let noteOpen = $state<Record<string, boolean>>({});
  let noteDrafts = $state<Record<string, string>>({});
  let noteSaving = $state<string | null>(null);
  let noteError = $state<string | null>(null);
  // Fehler der Lösch-Dialoge (Klasse/Schüler).
  let dialogError = $state<string | null>(null);

  // Inline-Anlegeformular unter der letzten Schülerzeile der Übersicht (permanente
  // „+ Schüler anlegen“-Zeile): nach dem Anlegen bleibt es geöffnet (Schnell-Erfassung).
  let addStudentOpen = $state(false);
  let newStudentFirstName = $state("");
  let newStudentLastName = $state("");

  // Element-Ref des Vorname-Felds (bind:ref auf der Input-Komponente, die intern
  // bind:this am nativen <input> nutzt): Nach dem Anlegen Fokus zurücksetzen.
  let firstNameInput = $state<HTMLInputElement | null>(null);

  // Inline-Umbenennen eines Schülers.
  let editingStudentId = $state<number | null>(null);
  let editFirstName = $state("");
  let editLastName = $state("");

  /** Minimal-Struktur für Umbenennen/Löschen — Student (Verwaltungs-Dialog) und Raster-Zeile (ClassOverviewRow via student_id) teilen sie. */
  interface StudentLike {
    id: number;
    first_name: string;
    last_name: string;
  }

  // Lösch-Kandidat für den Bestätigungsdialog.
  let studentToDelete = $state<StudentLike | null>(null);

  // Verwaltungs-Dialog („Schüler verwalten“, über die Kachel „x Schüler“): Bereich
  // „manage“ (Liste mit Umbenennen/Löschen) und „bulk" (Liste einfügen).
  let manageOpen = $state(false);
  let manageTab = $state<"manage" | "bulk">("manage");
  let bulkText = $state("");
  let bulkSeparator = $state("newline");
  // Namensreihenfolge der eingefügten Liste: false = „Vorname Nachname“ (Standard),
  // true = „Nachname Vorname“. Wird nicht persistent gespeichert, beim Öffnen zurückgesetzt.
  let bulkSurnameFirst = $state(false);
  let bulkError = $state<string | null>(null);
  let bulkImporting = $state(false);

  // ---------- Einzelnoten-Dialog (pro Schüler) ----------

  // Schülerzeile, für die der Dialog geöffnet ist; null = Dialog zu.
  let gradesStudent = $state<ClassOverviewRow | null>(null);
  let gradesOpen = $state(false);
  let individualGrades = $state<IndividualGrade[]>([]);
  let gradesListError = $state<string | null>(null);

  // Erfassungsformular (Fach ergibt sich aus der Klasse, Migration 0010).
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

  const parsedStudents = $derived(parseStudentList(bulkText, bulkSeparator, bulkSurnameFirst));
  const validStudents = $derived(parsedStudents.filter((s) => s.valid));
  const invalidCount = $derived(parsedStudents.length - validStudents.length);

  /** Die Klasse dieser Route (aktiv oder archiviert — das Archiv ist voll einsehbar). */
  const selectedClass = $derived(classesState.all.find((c) => c.id === selectedClassId) ?? null);

  /** Fach der Klasse (Migration 0010: eine Klasse = ein Fach) inkl. Farbe. */
  const classSubject = $derived(
    selectedClass ? classesState.subjectById(selectedClass.subject_id) ?? null : null,
  );
  /** Effektive Klassenfarbe (Override ?? Fachfarbe) — einzige Auflösungsstelle via Utility. */
  const classColor = $derived(selectedClass ? classesState.colorOf(selectedClass) : "#6b7280");

  /** Ist die gewählte Klasse archiviert? (Steuert das Archiv-Badge im Kopfbereich.) */
  const selectedIsArchived = $derived(selectedClass?.archived ?? false);

  // ---------- Klassen-Aktionen (Drei-Punkte-Menü oben rechts im Kopf) ----------
  // Bearbeiten/Archivieren/Hochstufen/Löschen inkl. Dialoge über das gemeinsame Composable.
  // Nach jeder Mutation werden die Klassendaten neu geladen; Hochstufen navigiert zur neuen
  // Klasse, Löschen zurück zur Klassenübersicht.
  const classActions = createClassActions({
    onChanged: () => void reloadClassData(selectedClassId),
    onNavigate: (id) => void goto(`/classes/${id}`),
    onDeleted: () => void goto("/classes"),
  });

  /** Notenschema der gewählten Klasse (Bewertungssystem für Anzeige, Validierung, Sortierung). */
  const selectedScheme = $derived(
    schemes.find((s) => s.id === (overview?.grading_scheme_id ?? selectedClass?.grading_scheme_id)) ?? null,
  );

  // ---------- Übersicht: Statistik, Sortierung, Filter (nur client-seitig) ----------

  type SortKey = "name" | "average" | "missing";
  type SortDir = "asc" | "desc";

  // `sort = null` ist der Default-Zustand: Nachname aufsteigend.
  let sort = $state<{ key: SortKey; dir: SortDir } | null>(null);
  let onlyMissing = $state(false);

  // ---------- Markierung von Schülerzeilen mit fehlenden Noten (ersetzt die Fehlend-Spalte) ----------
  // Dezenter Amber-Ton (bestehende Amber-Palette der Codebase, z. B. Bonuspunkt-Warnung), der in
  // Hell- UND Dark-Mode lesbar bleibt: die Reihe transluzent (bg-amber-500/10), sticky Zellen opak
  // via color-mix mit --background, damit beim horizontalen Mitscrollen keine Spalten durchschimmern.
  // Der Hover legt sich als stärkere Amber-Stufe DARÜBER (nicht daneben): bg-amber-500/20.
  const MISSING_ROW_CLASS = "bg-amber-500/10 hover:bg-amber-500/20";
  const MISSING_STICKY_CELL_CLASS =
    "bg-[color-mix(in_srgb,var(--color-amber-500)_10%,var(--color-background))] group-hover:bg-[color-mix(in_srgb,var(--color-amber-500)_20%,var(--color-background))]";

  // ---------- Namensspalte per Drag in der Breite anpassbar ----------
  // Feste Breite (persistiert in appSettings, Default 224 px) als Breite der <col> im Colgroup —
  // im table-fixed-Layout ist die Spaltenbreite damit autoritativ; zu lange Namen werden per
  // Ellipse abgeschnitten (truncate + Tooltip an der Zelle). Doppelklick am Griff setzt den Default.
  // Die Tabellen-min-width hält jede Leistungs-/Schnitt-Spalte bei mindestens 96 px (kein Quetschen).
  const tableMinWidth = $derived(appSettings.nameColumnWidth + (overview?.columns.length ?? 0) * 96 + 96);

  let nameColDragStartX = 0;
  let nameColDragBaseWidth = 0;

  /** Startet den Drag-Resize am Griff des Namenskopfs (linke Maustaste). */
  function startNameColResize(event: PointerEvent) {
    if (event.button !== 0) return;
    event.preventDefault();
    nameColDragStartX = event.clientX;
    nameColDragBaseWidth = appSettings.nameColumnWidth;
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
    window.addEventListener("pointermove", onNameColResizeMove);
    window.addEventListener("pointerup", endNameColResize);
    window.addEventListener("pointercancel", endNameColResize);
  }

  /** Ziehen: neue Breite live in appSettings (Setter klemmt auf NAME_COL_WIDTH_MIN/MAX). */
  function onNameColResizeMove(event: PointerEvent) {
    appSettings.nameColumnWidth = nameColDragBaseWidth + (event.clientX - nameColDragStartX);
  }

  function endNameColResize() {
    document.body.style.cursor = "";
    document.body.style.userSelect = "";
    window.removeEventListener("pointermove", onNameColResizeMove);
    window.removeEventListener("pointerup", endNameColResize);
    window.removeEventListener("pointercancel", endNameColResize);
  }

  // ---------- Szenario-Modus (Übersicht): Leistungen temporär aus den Schnitten ausschließen ----------
  // Sitzungslokal (nicht persistiert, analog zum showComments-Toggle): die IDs landen nicht
  // in der DB — class_overview rechnet Schüler-Schnitt und Klassenschnitt ohne sie, die
  // Spalten bleiben samt Noten sichtbar und als deaktiviert markiert.
  let excludedExamIds = $state<number[]>([]);
  const excludedSet = $derived(new Set(excludedExamIds));

  // ---------- Halbjahres-Filter (nur sichtbar, wenn die Funktion global aktiv ist) ----------
  // term_feature_enabled wird einmalig beim Laden der Seite über getTermSettings ermittelt
  // (nicht pro Tabellenaktion). Der Filter selbst ist sitzungslokal, Default „Alle“ (null);
  // Umschalten lädt class_overview mit dem term-Parameter neu. Kombinierbar mit den
  // Szenario-Toggles (excludedExamIds) und der Gewichtungsfunktion.
  let termSettings = $state<TermSettings | null>(null);
  let termFilter = $state<TermFilter | null>(null);
  const termFeatureEnabled = $derived(termSettings?.enabled ?? false);

  // ---------- Gewichtung inline im Spaltenkopf (Popover, kein Dialog) ----------
  // Offen-Zustand, Eingabepuffer, Live-Prozent und Fehler je Leistung (Schlüssel exam_id).
  let weightOpen = $state<Record<number, boolean>>({});
  let weightDrafts = $state<Record<number, string>>({});
  let weightPercents = $state<Record<number, number | null>>({});
  let weightSaving = $state<number | null>(null);
  let weightError = $state<string | null>(null);
  let weightErrorFor = $state<number | null>(null);
  let weightPercentTimer: ReturnType<typeof setTimeout> | undefined;

  /** Schülerzeile angereichert um abgeleitete Werte (Kopie, die geladenen Daten bleiben unverändert). */
  interface OverviewRowView extends ClassOverviewRow {
    missing: number;
  }

  // Namensvergleich (deutsche Collation) kommt aus dem gemeinsamen Helper.
  const compareNames = compareStudentsByName<ClassOverviewRow>;

  // Pro Schüler: Anzahl fehlender Noten. Der gewichtete Schnitt (`average`) und der
  // Klassenschnitt (`class_average`) werden im Rust-Backend berechnet (KA-Noten mit
  // exams.weighting, Einzelnoten mit grades.weighting — jede Note genau einmal).
  const overviewRows: OverviewRowView[] = $derived(
    (overview?.rows ?? []).map((row) => ({
      ...row,
      missing: row.values.filter((v) => v === null).length,
    })),
  );

  // ---------- Fuzzy-Filter (Suchfeld über dem Notenraster) ----------

  // Freitext filtert die Schülerzeilen der Tabelle (siehe visibleRows).
  let overviewQuery = $state("");

  /**
   * Fuzzy-Match (case-insensitiv, Subsequence): jedes Zeichen der Eingabe muss in
   * Reihenfolge im Namen vorkommen — „tmc“ matcht z. B. „Tim Cook". Geprüft wird
   * „Vorname Nachname" und „Nachname Vorname".
   */
  function fuzzyNameMatch(row: ClassOverviewRow, query: string): boolean {
    const needle = query.trim().toLowerCase();
    if (!needle) return true;
    const haystacks = [
      `${row.first_name} ${row.last_name}`.toLowerCase(),
      `${row.last_name} ${row.first_name}`.toLowerCase(),
    ];
    return haystacks.some((haystack) => {
      let i = 0;
      for (const ch of haystack) {
        if (ch === needle[i]) i++;
        if (i === needle.length) return true;
      }
      return false;
    });
  }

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

  // Sortier-Optionen der Toolbar (Segmented Control rechts über der Schülerliste).
  const sortOptions: { key: SortKey; label: string; title: string }[] = [
    { key: "name", label: "Name", title: "Nach Name sortieren (aufsteigend → absteigend → Standard)" },
    { key: "average", label: "Ø", title: "Nach Schnitt sortieren (beste zuerst → schlechteste zuerst → Standard)" },
    { key: "missing", label: "Fehlend", title: "Nach fehlenden Noten sortieren (wenigste zuerst → meiste zuerst → Standard)" },
  ];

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
      if (query && !fuzzyNameMatch(row, query)) return false;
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
  // Klasse, für die zuletzt geladen wurde — Klassenwechsel setzt die Szenario-Ausschlüsse zurück.
  let loadedForClassId: number | null = null;

  // Start: Fächer und Notenschemata laden; der Klassenbestand liegt zentral in classesState
  // (die Sidebar lädt ihn parallel). Die Halbjahres-Einstellungen (Sichtbarkeit der
  // HJ-Chips) werden einmalig hier geladen. State wird erst nach dem ersten await
  // geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        const results = await Promise.all([
          listGradingSchemes(),
          classesState.reload(),
          getTermSettings(),
          listExamKinds(),
        ]);
        schemes = results[0];
        termSettings = results[2];
        examKinds = results[3];
      } catch (e) {
        error = errorMessage(e);
      }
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
      loadedForClassId = null;
      return;
    }
    const classChanged = loadedForClassId !== classId;
    if (classChanged) {
      // Klassenwechsel: Szenario-Ausschlüsse und Halbjahr-Filter sind sitzungslokal je Klasse.
      excludedExamIds = [];
      termFilter = null;
      loadedForClassId = classId;
    }
    // Aktuelle Ausschluss-Liste an class_overview durchreichen (Szenario-Modus) und den
    // Halbjahr-Filter (null = „Alle“; bei deaktivierter Funktion ignoriert das Backend ihn).
    const excluded = [...excludedExamIds];
    const term = termFilter;
    try {
      const [loadedStudents, loadedOverview] = await Promise.all([
        listStudents(classId),
        classOverview(classId, excluded, term),
      ]);
      if (seq !== classDataSeq) return;
      // Schülerliste direkt nach deutscher Collation sortiert (Backend-ORDER BY ist nur ASCII-NOCASE).
      students = sortStudentsByName(loadedStudents);
      overview = loadedOverview;
      rebuildGradeDrafts();
      error = null;
    } catch (e) {
      if (seq !== classDataSeq) return;
      error = errorMessage(e);
    }
  }

  /** Baut die Raster-Eingabepuffer für direkte Leistungen (input_mode 'direct') aus den geladenen Werten. */
  function rebuildGradeDrafts() {
    const o = overview;
    const next: Record<string, string> = {};
    if (o) {
      for (const row of o.rows) {
        o.columns.forEach((col, i) => {
          if (col.input_mode !== "direct") return;
          const v = row.values[i]?.value ?? null;
          next[`${row.student_id}:${col.exam_id}`] = v === null ? "" : String(v).replace(".", ",");
        });
      }
    }
    gradeDrafts = next;
  }

  /**
   * Deaktiviert/aktiviert eine Leistung im Szenario-Modus (Sitzungs-Zustand) und lädt die
   * Übersicht mit der aktuellen Ausschluss-Liste neu — class_overview rechnet Schüler-Schnitt
   * und Klassenschnitt ohne die deaktivierten Leistungen; gespeicherte Daten bleiben unverändert.
   */
  async function toggleExamExcluded(examId: number) {
    excludedExamIds = excludedSet.has(examId)
      ? excludedExamIds.filter((id) => id !== examId)
      : [...excludedExamIds, examId];
    await reloadClassData(selectedClassId);
  }

  /** Stellt alle deaktivierten Leistungen wieder her (Szenario zurücksetzen). */
  async function resetExcludedExams() {
    excludedExamIds = [];
    await reloadClassData(selectedClassId);
  }

  /**
   * Parst die Gewichtungs-Eingabe (deutsches Komma erlaubt) — gespiegelt zu valid_weighting
   * im Backend (gleiche Grenzen wie update_exam): endliche positive Zahl > 0, sonst null.
   */
  function parseWeightingInput(raw: string): number | null {
    const trimmed = raw.trim();
    if (!trimmed) return null;
    const n = Number(trimmed.replace(",", "."));
    if (!Number.isFinite(n) || n <= 0) return null;
    return n;
  }

  /** Öffnet das Gewichtungs-Popover einer Spalte mit dem aktuellen Wert als Entwurf. */
  function openWeightPopover(col: ClassOverviewColumn) {
    weightDrafts[col.exam_id] = formatWeighting(col.weighting);
    weightPercents[col.exam_id] = col.weight_percent;
    weightError = null;
    weightErrorFor = null;
    scheduleWeightPercent(col);
  }

  /**
   * Live-Prozentwirkung der Entwurfs-Gewichtung debounced über die IPC-Funktion weightPercent
   * (Klassen-Gesamtgewicht ohne student_id, replaceWeight = bisherige Gewichtung der Leistung)
   * — kein eigenes Prozent-Rechnen im Frontend.
   */
  function scheduleWeightPercent(col: ClassOverviewColumn) {
    const classId = selectedClassId;
    const examId = col.exam_id;
    const w = parseWeightingInput(weightDrafts[examId] ?? "");
    clearTimeout(weightPercentTimer);
    if (classId === null || w === null) {
      weightPercents[examId] = null;
      return;
    }
    weightPercentTimer = setTimeout(() => {
      void (async () => {
        try {
          weightPercents[examId] = await weightPercent(classId, w, null, col.weighting);
        } catch {
          weightPercents[examId] = null;
        }
      })();
    }, 200);
  }

  /**
   * Speichert ausschließlich die geänderte Gewichtung der Leistung über updateExam (alle
   * anderen Felder unverändert aus der Spalte übernommen), lädt danach die Übersicht neu
   * und schließt das Popover. Backend-Fehler werden inline im Popover angezeigt.
   */
  async function handleSaveWeight(col: ClassOverviewColumn) {
    const classId = selectedClassId;
    if (classId === null) return;
    const w = parseWeightingInput(weightDrafts[col.exam_id] ?? "");
    if (w === null) {
      weightError = "Gewichtung muss eine positive Zahl sein (größer als 0).";
      weightErrorFor = col.exam_id;
      return;
    }
    weightSaving = col.exam_id;
    weightError = null;
    weightErrorFor = null;
    try {
      await updateExam(col.exam_id, {
        classId,
        date: col.date,
        kind: col.kind,
        title: col.title,
        weighting: w,
        maxPoints: col.max_points,
        inputMode: col.input_mode,
        grade1From: col.grade1_from,
        grade6Upto: col.grade6_upto,
      });
      weightOpen[col.exam_id] = false;
      error = null;
      await reloadClassData(classId);
    } catch (e) {
      weightError = errorMessage(e);
      weightErrorFor = col.exam_id;
    } finally {
      weightSaving = null;
    }
  }

  /**
   * Speichert eine direkt erfasste Note (input_mode 'direct') per onBlur über set_grade —
   * gespiegelt zur Rasterlogik der Punkte-Erfassung: Validierung gegen die Skala des
   * Klassenschemas (parseSchemeValueInput), leer = keine Änderung, danach Reload der Übersicht
   * (damit Schüler- und Klassenschnitt die neue Note enthalten).
   */
  async function handleGradeBlur(row: ClassOverviewRow, colIndex: number, col: ClassOverviewColumn) {
    const key = `${row.student_id}:${col.exam_id}`;
    const raw = (gradeDrafts[key] ?? "").trim();
    const stored = row.values[colIndex]?.value ?? null;
    const restore = () => {
      gradeDrafts[key] = stored === null ? "" : String(stored).replace(".", ",");
    };
    if (raw === "") {
      // Leer = keine Änderung (über das Raster wird nicht gelöscht).
      restore();
      return;
    }
    const value = parseGradeInput(raw);
    if (value === null) {
      cellError = selectedScheme ? schemeValueError(selectedScheme) : "Notenwert ist ungültig.";
      restore();
      return;
    }
    if (value === stored) {
      gradeDrafts[key] = formatNumDe(value);
      cellError = null;
      return;
    }
    try {
      await setGrade(col.exam_id, row.student_id, value);
      cellError = null;
      error = null;
      // Übersicht neu laden: Werte, Schüler-Schnitt und Klassenschnitt enthalten die neue Note.
      await reloadClassData(selectedClassId);
    } catch (e) {
      cellError = errorMessage(e);
      restore();
    }
  }

  /**
   * Löscht die direkt erfasste Note (input_mode 'direct') über delete_exam_grade —
   * absichtsvoller Löschweg im Raster (onBlur mit leerem Feld stellt nur den alten Wert
   * wieder her). Bewusst OHNE Bestätigungsdialog, konsistent zum Löschen einzelner
   * 'average'-Einzelnoten (delete_grade): Das erneute Erfassen der Note ist trivial.
   * Danach Reload der Übersicht — Zeile fällt in den Amber-Zustand „Note fehlt“, Werte,
   * Schüler- und Klassenschnitt enthalten die gelöschte Note nicht mehr.
   */
  async function handleDeleteDirectGrade(row: ClassOverviewRow, col: ClassOverviewColumn) {
    try {
      await deleteExamGrade(col.exam_id, row.student_id);
      cellError = null;
      error = null;
      await reloadClassData(selectedClassId);
    } catch (e) {
      cellError = errorMessage(e);
    }
  }

  // ---------- Kommentare (Migration 0009) ----------

  /** Öffnet das Kommentar-Popover eines Schülers (Schülerliste und Raster-Zeile). */
  function openCommentPopover(studentId: number, current: string | null) {
    commentDrafts[studentId] = current ?? "";
    commentError = null;
    commentOpen[studentId] = true;
  }

  /** Speichert den Schüler-Kommentar (leer = löschen) und lädt die Klassendaten neu. */
  async function handleSaveComment(studentId: number) {
    commentSaving = studentId;
    commentError = null;
    try {
      const draft = commentDrafts[studentId] ?? "";
      await updateStudentComment(studentId, draft.trim() ? draft : null);
      commentOpen[studentId] = false;
      await reloadClassData(selectedClassId);
    } catch (e) {
      commentError = errorMessage(e);
    } finally {
      commentSaving = null;
    }
  }

  /** Öffnet das Noten-Kommentar-Popover einer Raster-Zelle. */
  function openNotePopover(key: string, current: string | null) {
    noteDrafts[key] = current ?? "";
    noteError = null;
    noteOpen[key] = true;
  }

  /**
   * Speichert den Kommentar zu einer erfassten Note (leer = löschen) über set_grade_note —
   * wirkt sich nur auf grades.note aus, Wert/Datum der Note bleiben unberührt (und der
   * onBlur-Upsert in set_grade ohne note-Parameter wische den Kommentar ohnehin nicht).
   */
  async function handleSaveGradeNote(row: ClassOverviewRow, col: ClassOverviewColumn, key: string) {
    noteSaving = key;
    noteError = null;
    try {
      const draft = noteDrafts[key] ?? "";
      await setGradeNote(col.exam_id, row.student_id, draft.trim() ? draft : null);
      noteOpen[key] = false;
      await reloadClassData(selectedClassId);
    } catch (e) {
      noteError = errorMessage(e);
    } finally {
      noteSaving = null;
    }
  }

  /**
   * Legt einen Schüler über das Inline-Formular der Anlege-Zeile an (addStudent) —
   * das Formular bleibt geöffnet und die Felder werden geleert (Schnell-Erfassung
   * mehrerer Schüler); Backend-Klartexte landen inline in der Zeile (studentError).
   */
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

  /** Öffnet das Inline-Anlegeformular (Anlege-Zeile bzw. Leerzustand). */
  async function openAddStudent() {
    studentError = null;
    addStudentOpen = true;
    // Fokus auf das Vorname-Feld, sobald die Zeile gerendert ist.
    await tick();
    firstNameInput?.focus();
  }

  /** Schließt das Inline-Anlegeformular (Abbrechen). */
  function cancelAddStudent() {
    addStudentOpen = false;
    newStudentFirstName = "";
    newStudentLastName = "";
    studentError = null;
  }

  /** Öffnet den Verwaltungs-Dialog („Schüler verwalten"), ggf. direkt auf dem Bulk-Bereich. */
  function openManageDialog(tab: "manage" | "bulk" = "manage") {
    manageTab = tab;
    if (tab === "bulk") {
      bulkError = null;
      bulkSurnameFirst = false;
    }
    manageOpen = true;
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
      manageOpen = false;
      bulkText = "";
      error = null;
      await reloadClassData(classId);
    } catch (e) {
      bulkError = errorMessage(e);
    } finally {
      bulkImporting = false;
    }
  }

  function startEditStudent(student: StudentLike) {
    editingStudentId = student.id;
    editFirstName = student.first_name;
    editLastName = student.last_name;
    studentError = null;
  }

  function cancelEditStudent() {
    editingStudentId = null;
    studentError = null;
  }

  async function handleSaveStudent(student: StudentLike) {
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
    const w = formWeighting;
    clearTimeout(percentTimer);
    if (
      classId === null ||
      !student ||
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
          gradePercent = await weightPercent(classId, w, student.student_id, editingGradeWeight);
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
      // Prozentwirkung je Zeile (pro Schüler, bestehende Gewichtung ersetzt sich selbst).
      const classId = selectedClassId;
      if (classId !== null) {
        const entries = await Promise.all(
          individualGrades.map(
            async (g) =>
              [
                g.id,
                await weightPercent(classId, g.weighting, studentId, g.weighting).catch(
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
      // Erfassungsfelder zurücksetzen (Typ bleibt für die nächste Erfassung stehen).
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

  /** Ungerundeter Durchschnittswert (Durchschnittsleistungen) mit genau zwei Dezimalstellen, deutsche Formatierung (z. B. „1,83“). */
  function formatAvg2De(n: number): string {
    return n.toLocaleString("de-DE", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  }

  /**
   * Vollmetadaten eines Leistungs-Spaltenkopfs als Tooltip-Text (title-Attribut am th):
   * Fach, Art, vollständiger Titel, vollständiges Datum, Gewichtung mit Prozentanteil
   * und Erfassungsmodus. Der Kopf selbst zeigt nur die kompakte Kurzform.
   */
  function columnHeaderTitle(col: ClassOverviewColumn): string {
    const title = col.title ? ` — ${col.title}` : "";
    // Punkte-Leistungen: Die Gesamtpunktzahl ist die Summe der Aufgaben-Maxima und wird
    // auf der Detailseite gepflegt — exams.max_points wird nicht mehr angezeigt/gelesen.
    const mode =
      col.input_mode === "direct"
        ? "Erfassung: Note direkt im Raster"
        : col.input_mode === "average"
          ? "Erfassung: Durchschnitt mündlicher Einzelnoten (Detailseite der Leistung)"
          : "Erfassung: Punkte";
    return [
      `${col.subject_name} · ${col.kind}${title}`,
      formatDate(col.date),
      `Gewichtung ${formatWeightingWithPercent(col.weighting, col.weight_percent)}`,
      mode,
    ].join(" · ");
  }

  /**
   * Farbklasse für einen Notenwert/Schnitt gemäß dem Schema der Klasse (grün = gut bis rot =
   * schlecht). null = keine Färbung (fehlende Note oder Toggle in den Einstellungen aus).
   */
  function gradeColorClass(value: number | null): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorClass(value, selectedScheme);
  }

  /**
   * Nur die Textfarbe für einen Notenwert/Schnitt (ohne Hintergrund) — z. B. Klassenschnitt-Kachel.
   * null = keine Färbung (fehlende Note oder Toggle in den Einstellungen aus).
   */
  function gradeColorTextClass(value: number | null): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorTextClass(value, selectedScheme);
  }

  /** Prozent als ganze Zahl mit Leerzeichen („43 %“); „–“ wenn nicht berechenbar. */
  function formatPercent(value: number | null): string {
    if (value === null) return "–";
    return `${Math.round(value)} %`;
  }
</script>

<svelte:head>
  <title>ClassMate — {selectedClass?.name ?? "Klasse nicht gefunden"}</title>
</svelte:head>

<div class="flex flex-col gap-6">

{#if error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error}
  </p>
{/if}

  <!-- Richtungspfeil der aktiven Sortierstufe (am Sortier-Umschalter des Namenskopfs und am Schnitt-Kopf). -->
  {#snippet sortArrow(key: SortKey)}
    {#if activeSort.key === key}
      {#if activeSort.dir === "asc"}
        <ArrowUpIcon class="size-3.5" aria-hidden="true" />
      {:else}
        <ArrowDownIcon class="size-3.5" aria-hidden="true" />
      {/if}
    {/if}
  {/snippet}

  <!-- Kommentar-Popover (Schüler-Kommentar, Migration 0009): Inhalt für Schülerliste und Raster-Zeile. -->
  {#snippet commentPopoverContent(target: CommentTarget)}
    <div class="flex flex-col gap-2">
      <p class="text-xs font-medium text-muted-foreground">
        Kommentar — {target.last_name}, {target.first_name}
      </p>
      <Textarea
        bind:value={commentDrafts[target.id]}
        rows={4}
        maxlength={2000}
        placeholder="Kommentar zum Schüler (optional, max. 2000 Zeichen) …"
        aria-label={`Kommentar von ${target.first_name} ${target.last_name}`}
        class="min-h-20 text-xs"
      />
      <p class="text-right text-[10px] text-muted-foreground tabular-nums">
        {(commentDrafts[target.id] ?? "").length} / 2000
      </p>
      {#if commentError}
        <p role="alert" class="text-xs text-destructive">{commentError}</p>
      {/if}
      <div class="flex justify-end gap-2">
        <Button type="button" variant="ghost" size="sm" onclick={() => (commentOpen[target.id] = false)}>
          Abbrechen
        </Button>
        <Button
          type="button"
          size="sm"
          disabled={commentSaving === target.id}
          onclick={() => void handleSaveComment(target.id)}
        >
          {commentSaving === target.id ? "Wird gespeichert …" : "Speichern"}
        </Button>
      </div>
    </div>
  {/snippet}

  <!-- Inline-Anlegeformular: permanente „+ Schüler anlegen“-Zeile unter der Übersichtstabelle
       und Leerzustand. Bestätigen legt über addStudent an, leert die Felder und hält das
       Formular für die Schnell-Erfassung weiterer Schüler geöffnet; Abbrechen schließt es.
       Backend-Klartexte erscheinen inline (studentError). -->
  {#snippet addStudentForm()}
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
        <CheckIcon /> Anlegen
      </Button>
      <Button type="button" variant="ghost" size="sm" onclick={cancelAddStudent}>
        <XIcon /> Abbrechen
      </Button>
    </form>
    {#if studentError}
      <p role="alert" class="text-xs text-destructive">{studentError}</p>
    {/if}
  {/snippet}

  <!-- Noten-Kommentar-Popover (grades.note) für eine Raster-Zelle. -->
  {#snippet gradeNotePopoverContent(row: ClassOverviewRow, col: ClassOverviewColumn, key: string, cell: ClassOverviewCell)}
    <div class="flex flex-col gap-2">
      <p class="text-xs font-medium text-muted-foreground">
        Kommentar zur Note — {row.last_name}, {row.first_name} · {col.subject_name} {col.kind} · {col.date}
      </p>
      <Textarea
        bind:value={noteDrafts[key]}
        rows={4}
        maxlength={500}
        placeholder="Kommentar zu dieser Note (optional, max. 500 Zeichen) …"
        aria-label={`Kommentar zur Note von ${row.first_name} ${row.last_name} (${col.subject_name} ${col.kind})`}
        class="min-h-20 text-xs"
      />
      <p class="text-right text-[10px] text-muted-foreground tabular-nums">
        {(noteDrafts[key] ?? "").length} / 500
      </p>
      {#if noteError}
        <p role="alert" class="text-xs text-destructive">{noteError}</p>
      {/if}
      <div class="flex justify-end gap-2">
        <Button type="button" variant="ghost" size="sm" onclick={() => (noteOpen[key] = false)}>
          Abbrechen
        </Button>
        <Button
          type="button"
          size="sm"
          disabled={noteSaving === key}
          onclick={() => void handleSaveGradeNote(row, col, key)}
        >
          {noteSaving === key ? "Wird gespeichert …" : "Speichern"}
        </Button>
      </div>
    </div>
  {/snippet}

  <!-- Gewichtung inline im Spaltenkopf (Popover, kein Dialog): Entwurf + Live-Prozent via weightPercent. -->
  {#snippet weightPopoverContent(col: ClassOverviewColumn)}
    {@const examId = col.exam_id}
    {@const percent = weightPercents[examId] ?? null}
    <div class="flex flex-col gap-2">
      <p class="text-xs font-medium text-muted-foreground">
        Gewichtung — {col.subject_name} {col.kind} · {col.date}
      </p>
      <div class="flex items-center gap-1.5">
        <Input
          type="text"
          inputmode="decimal"
          aria-label="Gewichtung"
          placeholder="z. B. 2,5"
          bind:value={weightDrafts[examId]}
          oninput={() => scheduleWeightPercent(col)}
          class="h-8 w-24"
        />
        {#if percent !== null}
          <span class="text-xs text-muted-foreground tabular-nums whitespace-nowrap">
            ({Math.round(percent * 100)} %)
          </span>
        {/if}
        <WeightingInfo />
      </div>
      {#if weightError && weightErrorFor === examId}
        <p role="alert" class="text-xs text-destructive">{weightError}</p>
      {/if}
      <div class="flex justify-end gap-2">
        <Button type="button" variant="ghost" size="sm" onclick={() => (weightOpen[examId] = false)}>
          Abbrechen
        </Button>
        <Button
          type="button"
          size="sm"
          disabled={weightSaving === examId}
          onclick={() => void handleSaveWeight(col)}
        >
          {weightSaving === examId ? "Wird gespeichert …" : "Speichern"}
        </Button>
      </div>
    </div>
  {/snippet}

  {#if selectedClass}
    <!-- overflow-hidden entfernt, damit der sticky Header (top-12, direkt unter dem
         globalen App-Header) beim Scrollen stehen bleibt; Ecken oben über rounded-t-md. -->
    <section class="rounded-md border bg-background" aria-label={`Klasse ${selectedClass.name}`}>
      <!-- Header der Content-Area: sticky + halbtransparent + backdrop-blur (Layering-Effekt). -->
      <div class="sticky top-12 z-30 flex flex-wrap items-center gap-1 rounded-t-md border-b bg-background/80 px-3 py-2 backdrop-blur">
        <h2 class="mr-auto flex items-center gap-1.5 text-sm font-semibold">
          <span class="size-2.5 shrink-0 rounded-full" style:background-color={classColor} aria-hidden="true"></span>
          {selectedClass.name}
          {#if classSubject}
            <span class="text-muted-foreground">—</span>
            <span
              class="rounded-md px-1.5 py-0.5 text-xs font-medium"
              style:background-color="color-mix(in srgb, {classColor} 12%, transparent)"
              title={`Fach: ${classSubject.name}`}
            >
              {classSubject.name}
            </span>
          {/if}
        </h2>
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
        <!-- Toggle „Volle Breite“: wechselt diese Seite zwischen maximaler Breite (kein Container-Cap,
             persistiert in appSettings) und dem bisherigen max-w-6xl-Container-Layout. -->
        <div class="flex items-center gap-1.5">
          <Switch
            id="class-full-width"
            size="sm"
            bind:checked={appSettings.classPageFullWidth}
          />
          <Label for="class-full-width" class="text-xs font-normal text-muted-foreground">
            Volle Breite
          </Label>
        </div>
        <Button
          variant="ghost"
          size="sm"
          href={`/classes/${selectedClassId}/score`}
          title="Klassen-Score: voraussichtliche Endnoten aller Schüler je Fach"
        >
          <ChartColumnIcon /> Klassen-Score
        </Button>
        <!-- Drei-Punkte-Menü: Klassen-Aktionen (Bearbeiten, Archivieren/Wiederherstellen,
             Hochstufen, Löschen) — Dialoge rendert ClassActionDialogs am Seitenende. -->
        <DropdownMenu.Root>
          <DropdownMenu.Trigger
            class="inline-flex size-8 items-center justify-center rounded-md text-muted-foreground motion-ui hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80"
            aria-label={`Aktionen für Klasse ${selectedClass.name}`}
            title={`Aktionen für Klasse ${selectedClass.name}`}
          >
            <EllipsisVerticalIcon class="size-4" />
          </DropdownMenu.Trigger>
          <DropdownMenu.Content align="end" class="w-56">
            {#if selectedIsArchived}
              <DropdownMenu.Item onclick={() => classActions.openRestore(selectedClass)}>
                <ArchiveRestoreIcon /> Wiederherstellen…
              </DropdownMenu.Item>
            {:else}
              <DropdownMenu.Item onclick={() => void classActions.openEditClass(selectedClass)}>
                <PencilIcon /> Bearbeiten…
              </DropdownMenu.Item>
              <DropdownMenu.Item onclick={() => classActions.openArchiveConfirm(selectedClass)}>
                <ArchiveIcon /> Archivieren…
              </DropdownMenu.Item>
              <DropdownMenu.Item onclick={() => classActions.openPromote(selectedClass)}>
                <GraduationCapIcon /> Hochstufen…
              </DropdownMenu.Item>
            {/if}
            <DropdownMenu.Separator />
            <DropdownMenu.Item
              variant="destructive"
              onclick={() => classActions.openDelete(selectedClass)}
            >
              <Trash2Icon /> Löschen…
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Root>
      </div>

      {#if overview}
        {#if overview.rows.length === 0}
          <!-- Leerzustand: Klasse ohne Schüler — CTA führt direkt zum Anlegen. -->
          <div class="flex flex-col gap-4 p-4">
            {#if addStudentOpen}
              {@render addStudentForm()}
            {:else}
              <EmptyState
                icon={UsersIcon}
                title="Noch keine Schüler erfasst"
                description="Lege den ersten Schüler direkt an oder füge eine ganze Namensliste auf einmal ein."
              >
                <Button size="sm" disabled={selectedClassId === null} onclick={openAddStudent}>
                  <PlusIcon /> Schüler anlegen
                </Button>
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  disabled={selectedClassId === null}
                  onclick={() => openManageDialog("bulk")}
                >
                  <ListPlusIcon /> Liste einfügen
                </Button>
              </EmptyState>
            {/if}
            {#if overview.columns.length === 0}
              <EmptyState
                icon={ClipboardListIcon}
                title="Noch keine Leistungen angelegt"
                description="Erfasse die erste Klassenarbeit oder mündliche Leistung für diese Klasse."
              >
                <Button
                  size="sm"
                  href={`/assessments?create=1&class=${selectedClassId}`}
                  title={`Leistung für Klasse ${selectedClass.name} anlegen (Klasse vorbelegt)`}
                >
                  <PlusIcon /> Leistung anlegen
                </Button>
              </EmptyState>
            {/if}
          </div>
        {:else}
          <div class="flex flex-col gap-4 p-4">
            {#if overview.columns.length === 0}
              <!-- Leerzustand: Klasse hat Schüler, aber noch keine Leistungen. -->
              <EmptyState
                icon={ClipboardListIcon}
                title="Noch keine Leistungen angelegt"
                description="Ohne Leistung gibt es keine Noten — lege die erste Leistung für diese Klasse an."
              >
                <Button
                  size="sm"
                  href={`/assessments?create=1&class=${selectedClassId}`}
                  title={`Leistung für Klasse ${selectedClass.name} anlegen (Klasse vorbelegt)`}
                >
                  <PlusIcon /> Leistung anlegen
                </Button>
              </EmptyState>
            {/if}
            <div class="grid grid-cols-2 gap-3 lg:grid-cols-4">
              <!-- Kachel „x Schüler“: klickbar, öffnet den Verwaltungs-Dialog („Schüler verwalten“).
                   Button füllt die Grid-Zelle (h-full w-full), die Karte füllt den Button — sonst
                   schrumpft die Karte auf ihren Inhalt und das Icon verankert am Button statt an
                   der Karte (optisch „in die Ecke gequetscht“). -->
              <button
                type="button"
                class="relative block h-full w-full rounded-xl text-left motion-ui hover:bg-muted/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80"
                onclick={() => openManageDialog("manage")}
                aria-label={`Schüler verwalten (${studentCount} Schüler): anlegen, Liste einfügen, umbenennen, löschen`}
                title="Schüler verwalten (anlegen, Liste einfügen, umbenennen, löschen)"
              >
                <Card.Root size="sm" class="card-depth relative h-full w-full">
                  <Card.Content class="gap-1">
                    <p class="text-2xl font-semibold leading-none tabular-nums">{studentCount}</p>
                    <Card.Description class="text-xs">Schüler in der Klasse</Card.Description>
                    <UsersIcon
                      class="absolute top-2 right-2 size-3.5 text-muted-foreground"
                    />
                  </Card.Content>
                </Card.Root>
              </button>
              <Popover.Root bind:open={examsPopoverOpen}>
                <Popover.Trigger
                  class="relative cursor-pointer motion-ui hover:bg-muted/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80"
                  aria-label="Leistungen der Klasse auswählen"
                >
                  {#snippet child({ props })}
                    {@const triggerClass = (props as Record<string, unknown>).class as string | undefined}
                    <Card.Root size="sm" {...props} class={cn("card-depth", triggerClass)}>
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
                      {@const topic = col.title?.trim() ?? ""}
                      {@const InputModeIcon = col.input_mode === "points"
                        ? CalculatorIcon
                        : col.input_mode === "direct"
                          ? NotebookPenIcon
                          : SigmaIcon}
                      {@const inputModeLabel = col.input_mode === "points"
                        ? "Berechnete Leistung"
                        : col.input_mode === "direct"
                          ? "Einfache Leistung"
                          : "Durchschnittsleistung"}
                      <li class="min-w-0">
                        <button
                          type="button"
                          class="flex w-full min-w-0 flex-col items-stretch gap-0.5 rounded-sm px-2 py-1.5 text-left hover:bg-muted focus-visible:bg-muted focus-visible:outline-none"
                          onclick={() => void openExamDetail(col)}
                        >
                          <span class="flex min-w-0 items-center gap-1.5">
                            <InputModeIcon
                              class="size-3.5 shrink-0 text-muted-foreground"
                              title={inputModeLabel}
                              aria-label={inputModeLabel}
                              role="img"
                            />
                            <span
                              class="min-w-0 truncate text-sm font-medium"
                              title={topic || col.kind}
                            >
                              {topic || col.kind}
                            </span>
                          </span>
                          <span class="min-w-0 truncate pl-5 text-xs text-muted-foreground">
                            {#if topic}
                              {col.kind} · {col.date}
                            {:else}
                              {col.date}
                            {/if}
                          </span>
                        </button>
                      </li>
                    {/each}
                  </ul>
                </Popover.Content>
              </Popover.Root>
              <Card.Root size="sm" class="card-depth">
                <Card.Content class="gap-1">
                  <!-- Nur die Zahl wird farbig (Textfarbe), ohne Hintergrund-Hervorhebung. -->
                  <p
                    class={cn(
                      "-mx-1 rounded-md px-1 text-2xl font-semibold leading-none tabular-nums",
                      gradeColorTextClass(classAverage),
                    )}
                  >
                    {formatGrade(classAverage)}
                  </p>
                  <Card.Description class="text-xs">Klassenschnitt (gewichtet, KA + Einzelnoten)</Card.Description>
                </Card.Content>
              </Card.Root>
              <Card.Root size="sm" class="card-depth">
                <Card.Content class="gap-1">
                  <p class="text-2xl font-semibold leading-none tabular-nums">{formatPercent(completeness)}</p>
                  <Card.Description class="text-xs">Vollständigkeit</Card.Description>
                  <p class="text-xs text-muted-foreground tabular-nums">{filledCells} / {totalCells}</p>
                </Card.Content>
              </Card.Root>
            </div>

            {#if excludedExamIds.length > 0}
              <div
                role="status"
                class="flex flex-wrap items-center gap-2 rounded-md border border-amber-500/50 bg-amber-500/10 px-3 py-2 text-sm text-amber-700 dark:text-amber-400"
              >
                <span>
                  Szenario: {excludedExamIds.length}
                  {excludedExamIds.length === 1 ? "Leistung deaktiviert" : "Leistungen deaktiviert"}
                  — Schnitte werden ohne diese {excludedExamIds.length === 1 ? "Leistung" : "Leistungen"} berechnet;
                  gespeicherte Noten bleiben unverändert.
                </span>
                <Button
                  variant="ghost"
                  size="sm"
                  class="ml-auto"
                  onclick={() => void resetExcludedExams()}
                >
                  Alle wiederherstellen
                </Button>
              </div>
            {/if}

            <!-- Toolbar über der Schülerliste: Primäraktion prominent links (default-Variante),
                 Suche/Filter/Sortierung gemeinsam rechtsbündig, mit Divider getrennt. -->
            <div class="flex flex-wrap items-center gap-3">
              <Button
                size="sm"
                href={`/assessments?create=1&class=${selectedClassId}`}
                title={`Leistung für Klasse ${selectedClass.name} anlegen (Klasse vorbelegt)`}
              >
                <PlusIcon /> Leistung anlegen
              </Button>
              <div class="ml-auto flex flex-wrap items-center gap-2">
                <!-- Fuzzy-Suche: filtert die Schülerzeilen der Tabelle live nach der Eingabe. -->
                <Input
                  bind:value={overviewQuery}
                  placeholder="Schüler suchen …"
                  aria-label="Schülerzeilen nach Name filtern (Fuzzy-Suche)"
                  class="h-8 w-56"
                />
                <!-- Halbjahr-Filter: nur sichtbar, wenn die Funktion in /config aktiviert ist.
                     Umschalten lädt die Übersicht mit dem term-Parameter neu (Szenario-Toggles
                     und Gewichtung bleiben davon unberührt und kombinierbar). -->
                <TermFilterChips
                  enabled={termFeatureEnabled}
                  bind:term={termFilter}
                  onChange={() => void reloadClassData(selectedClassId)}
                />
                <div class="flex items-center gap-2">
                  <Switch id="only-missing" bind:checked={onlyMissing} size="sm" />
                  <Label for="only-missing" class="text-sm font-normal text-muted-foreground">
                    Nur Schüler mit fehlenden Noten
                  </Label>
                </div>
                <Separator orientation="vertical" class="h-5 self-center" aria-hidden="true" />
                <!-- Sortierung als segmentierte Gruppe (dreistufig: asc → desc → Standard). -->
                <div
                  class="flex items-center gap-0.5 rounded-md border bg-background p-0.5"
                  role="group"
                  aria-label="Schülerliste sortieren"
                >
                  {#each sortOptions as opt (opt.key)}
                    <button
                      type="button"
                      class={cn(
                        "motion-ui inline-flex h-7 cursor-pointer items-center gap-1 rounded-sm px-2 text-xs focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80",
                        activeSort.key === opt.key
                          ? "bg-muted font-semibold text-foreground"
                          : "text-muted-foreground hover:bg-muted/60 hover:text-foreground",
                      )}
                      onclick={() => toggleSort(opt.key)}
                      aria-pressed={activeSort.key === opt.key}
                      title={opt.title}
                    >
                      {#if opt.key === "average"}
                        <span class="font-semibold leading-none" aria-hidden="true">Ø</span>
                      {:else}
                        {opt.label}
                      {/if}
                      {@render sortArrow(opt.key)}
                    </button>
                  {/each}
                </div>
              </div>
            </div>

            {#if cellError}
              <p role="alert" class="text-xs text-destructive">{cellError}</p>
            {/if}

              <div class="rounded-md border [&>[data-slot=table-container]]:max-h-[65vh] [&>[data-slot=table-container]]:overflow-y-auto">
                <!-- table-fixed + colgroup: Spaltenbreiten kommen autoritativ aus den <col>-Elementen.
                     w-full (Basis der Table-Komponente) füllt die Container-Breite; der Überschuss
                     verteilt sich gleichmäßig auf die Leistungs-<col>s (auto), Notenzellen bleiben
                     zentriert. Die reaktive min-width (Name + n×96 + Schnitt) sorgt dafür, dass bei
                     Platzmangel der Container horizontal scrollt (sticky left: Name, sticky right:
                     Schnitt) statt die Zellen zu quetschen. Reines CSS, reagiert ohne Neuladen auf Resize. -->
                <Table class="table-fixed" style={`min-width:${tableMinWidth}px`}>
                  <colgroup>
                    <col style={`width:${appSettings.nameColumnWidth}px`} />
                    {#each overview.columns as _col (_col.exam_id)}
                      <col />
                    {/each}
                    <col style="width:6rem" />
                  </colgroup>
                  <TableHeader>
                    <TableRow class="hover:bg-transparent">
                      <!-- Namensspalte: sticky left UND top (Ecke z-30), opaque bg, rechter Trenn-Border.
                           Breite autoritativ über die <col> (Drag-Resize, persistiert); zu lange Namen
                           per Ellipse + Tooltip. Sortier-Umschalter für alle drei Kriterien (Name,
                           Schnitt, Fehlend) am Namenskopf — die Fehlend-Stufe läuft hier mit, ohne
                           eigene Spalte. -->
                      <TableHead
                        class="sticky left-0 top-0 z-30 h-auto overflow-hidden border-r bg-muted px-3 py-1.5 font-medium"
                        aria-sort={activeSort.key === "name"
                          ? activeSort.dir === "asc"
                            ? "ascending"
                            : "descending"
                          : "none"}
                      >
                        <!-- Sortierung läuft über die Toolbar über der Liste; hier nur der Indikator. -->
                        <div class="flex items-center gap-1.5">
                          <span class="inline-flex items-center gap-1">
                            Schüler
                            {@render sortArrow("name")}
                          </span>
                        </div>
                        <!-- Drag-Griff am rechten Rand des Namenskopfs: Breite der Spalte per Ziehen
                             anpassen (persistiert); Doppelklick stellt „automatisch“ wieder her.
                             Sticky-Kopf: Griff bleibt beim Scrollen erreichbar. -->
                        <div
                          class="absolute top-0 right-0 z-10 h-full w-2 cursor-col-resize touch-none bg-transparent motion-ui hover:bg-primary/50 focus-visible:bg-primary/50"
                          role="separator"
                          aria-orientation="vertical"
                          aria-label="Breite der Namensspalte anpassen"
                          title={`Ziehen zum Anpassen der Spaltenbreite — Doppelklick: Standardbreite (${DEFAULT_NAME_COL_WIDTH} px)`}
                          onpointerdown={startNameColResize}
                          ondblclick={() => (appSettings.nameColumnWidth = DEFAULT_NAME_COL_WIDTH)}
                        ></div>
                      </TableHead>
                      {#each overview.columns as col (col.exam_id)}
                        {@const excluded = excludedSet.has(col.exam_id)}
                        {@const KindIcon = examKindIcon(col.kind, examKinds)}
                        <!-- Kompakter Dreizeilen-Kopf (Breite über die auto-<col>, sie teilt den
                             Überschuss gleichmäßig): Zeile 1 = Art als Icon (zentrale Map in
                             exam-kinds.ts) + Gewichtung als schlichte Zahl (× 1 / × 2,5, Popover-Trigger)
                             + kleine Icon-Reihe daneben (Gewichtungs-Info, Szenario-Toggle);
                             Zeile 2 = Titel (Ellipse bei Überlänge); Zeile 3 = Kurzdatum TT.MM.
                             Vollmetadaten im title-Tooltip des th. -->
                        <TableHead
                          class={cn(
                            "sticky top-0 z-20 h-auto bg-muted px-1 py-1 text-center font-medium",
                            excluded && "text-muted-foreground",
                          )}
                          title={columnHeaderTitle(col)}
                        >
                          <div class="flex items-center justify-center gap-1">
                            <KindIcon class="size-3.5 shrink-0" aria-hidden="true" />
                            <Popover.Root
                              open={weightOpen[col.exam_id] ?? false}
                              onOpenChange={(open) => {
                                weightOpen[col.exam_id] = open;
                                if (open) openWeightPopover(col);
                              }}
                            >
                              <Popover.Trigger
                                class={cn(
                                  "text-[10px] leading-tight tabular-nums underline-offset-2 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80",
                                  excluded && "line-through",
                                )}
                                title="Gewichtung inline anpassen"
                                aria-label={`Gewichtung von ${col.subject_name} ${col.kind} (${col.date}) anpassen`}
                              >
                                × {formatWeighting(col.weighting)}
                              </Popover.Trigger>
                              <Popover.Content side="bottom" align="center" class="w-72 p-3">
                                {@render weightPopoverContent(col)}
                              </Popover.Content>
                            </Popover.Root>
                            <WeightingInfo />
                            <Button
                              variant="ghost"
                              size="icon-sm"
                              class="size-5"
                              aria-pressed={excluded}
                              aria-label={excluded
                                ? `${col.kind} (${col.date}) wieder aktivieren`
                                : `${col.kind} (${col.date}) deaktivieren (Szenario)`}
                              title={excluded
                                ? "Leistung wieder in die Schnitte einbeziehen"
                                : "Leistung aus den Schnitten ausblenden (Szenario — gespeicherte Noten bleiben unverändert)"}
                              onclick={() => void toggleExamExcluded(col.exam_id)}
                            >
                              {#if excluded}
                                <EyeOffIcon class="size-3" />
                              {:else}
                                <EyeIcon class="size-3" />
                              {/if}
                            </Button>
                          </div>
                          <p class={cn("truncate text-xs leading-tight", excluded && "line-through")}>
                            {col.title ?? col.kind}
                          </p>
                          <p class="text-[10px] leading-tight text-muted-foreground tabular-nums">
                            {formatDateShortDe(col.date)}
                          </p>
                        </TableHead>
                      {/each}
                      <!-- Schnitt-Spalte: sticky right-0 (seit Wegfall der Fehlend-Spalte die einzige
                           rechts fixierte Spalte), linker Trenn-Border, opaque bg — bleibt beim
                           horizontalen Scrollen sichtbar. Kopf = Icon statt Text. -->
                      <TableHead
                        class="sticky top-0 right-0 z-20 h-auto border-l bg-muted px-2 py-1.5 text-center font-medium"
                        aria-sort={activeSort.key === "average"
                          ? activeSort.dir === "asc"
                            ? "ascending"
                            : "descending"
                          : "none"}
                        title="Schnitt (KA + Einzelnoten)"
                      >
                        <!-- Sortierung läuft über die Toolbar; hier nur der Indikator. -->
                        <span
                          class="inline-flex items-center justify-center gap-1"
                          title="Schnitt (KA + Einzelnoten) — gewichteter Schnitt über alle Noten des Schülers; Sortierung über die Toolbar"
                        >
                          <!-- Ø = Durchschnittszeichen statt Icon (Lucide-diameter-Strich im falschen Winkel) -->
                          <span class="text-base font-semibold leading-none" aria-hidden="true">Ø</span>
                          {@render sortArrow("average")}
                        </span>
                      </TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {#each visibleRows as row, ri (row.student_id)}
                      {@const rowMissing = row.missing > 0}
                      {@const individualCount = row.individual_grades.length}
                      <!-- Zeile mit mindestens einer fehlenden Note: dezente Amber-Hinterlegung
                           (Hover legt sich als stärkere Stufe darüber, siehe MISSING_ROW_CLASS). -->
                      <TableRow
                        class={cn(
                          "group motion-ui",
                          rowMissing ? MISSING_ROW_CLASS : "hover:bg-muted",
                          // 5er-Gruppierung: nach jedem 5. Schüler (Zeilenindex 5, 10, …)
                          // deutlich sichtbare Trennlinie am oberen Rand der Folgezeile.
                          ri > 0 && ri % 5 === 0 && "border-t-2 border-muted-foreground/50",
                          // Der Default-Rand (border-b) der Tabellenzeile ist die zweite Linie
                          // an der Trennkante: Er rendert zellenseitig und wird in der Namensspalte
                          // durch die sticky Namens-Zelle (opaque bg) verdeckt, daher optisch erst
                          // rechts vom Namen sichtbar. An der Trennkante (5. Zeile und Folgezeile)
                          // wird er unterdrückt, damit nur die border-t-2-Linie über die volle
                          // Zeilenbreite bleibt.
                          (ri % 5 === 4 || (ri > 0 && ri % 5 === 0)) && "border-b-0",
                        )}
                      >
                        <!-- Namensspalte in der Zeile: sticky left, opaque bg inkl. Hover-Farbe (bei
                             fehlenden Noten die opake Amber-Variante); Breite über die <col>. -->
                        <TableCell
                          class={cn(
                            "motion-ui sticky left-0 z-10 border-r px-3 py-1.5",
                            rowMissing ? MISSING_STICKY_CELL_CLASS : "bg-background group-hover:bg-muted",
                          )}
                        >
                          <div class="flex items-center gap-1.5">
                            <!-- Laufende Nummer in der aktuell sichtbaren Reihenfolge (bei
                                 Sortierung/Filterung ab 1 neu gezählt); feste schmale Spalte
                                 links vom Namen, Namensspaltenbreite (nameColumnWidth) unberührt. -->
                            <span
                              class="w-6 shrink-0 select-none text-right text-xs tabular-nums text-muted-foreground"
                            >
                              {ri + 1}
                            </span>
                          {#if editingStudentId === row.student_id}
                            <!-- Inline-Umbenennen direkt in der Zeile (aus dem Drei-Punkte-Menü gestartet). -->
                            <div class="flex min-w-0 flex-1 flex-col gap-1">
                              <form
                                class="flex items-center gap-1"
                                onsubmit={(e) => {
                                  e.preventDefault();
                                  void handleSaveStudent({
                                    id: row.student_id,
                                    first_name: row.first_name,
                                    last_name: row.last_name,
                                  });
                                }}
                              >
                                <Input
                                  bind:value={editFirstName}
                                  aria-label="Vorname"
                                  class="h-7 w-24"
                                />
                                <Input
                                  bind:value={editLastName}
                                  aria-label="Nachname"
                                  class="h-7 w-24"
                                />
                                <Button
                                  type="submit"
                                  variant="ghost"
                                  size="icon-sm"
                                  aria-label={`${row.first_name} ${row.last_name} speichern`}
                                  title="Speichern"
                                >
                                  <CheckIcon />
                                </Button>
                                <Button
                                  type="button"
                                  variant="ghost"
                                  size="icon-sm"
                                  onclick={cancelEditStudent}
                                  aria-label="Bearbeiten abbrechen"
                                  title="Abbrechen"
                                >
                                  <XIcon />
                                </Button>
                              </form>
                              {#if studentError}
                                <p role="alert" class="text-xs text-destructive">{studentError}</p>
                              {/if}
                            </div>
                          {:else}
                          <div class="flex min-w-0 flex-1 items-center gap-0.5">
                            <span
                              class="min-w-0 flex-1 truncate"
                              title={`${row.last_name}, ${row.first_name}`}
                            >
                              {row.last_name}, {row.first_name}
                            </span>
                            <!-- Einzelnoten-Indikator: Sobald Einzelnoten erfasst sind (Daten kommen
                                 aus class_overview, reloadClassData nach jeder Änderung), dauerhaft
                                 sichtbar mit Anzahl-Badge; Klick öffnet direkt den Einzelnoten-Dialog.
                                 Ohne Einzelnoten dezent wie die übrigen Icon-Buttons (erst bei Hover). -->
                            <button
                              type="button"
                              class={cn(
                                "relative inline-flex size-8 shrink-0 items-center justify-center rounded-md motion-ui hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80",
                                individualCount > 0
                                  ? "text-foreground"
                                  : "text-muted-foreground opacity-40 group-hover:opacity-100 focus-within:opacity-100",
                              )}
                              onclick={() => void openGradesDialog(row)}
                              aria-label={individualCount > 0
                                ? `${individualCount} ${individualCount === 1 ? "Einzelnote" : "Einzelnoten"} von ${row.first_name} ${row.last_name} — Dialog öffnen`
                                : `Einzelnoten für ${row.first_name} ${row.last_name} erfassen`}
                              title={individualCount > 0
                                ? `${individualCount} ${individualCount === 1 ? "Einzelnote" : "Einzelnoten"} erfasst — Dialog öffnen`
                                : "Einzelnoten erfassen"}
                            >
                              <NotebookPenIcon class="size-4" aria-hidden="true" />
                              {#if individualCount > 0}
                                <span
                                  aria-hidden="true"
                                  class="absolute -top-1 -right-1 flex h-3.5 min-w-3.5 items-center justify-center rounded-full bg-primary px-0.5 text-[9px] font-semibold leading-none text-primary-foreground tabular-nums"
                                >
                                  {individualCount}
                                </span>
                              {/if}
                            </button>
                            <!-- Icon-Buttons neben dem Namen: dezent (opacity-40), bei Zeilen-Hover
                                 voll sichtbar. size-8 wie bisher, daher keine Änderung der Zeilenhöhe. -->
                            <div
                              class="flex shrink-0 items-center gap-0.5 opacity-40 transition-opacity group-hover:opacity-100 focus-within:opacity-100"
                            >
                              <!-- Kommentar bleibt direkt an der Zeile (häufigste Aktion). -->
                              <Popover.Root
                                open={commentOpen[row.student_id] ?? false}
                                onOpenChange={(open) => {
                                  commentOpen[row.student_id] = open;
                                  if (open) openCommentPopover(row.student_id, row.comment);
                                }}
                              >
                                <Popover.Trigger
                                  class="inline-flex size-8 items-center justify-center rounded-md text-muted-foreground motion-ui hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80"
                                  aria-label={`Kommentar von ${row.first_name} ${row.last_name}`}
                                  title={row.comment
                                    ? `Kommentar bearbeiten (${row.comment.length} Zeichen)`
                                    : "Kommentar erfassen"}
                                >
                                  <MessageSquareIcon class={cn("size-4", row.comment && "fill-current")} />
                                </Popover.Trigger>
                                <Popover.Content side="top" align="end" class="w-80 p-3">
                                  {@render commentPopoverContent({
                                    id: row.student_id,
                                    first_name: row.first_name,
                                    last_name: row.last_name,
                                    comment: row.comment,
                                  })}
                                </Popover.Content>
                              </Popover.Root>
                              <!-- Drei-Punkte-Menü je Zeile: alle weiteren Aktionen konsolidiert. -->
                              <DropdownMenu.Root>
                                <DropdownMenu.Trigger
                                  class="inline-flex size-8 items-center justify-center rounded-md text-muted-foreground motion-ui hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80"
                                  aria-label={`Aktionen für ${row.first_name} ${row.last_name}`}
                                  title={`Aktionen für ${row.first_name} ${row.last_name}`}
                                >
                                  <EllipsisIcon class="size-4" />
                                </DropdownMenu.Trigger>
                                <DropdownMenu.Content side="top" align="end" class="w-60">
                                  <DropdownMenu.Item onclick={() => void openGradesDialog(row)}>
                                    <NotebookPenIcon /> Einzelnoten erfassen
                                  </DropdownMenu.Item>
                                  <DropdownMenu.Item
                                    onclick={() =>
                                      void goto(
                                        `/classes/${selectedClassId}/students/${row.student_id}/score`,
                                      )}
                                  >
                                    <ChartColumnIcon /> Score-Seite öffnen
                                  </DropdownMenu.Item>
                                  <DropdownMenu.Item
                                    onclick={() =>
                                      startEditStudent({
                                        id: row.student_id,
                                        first_name: row.first_name,
                                        last_name: row.last_name,
                                      })}
                                  >
                                    <PencilIcon /> Umbenennen
                                  </DropdownMenu.Item>
                                  <DropdownMenu.Separator />
                                  <DropdownMenu.Item
                                    variant="destructive"
                                    onclick={() => {
                                      studentToDelete = {
                                        id: row.student_id,
                                        first_name: row.first_name,
                                        last_name: row.last_name,
                                      };
                                      dialogError = null;
                                    }}
                                  >
                                    <Trash2Icon /> Löschen
                                  </DropdownMenu.Item>
                                </DropdownMenu.Content>
                              </DropdownMenu.Root>
                            </div>
                          </div>
                          {/if}
                          </div>
                        </TableCell>
                        {#each overview.columns as col, i (col.exam_id)}
                          {@const cell = row.values[i] ?? null}
                          {@const value = cell?.value ?? null}
                          {@const key = `${row.student_id}:${col.exam_id}`}
                          {@const excluded = excludedSet.has(col.exam_id)}
                          {#if col.input_mode === "direct"}
                            <TableCell class={cn("px-2 py-1 text-center", excluded && "opacity-40")}>
                              <div class="relative flex items-center justify-center gap-0.5">
                                <Input
                                  type="text"
                                  inputmode="decimal"
                                  aria-label={`Note für ${row.first_name} ${row.last_name}, ${col.subject_name} ${col.kind} (direkte Leistung)`}
                                  title="Note direkt erfassen (onBlur speichern)"
                                  bind:value={gradeDrafts[key]}
                                  onblur={() => void handleGradeBlur(row, i, col)}
                                  onkeydown={(e) =>
                                    handleGridKeydown(e, { quarterChars })}
                                  data-row={ri}
                                  data-col={i}
                                  class={cn(
                                    "h-7 w-14 px-1 text-center tabular-nums",
                                    value === null && "text-muted-foreground",
                                    gradeColorClass(value),
                                    excluded && "line-through",
                                  )}
                                />
                                {#if cell}
                                  <!-- Note löschen (nur 'direct'): X-Icon bei Hover/Fokus, gleiches
                                       Icon-Button-Muster wie der Kommentar-Trigger daneben. -->
                                  <button
                                    type="button"
                                    class="inline-flex size-5 shrink-0 items-center justify-center rounded-sm text-muted-foreground opacity-0 transition-opacity hover:bg-muted hover:text-foreground focus-visible:opacity-100 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80 group-hover:opacity-60"
                                    aria-label={`Note löschen: ${row.first_name} ${row.last_name}, ${col.subject_name} ${col.kind}`}
                                    title="Note löschen"
                                    onclick={() => void handleDeleteDirectGrade(row, col)}
                                  >
                                    <XIcon class="size-3.5" />
                                  </button>
                                  <!-- Noten-Kommentar (grades.note): Icon bei Hover, Marker-Punkt in der Ecke. -->
                                  <Popover.Root
                                    open={noteOpen[key] ?? false}
                                    onOpenChange={(open) => {
                                      noteOpen[key] = open;
                                      if (open) openNotePopover(key, cell.note);
                                    }}
                                  >
                                    <Popover.Trigger
                                      class={cn(
                                        "inline-flex size-5 shrink-0 items-center justify-center rounded-sm text-muted-foreground transition-opacity hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80",
                                        cell.note
                                          ? "opacity-100"
                                          : "opacity-0 group-hover:opacity-60 focus-visible:opacity-100",
                                      )}
                                      aria-label={`Kommentar zur Note von ${row.first_name} ${row.last_name} (${col.subject_name} ${col.kind})`}
                                      title={cell.note ?? "Kommentar zur Note erfassen"}
                                    >
                                      <StickyNoteIcon class={cn("size-3.5", cell.note && "fill-current")} />
                                    </Popover.Trigger>
                                    <Popover.Content side="top" align="center" class="w-80 p-3">
                                      {@render gradeNotePopoverContent(row, col, key, cell)}
                                    </Popover.Content>
                                  </Popover.Root>
                                  {#if cell.note}
                                    <span
                                      class="pointer-events-none absolute top-0.5 right-0.5 size-1.5 rounded-full bg-current"
                                      title={cell.note}
                                    ></span>
                                  {/if}
                                {/if}
                              </div>
                            </TableCell>
                          {:else}
                            <TableCell
                              class={cn(
                                "px-3 py-1.5 text-center tabular-nums",
                                value === null && "text-muted-foreground",
                                gradeColorClass(value),
                                excluded && "opacity-40",
                              )}
                              title={col.input_mode === "average"
                                ? "Durchschnittsleistung — Erfassung der Einzelnoten über die Detailseite der Leistung"
                                : "Berechnete Leistung — Erfassung über die Detailseite der Leistung"}
                            >
                              <div class="relative flex items-center justify-center gap-0.5">
                                <span
                                  class={cn(excluded && "line-through")}
                                  title={col.input_mode === "average" && cell?.average
                                    ? `Ungerundeter Durchschnitt aus ${cell.average.n_grades} ${cell.average.n_grades === 1 ? "Einzelnote" : "Einzelnoten"}`
                                    : undefined}
                                >
                                  {#if col.input_mode === "average" && cell?.average}
                                    {formatAvg2De(cell.average.raw)}
                                  {:else}
                                    {formatGrade(value)}
                                  {/if}
                                </span>
                                {#if cell}
                                  <Popover.Root
                                    open={noteOpen[key] ?? false}
                                    onOpenChange={(open) => {
                                      noteOpen[key] = open;
                                      if (open) openNotePopover(key, cell.note);
                                    }}
                                  >
                                    <Popover.Trigger
                                      class={cn(
                                        "inline-flex size-5 shrink-0 items-center justify-center rounded-sm text-muted-foreground transition-opacity hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80",
                                        cell.note
                                          ? "opacity-100"
                                          : "opacity-0 group-hover:opacity-60 focus-visible:opacity-100",
                                      )}
                                      aria-label={`Kommentar zur Note von ${row.first_name} ${row.last_name} (${col.subject_name} ${col.kind})`}
                                      title={cell.note ?? "Kommentar zur Note erfassen"}
                                    >
                                      <StickyNoteIcon class={cn("size-3.5", cell.note && "fill-current")} />
                                    </Popover.Trigger>
                                    <Popover.Content side="top" align="center" class="w-80 p-3">
                                      {@render gradeNotePopoverContent(row, col, key, cell)}
                                    </Popover.Content>
                                  </Popover.Root>
                                  {#if cell.note}
                                    <span
                                      class="pointer-events-none absolute top-0.5 right-0.5 size-1.5 rounded-full bg-current"
                                      title={cell.note}
                                    ></span>
                                  {/if}
                                {/if}
                              </div>
                            </TableCell>
                          {/if}
                        {/each}
                        <!-- Schnitt-Spalte in der Zeile: sticky right-0 (einzige rechts fixierte
                             Spalte), opaque bg, Wert bold. -->
                        <TableCell
                          class={cn(
                            "motion-ui sticky right-0 z-10 border-l px-3 py-1.5 text-center font-bold tabular-nums",
                            rowMissing ? MISSING_STICKY_CELL_CLASS : "bg-background group-hover:bg-muted",
                            row.average === null && "text-muted-foreground",
                            gradeColorClass(row.average),
                          )}
                        >
                          {formatGrade(row.average)}
                        </TableCell>
                      </TableRow>
                    {/each}
                    {#if visibleRows.length === 0}
                      <TableRow class="hover:bg-transparent">
                        <TableCell
                          colspan={overview.columns.length + 2}
                          class="px-3 py-6 text-center text-sm whitespace-normal text-muted-foreground"
                        >
                          Keine Schüler passen zu den aktuellen Filtern.
                        </TableCell>
                      </TableRow>
                    {/if}
                    <!-- Permanente letzte Zeile „+ Schüler anlegen“: sticky bottom-0, damit sie am
                         Tabellenende sichtbar bleibt (Scroll-Container der Tabelle). Beim Öffnen
                         wechselt die Zeile nahtlos ins Inline-Formular (kein Sprung beim Fokus). -->
                    {#if addStudentOpen}
                      <TableRow class="hover:bg-transparent">
                        <TableCell
                          colspan={overview.columns.length + 2}
                          class="sticky bottom-0 z-10 bg-background px-3 py-1.5 whitespace-normal"
                        >
                          {@render addStudentForm()}
                        </TableCell>
                      </TableRow>
                    {:else}
                      <TableRow class="hover:bg-transparent">
                        <TableCell
                          colspan={overview.columns.length + 2}
                          class="sticky bottom-0 z-10 bg-background px-3 py-1.5"
                        >
                          <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            class="text-muted-foreground"
                            disabled={selectedClassId === null}
                            onclick={openAddStudent}
                          >
                            <PlusIcon /> Schüler anlegen
                          </Button>
                        </TableCell>
                      </TableRow>
                    {/if}
                  </TableBody>
                </Table>
              </div>
          </div>
        {/if}
      {:else}
        <p class="p-3 text-sm text-muted-foreground">Übersicht wird geladen …</p>
      {/if}
    </section>
  {:else}
    <section class="rounded-md border border-dashed bg-background px-3 py-6 text-center text-sm text-muted-foreground">
      Keine Klasse mit dieser ID gefunden.
      <a href="/classes" class="underline underline-offset-2 hover:text-foreground">Zur Klassenübersicht</a>
    </section>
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
        <Button variant="ghost" size="sm" onclick={() => (studentToDelete = null)}>Abbrechen</Button>
        <Button variant="destructive" size="sm" onclick={() => void handleDeleteStudent()}>
          Löschen
        </Button>
      </div>
    </div>
  </div>
{/if}

<!-- Verwaltungs-Dialog „Schüler verwalten“ (über die Kachel „x Schüler“ bzw. den Leerzustand):
     Bereich „Schüler“ mit Liste aller Schüler (Inline-Umbenennen via updateStudent, Löschen via
     deleteStudent inkl. Bestätigungs-Overlay) und Bereich „Liste einfügen“ (Bulk-Import). -->
<Dialog.Root bind:open={manageOpen}>
  <Dialog.Content class="max-h-[85vh] overflow-y-auto sm:max-w-2xl">
    <Dialog.Header>
      <Dialog.Title>Schüler verwalten{selectedClass ? ` — ${selectedClass.name}` : ""}</Dialog.Title>
      <Dialog.Description>
        Schüler der Klasse umbenennen oder löschen, oder mehrere Schüler auf einmal per Liste anlegen.
      </Dialog.Description>
    </Dialog.Header>
    <div class="flex items-center gap-1 border-b pb-2" role="tablist" aria-label="Bereich im Verwaltungs-Dialog">
      <Button
        variant={manageTab === "manage" ? "secondary" : "ghost"}
        size="sm"
        role="tab"
        aria-selected={manageTab === "manage"}
        onclick={() => (manageTab = "manage")}
      >
        <UsersIcon /> Schüler ({students.length})
      </Button>
      <Button
        variant={manageTab === "bulk" ? "secondary" : "ghost"}
        size="sm"
        role="tab"
        aria-selected={manageTab === "bulk"}
        onclick={() => {
          manageTab = "bulk";
          bulkError = null;
          bulkSurnameFirst = false;
        }}
      >
        <ListPlusIcon /> Liste einfügen
      </Button>
    </div>

    {#if manageTab === "manage"}
      {#if students.length > 0}
        <div class="max-h-[50vh] overflow-y-auto rounded-md border">
          <Table>
            <TableHeader>
              <TableRow class="hover:bg-transparent">
                <TableHead class="h-8 px-2 text-xs">Name</TableHead>
                <TableHead class="h-8 px-2 text-right text-xs">Aktionen</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {#each students as student, i (student.id)}
                <TableRow
                  class={i > 0 && i % 5 === 0 ? "border-t-2 border-muted-foreground/50" : undefined}
                >
                  {#if editingStudentId === student.id}
                    <TableCell class="px-2 py-1">
                      <div class="flex items-center gap-1.5">
                        <span
                          class="w-6 shrink-0 select-none text-right text-xs tabular-nums text-muted-foreground"
                        >
                          {i + 1}
                        </span>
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
                      <div class="flex items-center gap-1.5">
                        <span
                          class="w-6 shrink-0 select-none text-right text-xs tabular-nums text-muted-foreground"
                        >
                          {i + 1}
                        </span>
                        <span>{student.last_name}, {student.first_name}</span>
                      </div>
                    </TableCell>
                    <TableCell class="px-2 py-1 text-right whitespace-nowrap">
                      <Popover.Root
                        open={commentOpen[student.id] ?? false}
                        onOpenChange={(open) => {
                          commentOpen[student.id] = open;
                          if (open) openCommentPopover(student.id, student.comment);
                        }}
                      >
                        <Popover.Trigger
                          class="inline-flex size-8 items-center justify-center rounded-md text-muted-foreground motion-ui hover:bg-muted hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-focus/80"
                          aria-label={`Kommentar von ${student.first_name} ${student.last_name}`}
                          title={student.comment
                            ? `Kommentar bearbeiten (${student.comment.length} Zeichen)`
                            : "Kommentar erfassen"}
                        >
                          <MessageSquareIcon class={cn("size-4", student.comment && "fill-current")} />
                        </Popover.Trigger>
                        <Popover.Content side="left" align="end" class="w-80 p-3">
                          {@render commentPopoverContent(student)}
                        </Popover.Content>
                      </Popover.Root>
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
        </div>
      {:else}
        <EmptyState
          icon={UsersIcon}
          title="Noch keine Schüler in dieser Klasse"
          description="Über „Liste einfügen“ oder die Anlege-Zeile der Übersicht anlegen."
          class="py-6"
        >
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onclick={() => {
              manageTab = "bulk";
              bulkSurnameFirst = false;
            }}
          >
            <ListPlusIcon /> Liste einfügen
          </Button>
        </EmptyState>
      {/if}
      {#if studentError}
        <p role="alert" class="text-xs text-destructive">{studentError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="ghost" onclick={() => (manageOpen = false)}>Schließen</Button>
      </Dialog.Footer>
    {:else}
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
        <div class="flex items-center gap-2">
          <Checkbox id="bulk-surname-first" bind:checked={bulkSurnameFirst} />
          <Label for="bulk-surname-first" class="text-xs text-muted-foreground">Nachname zuerst</Label>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="bulk-text" class="text-xs text-muted-foreground">Schülerliste</Label>
          <p class="text-xs text-muted-foreground">
            Pro Zeile ein Schüler („Vorname Nachname“, bei „Nachname zuerst“ umgekehrt). Vor- und
            Nachname optional mit „{NAME_DELIMITER}“ trennen, z.&nbsp;B. „Max{NAME_DELIMITER}van der Berg“
            — nur ein „{NAME_DELIMITER}“ pro Zeile.
          </p>
          <Textarea
            id="bulk-text"
            bind:value={bulkText}
            rows={8}
            placeholder={"Lena Hoffmann\nJonas Weber\nMia Schneider\nNoah Fischer\nEmma Wagner"}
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
                    <TableRow
                      class={cn(
                        !student.valid && "text-destructive",
                        i > 0 && i % 5 === 0 && "border-t-2 border-muted-foreground/50",
                      )}
                    >
                      <TableCell class="px-2 py-1 text-sm">
                        <div class="flex items-center gap-1.5">
                          <span
                            class="w-6 shrink-0 select-none text-right text-xs tabular-nums text-muted-foreground"
                          >
                            {i + 1}
                          </span>
                          <span>{student.valid ? student.firstName : student.line}</span>
                        </div>
                      </TableCell>
                      <TableCell class="px-2 py-1 text-sm">
                        {student.valid ? student.lastName : `— fehlerhaft: ${student.reason ?? "kein Name trennbar"}`}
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
          <Button type="button" variant="ghost" onclick={() => (manageOpen = false)}>Abbrechen</Button>
          <Button type="submit" disabled={validStudents.length === 0 || bulkImporting}>
            {bulkImporting ? "Wird angelegt …" : "Übernehmen"}
          </Button>
        </Dialog.Footer>
      </form>
    {/if}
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
            <Label class="text-xs text-muted-foreground">Fach</Label>
            <!-- Fach der Klasse (Migration 0010: eine Klasse = ein Fach, nicht wählbar) -->
            <p class="flex h-8 items-center gap-1.5 rounded-md border bg-muted/40 px-2 text-xs">
              {#if classSubject}
                <span class="size-2 shrink-0 rounded-full" style:background-color={classSubject.color} aria-hidden="true"></span>
                {classSubject.name}
              {:else}
                <span class="text-muted-foreground">—</span>
              {/if}
            </p>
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
            <Button type="button" variant="ghost" onclick={cancelEditGrade}>Abbrechen</Button>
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
                    <TableCell class="px-2 py-1 text-sm whitespace-nowrap">
                      {formatDate(grade.date)}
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
                        aria-label={`Einzelnote vom ${formatDate(grade.date)} bearbeiten`}
                        title="Bearbeiten"
                      >
                        <PencilIcon />
                      </Button>
                      <Button
                        variant="ghost"
                        size="icon-sm"
                        disabled={deletingGradeId === grade.id || editingGradeId === grade.id}
                        onclick={() => void handleDeleteIndividualGrade(grade)}
                        aria-label={`Einzelnote vom ${formatDate(grade.date)} löschen`}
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
          <EmptyState
            icon={NotebookPenIcon}
            title="Noch keine Einzelnoten erfasst"
            description="Nutze das Formular oben, um die erste mündliche Note anzulegen."
            class="py-6"
          />
        {/if}
      </div>
    {/if}
  </Dialog.Content>
</Dialog.Root>

<!-- Dialoge der Klassen-Aktionen (Bearbeiten/Löschen/Archivieren/Hochstufen/Wiederherstellen). -->
<ClassActionDialogs actions={classActions} />

</div>
