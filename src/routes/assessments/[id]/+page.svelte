<script lang="ts">
  import { beforeNavigate, goto } from "$app/navigation";
  import { page } from "$app/state";
  import {
    addExamTask,
    addExamTasksBulk,
    addGrade,
    deleteExamTask,
    deleteGrade,
    errorMessage,
    examGradeAverage,
    examPointOverview,
    getTaskStatistics,
    listClasses,
    listExamGrades,
    listExamOverview,
    lockExamRows,
    listExamKinds,
    listExams,
    listGradingSchemes,
    listSubjects,
    reorderExamTasks,
    setTaskPoints,
    updateExam,
    updateExamTask,
    updateGrade,
    weightPercent,
    type Class,
    type Exam,
    type ExamKind,
    type ExamOverviewRow,
    type ExamPointOverview,
    type ExamPointOverviewRow,
    type ExamPointOverviewTask,
    type Grade,
    type GradingScheme,
    type InputMode,
    type Subject,
    type TaskStatistics,
  } from "$lib/ipc";
  import { dragHandle, dragHandleZone, type DndEvent } from "svelte-dnd-action";
  import { flip } from "svelte/animate";
  import { handleGridKeydown } from "$lib/grid-navigation.js";
  import { quarterChars } from "$lib/quarter-chars.svelte.js";
  import { formatDateDe as formatDate } from "$lib/date-format.js";
  import {
    bestWorstValues,
    effectiveThresholds,
    formatNumDe,
    formatSchemeValue,
    parseSchemeValueInput,
    schemeGradeBoundaries,
    schemeValueError,
    schemeValueForSumThresholds,
  } from "$lib/grading-model.js";
  import { parseExamTaskList } from "$lib/exam-task-list.js";
  import { distributionAxis } from "$lib/grade-distribution.js";
  import { computeGradeKpis } from "$lib/exam-kpis.js";
  import { scoreColorBarClass, scoreColorClass } from "$lib/score-color.js";
  import {
    appSettings,
    CELL_FLASH_MS,
    LAST_ROW_HINT_MS,
  } from "$lib/app-settings.svelte.js";
  import { cn } from "$lib/utils.js";
  import { formatDe, formatPercentDe } from "$lib/utils/format.js";
  import { sortStudents } from "$lib/utils/sortStudents.js";
  import { formatStudentName, type NameDisplayMode } from "$lib/utils/student-name.js";
  import { exportExam, type ScoreExportStatus } from "$lib/exam-export.js";
  import { currentToast, currentToastKind, showToast } from "$lib/toast.svelte.js";
  import DeleteExamDialog from "$lib/components/delete-exam-dialog.svelte";
  import ExamHeader from "$lib/components/exam-header.svelte";
  import QuickTimeEntrySheet from "$lib/components/time/quick-time-entry-sheet.svelte";
  import ExamGradingCompactRow from "$lib/components/exam-grading-compact-row.svelte";
  import GradeKeyPanel from "$lib/components/grade-key-panel.svelte";
  import type { GradeKeyTableRow } from "$lib/components/grade-key-table.svelte";
  import ExamStatisticsCards from "$lib/components/exam-statistics-cards.svelte";
  import ExamKpiStrip from "$lib/components/exam-kpi-strip.svelte";
  import GradeDistributionDotPlot from "$lib/components/grade-distribution-dot-plot.svelte";
  import NameFormatToggle from "$lib/components/name-format-toggle.svelte";
  import StudentSearch from "$lib/components/student-search.svelte";
  import WeightingInfo from "$lib/components/weighting-info.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import * as Sheet from "$lib/components/ui/sheet/index.js";
  import { Textarea } from "$lib/components/ui/textarea/index.js";
  import * as Tooltip from "$lib/components/ui/tooltip/index.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";
  import { ToggleGroup, ToggleGroupItem } from "$lib/components/ui/toggle-group/index.js";
  import ArrowLeftIcon from "@lucide/svelte/icons/arrow-left";
  import CheckIcon from "@lucide/svelte/icons/check";
  import GripVerticalIcon from "@lucide/svelte/icons/grip-vertical";
  import ListPlusIcon from "@lucide/svelte/icons/list-plus";
  import LockIcon from "@lucide/svelte/icons/lock";
  import LockOpenIcon from "@lucide/svelte/icons/lock-open";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import XIcon from "@lucide/svelte/icons/x";

  /** Wählbare Leistungsarten — konfigurierbar (exam_kinds), geladen via listExamKinds. */
  let examKinds = $state<ExamKind[]>([]);
  const assessmentKinds = $derived(examKinds.map((k) => k.name));

  // Notenschlüssel: pro-Leistungs-Schwellen in Prozent; der Nenner für den Prozentwert ist
  // immer die Summe der Aufgaben-Maxima — exams.max_points wird nicht mehr gepflegt.
  // Die Umrechnung in den Notenwert läuft über das Schema der Klasse (overview.scheme).

  // Aktive Klassen für die Auswahlfelder (Dropdowns zeigen nie archivierte Klassen) …
  let classes = $state<Class[]>([]);
  // … und zusätzlich alle Klassen inkl. Archiv, nur für Anzeigename und Archiv-Badge.
  let allClasses = $state<Class[]>([]);
  let subjects = $state<Subject[]>([]);
  let schemes = $state<GradingScheme[]>([]);
  let assessment = $state<Exam | null>(null);
  // true, sobald feststeht, dass es zur ID keine Leistung gibt.
  let assessmentMissing = $state(false);
  // Punkte-Übersicht: Aufgaben als Spalten, Schüler als Zeilen (eine Quelle für Raster, Notenspiegel, Statistik).
  let overview = $state<ExamPointOverview | null>(null);
  // Kennzahl-Spalten der Aufgaben-Tabelle (task_statistics; Zuordnung per Index zur
  // Aufgabenliste). Wird parallel geladen; eigener Fehlerzustand, damit Raster und
  // KPI-Karten bei Fehler funktional bleiben. Die KPI-Karten selbst werden schema-agnostisch
  // aus den vorhandenen Noten berechnet (computeGradeKpis, siehe kpis unten).
  let taskStatistics = $state<TaskStatistics[] | null>(null);
  let statsError = $state<string | null>(null);

  // Durchschnittsleistung (input_mode 'average', Migration 0017): pro Schüler der
  // ungerundete Durchschnitt (list_exam_overview) + alle Einzelnoten (list_exam_grades).
  let avgRows = $state<ExamOverviewRow[]>([]);
  let avgEntries = $state<Grade[]>([]);
  let avgError = $state<string | null>(null);

  // Modal „Einzelnote erfassen“ ( „+“-Button am Zeilenende): Ziel-Schüler + Eingabepuffer.
  let gradeDialogOpen = $state(false);
  let gradeDialogStudentId = $state<number | null>(null);
  let gradeDialogValue = $state("");
  let gradeDialogDate = $state("");
  let gradeDialogNote = $state("");
  let gradeDialogError = $state<string | null>(null);

  // Sammelmodus „Für alle erfassen“: Eingabepuffer je Schüler + die im Sammelmodus bereits
  // erfassten Schüler (diese bekommen kein neues Eingabefeld mehr).
  let batchMode = $state(false);
  let batchDrafts = $state<Record<number, string>>({});
  let batchCaptured = $state<Set<number>>(new Set());

  // Inline-Edit eines Noten-Chips (Klick auf den Chip wird zum Eingabefeld).
  let editingGradeId = $state<number | null>(null);
  let editingGradeValue = $state("");
  // Gesamtnotendurchschnitt der Leistung (Backend: Mittel der grades-Einträge mit dieser exam_id);
  // null = noch keine Note vergeben (Anzeige: Platzhalter „—“).
  let gradeAverage = $state<number | null>(null);
  // Eingabepuffer der Punktezellen, Schlüssel `${student_id}:${task_id}`; leer = nicht eingetragen.
  let drafts = $state<Record<string, string>>({});

  // View/Edit-Mode der Tabelle (rein lokaler UI-Zustand, nichts wird persistiert):
  // false = View-Mode (gesperrte Zeilen readonly), true = gesamte Tabelle entsperrt.
  let editMode = $state(false);

  // ---------- Erfassungs-Pipeline (Suchfeld über dem Punkteraster) ----------

  let searchRef = $state<StudentSearch | null>(null);
  // Hinweis im Suchfeld-Kontext (z. B. „gesperrt“ bei gesperrten Zeilen).
  let searchNotice = $state<string | null>(null);
  // Kurzzeit-Hervorhebung der zuletzt bearbeiteten/gewählten Zeile (ca. 300 ms).
  let highlightStudentId = $state<number | null>(null);
  let highlightTimer: ReturnType<typeof setTimeout> | undefined;

  /** Hebt eine Schülerzeile kurz (300 ms) subtil hervor — Bestätigung nach Auswahl/Zeilenende. */
  function highlightRow(studentId: number) {
    highlightStudentId = studentId;
    clearTimeout(highlightTimer);
    highlightTimer = setTimeout(() => (highlightStudentId = null), 300);
  }

  // Zeilen-Hinweis „zuletzt bearbeitet“ im Punkte-Raster: Rahmen in Akzentfarbe auf der Zeile,
  // die zuletzt per Tab/Enter verlassen wurde (Fokus zurück ins Suchfeld), plus kurzer
  // Bestätigungs-Flash auf Summen-/Notenzelle. Rein visuell — ohne Einfluss auf Fokus-,
  // Speicher- oder Navigationslogik.
  let lastRowHintId = $state<number | null>(null);
  let lastRowHintTimer: ReturnType<typeof setTimeout> | undefined;
  let flashRowId = $state<number | null>(null);
  let flashTimer: ReturnType<typeof setTimeout> | undefined;

  // Timer sauber aufräumen bei Komponentenabbruch/Routenwechsel (kein Leaking).
  $effect(() => {
    return () => {
      clearTimeout(highlightTimer);
      clearTimeout(lastRowHintTimer);
      clearTimeout(flashTimer);
      clearTimeout(exportPulseTimer);
    };
  });

  /** Setzt den Hinweis auf die Zeile und startet den Ablauf-Timer (LAST_ROW_HINT_MS, 0 = aus). */
  function markLastEditedRow(studentId: number) {
    lastRowHintId = studentId;
    flashResultCells(studentId);
    clearTimeout(lastRowHintTimer);
    if (LAST_ROW_HINT_MS > 0) {
      lastRowHintTimer = setTimeout(() => (lastRowHintId = null), LAST_ROW_HINT_MS);
    }
  }

  /** Einmaliger CSS-Flash auf den Ergebniszellen (Σ/Note) — Klasse nach CELL_FLASH_MS entfernt. */
  function flashResultCells(studentId: number) {
    clearTimeout(flashTimer);
    if (flashRowId === studentId) {
      // Dieselbe Zeile erneut: Klasse kurz zurücknehmen, damit die Animation neu startet.
      flashRowId = null;
      requestAnimationFrame(() => {
        flashRowId = studentId;
      });
    } else {
      flashRowId = studentId;
    }
    flashTimer = setTimeout(() => (flashRowId = null), CELL_FLASH_MS);
  }

  /**
   * Globaler Fokus-Listener: Solange der Fokus im Suchfeld (Combobox) oder in einer Zelle
   * der Hinweis-Zeile bleibt, besteht der Hinweis. Wandert der Fokus irgendwohin sonst
   * (andere Zeile, Klick außerhalb, Dialog, anderes Steuerelement), verschwindet er sofort —
   * zusätzlich zum Ablauf-Timer (LAST_ROW_HINT_MS).
   */
  $effect(() => {
    function onFocusIn(event: FocusEvent) {
      if (lastRowHintId === null) return;
      const target = event.target;
      if (!(target instanceof HTMLElement)) return;
      if (target.getAttribute("role") === "combobox") return;
      const ri = Number(target.dataset.row);
      const row = Number.isInteger(ri) ? rows[ri] : undefined;
      if (row && row.student_id === lastRowHintId) return;
      clearTimeout(lastRowHintTimer);
      lastRowHintId = null;
    }
    document.addEventListener("focusin", onFocusIn);
    return () => document.removeEventListener("focusin", onFocusIn);
  });

  /**
   * Auswahl aus dem Suchfeld: gesperrte Zeile -> nur hervorheben + Badge im Suchfeld-Kontext
   * (kein Sprung in die Zelle); sonst Sprung in die erste LEERE Eingabezelle der Zeile
   * (vollständig erfasste Zeile: erste Zelle). Der Fokus bleibt bei gesperrten Zeilen im
   * Suchfeld (das Feld hat ihn durch Enter/Maus bereits).
   */
  function selectStudent(studentId: number) {
    const ri = rows.findIndex((r) => r.student_id === studentId);
    if (ri < 0) return;
    const row = rows[ri];
    if (rowLocked(row)) {
      highlightRow(studentId);
      searchNotice = `„${formatStudentName(row, nameMode)}“ ist gesperrt`;
      return;
    }
    const cells = [
      ...document.querySelectorAll<HTMLInputElement>(`input[data-row="${ri}"][data-col]`),
    ].filter((input) => !input.readOnly && !input.disabled);
    if (cells.length === 0) return;
    const target = cells.find((input) => input.value === "") ?? cells[0];
    target.focus();
    target.select();
  }

  /**
   * Zeilenende (Enter/Tab/Pfeil-rechts in der letzten Zelle der Zeile): Fokus zurück ins
   * geleerte Suchfeld, bearbeitete Zeile kurz hervorheben. Mausklicks außerhalb der Zeile
   * lösen diesen Weg NICHT aus — onRowEnd feuert nur aus dem Keydown-Handler der Zellen.
   */
  function handleRowEnd(el: HTMLElement) {
    const ri = Number(el.dataset.row);
    const row = rows[ri];
    if (row) {
      highlightRow(row.student_id);
      markLastEditedRow(row.student_id);
    }
    searchRef?.clear();
    searchRef?.focus();
  }

  /** Hotkey „/“: fokussiert das Suchfeld von überall auf der Seite (nie aus einem Input heraus). */
  function handleGlobalKeydown(event: KeyboardEvent) {
    if (event.key !== "/") return;
    const active = document.activeElement;
    if (
      active instanceof HTMLElement &&
      (active.tagName === "INPUT" || active.tagName === "TEXTAREA" || active.tagName === "SELECT" || active.isContentEditable)
    ) {
      return;
    }
    event.preventDefault();
    searchRef?.focus();
  }

  let error = $state<string | null>(null);
  // Fehler des Notenschlüssels (inline unter den Eingabefeldern).
  let keyError = $state<string | null>(null);
  // Fehler des Punkte-Rasters (inline über der Tabelle).
  let pointError = $state<string | null>(null);

  // Edit-Dialog (shadcn Dialog) für die Metadaten im Kopf.
  let editOpen = $state(false);
  let editError = $state<string | null>(null);
  let editClassId = $state<number | null>(null);
  let editKind = $state<string>("");
  let editDate = $state("");
  let editTitle = $state("");
  let editWeighting = $state<number | null>(1);
  // Erfassungsmodus (Migration 0008) im Bearbeiten-Dialog; die Bewertungsparameter
  // (max_points, Schwellen) werden dort nicht mehr geändert, sondern im
  // Notenschlüssel-Bereich des Kopfs (siehe key*-Drafts).
  let editInputMode = $state<InputMode>("points");
  // Prozentwirkung der Gewichtung im Kopf (bestehend) und im Edit-Dialog (live, debounced).
  let headerPercent = $state<number | null>(null);
  let editPercent = $state<number | null>(null);
  let percentTimer: ReturnType<typeof setTimeout> | undefined;

  // Notenschlüssel: Eingabepuffer für die Schwellen-Overrides in PROZENT (null =
  // Schema-Default); die Einheit (Prozent/Punkte) ist reine Anzeige in
  // GradeThresholdFields im Kopfbereich. Nenner ist immer die Summe der Aufgaben-Maxima
  // (max_points wird nicht gepflegt).
  let keyGrade1Draft = $state<number | null>(null);
  let keyGrade6Draft = $state<number | null>(null);
  // Welches Schwellenfeld zuletzt eine ungültige Eingabe enthielt.
  let keyThresholdInvalid = $state<"grade1" | "grade6" | null>(null);

  // Notenschlüssel-Panel (neben dem Punkteraster): reiner UI-Zustand, keine Persistenz,
  // initial geschlossen. Wide: aside-Panel (sticky); schmal (matchMedia unter dem
  // Breakpoint): Sheet-Fallback mit demselben Panel-Inhalt (grade-key-panel.svelte).
  let keyPanelOpen = $state(false);
  const KEY_PANEL_BREAKPOINT_PX = 1100;
  let narrowWindow = $state(false);

  // Aufgaben-Dialog (anlegen/bearbeiten) und Lösch-Bestätigung.
  let taskDialogOpen = $state(false);
  let taskDialogMode = $state<"create" | "edit">("create");
  let editingTaskId = $state<number | null>(null);
  let formTaskTitle = $state("");
  let formMaxPoints = $state<number | null>(null);
  let taskDialogError = $state<string | null>(null);
  let taskToDelete = $state<ExamPointOverviewTask | null>(null);
  let deleteTaskError = $state<string | null>(null);
  // Drag-and-Drop-Liste der Aufgaben (lokale Kopie des Server-Stands, siehe dndTasksSync).
  let dndTasks = $state<ExamPointOverviewTask[]>([]);
  let reorderError = $state<string | null>(null);

  // dndTasks folgt dem Server-Stand (overview): initial, nach jedem Reload und als
  // Rollback-Quelle, falls ein Reorder serverseitig abgelehnt wird.
  $effect(() => {
    dndTasks = (overview?.tasks ?? []).map((t) => ({ ...t }));
  });

  // Lösch-Bestätigung der ganzen Leistung (AlertDialog, oben rechts im Kopf).
  let deleteTarget = $state<Exam | null>(null);

  // PDF-Export der Leistungsübersicht: Inline-Status (Erfolg mit Pfad / Fehler) wie auf
  // den Score-Seiten, plus Busy-Zustand für den Button (siehe ExamHeader).
  let exportStatus = $state<ScoreExportStatus | null>(null);
  let exportBusy = $state(false);

  const assessmentId = $derived(Number(page.params.id));

  // Breakpoint-Wächter für das Notenschlüssel-Panel (Sheet-Fallback bei schmalem Fenster).
  $effect(() => {
    const mq = window.matchMedia(`(max-width: ${KEY_PANEL_BREAKPOINT_PX - 1}px)`);
    const update = () => (narrowWindow = mq.matches);
    update();
    mq.addEventListener("change", update);
    return () => mq.removeEventListener("change", update);
  });
  // Panel beim Wechsel der Leistung schließen (assessmentId ist die Route-Dependency).
  $effect(() => {
    void assessmentId;
    keyPanelOpen = false;
  });
  const tasks = $derived(overview?.tasks ?? []);
  // Schülerzeilen im gewählten Namensmodus sortiert (deutsche Collation; Backend-Reihenfolge ist nur ASCII-NOCASE).
  const nameMode = $derived<NameDisplayMode>(appSettings.nameDisplayMode);
  const rows = $derived(sortStudents(overview?.rows ?? [], nameMode));
  // Summe der Aufgaben-Maxima als Vergleichswert zum Notenschlüssel.
  const tasksMaxSum = $derived(tasks.reduce((acc, t) => acc + t.max_points, 0));
  // Nenner für die Summen-Warnung (Bonuspunkte): immer die Summe der Aufgaben-Maxima —
  // gleiche Regel wie bei der Notenberechnung (effektiver Nenner, siehe effective_max_points
  // im Backend; overview.max_points wird nicht mehr gelesen).
  const pointsDenominator = $derived(tasksMaxSum > 0 ? tasksMaxSum : null);
  // Ist die Leistung eine direkte Leistung (Note direkt im Raster, Migration 0008)?
  const isDirect = $derived(assessment?.input_mode === "direct");
  // Ist die Leistung eine Durchschnittsleistung (mündliche Einzelnoten, Migration 0017)?
  const isAverage = $derived(assessment?.input_mode === "average");
  // Schülerzeilen der Durchschnittsleistung, sortiert wie das Punkte-Raster.
  const avgRowsSorted = $derived(sortStudents(avgRows, nameMode));
  // Einträge je Schüler für die Listenansicht.
  const avgEntriesByStudent = $derived.by(() => {
    const map = new Map<number, Grade[]>();
    for (const g of avgEntries) {
      const list = map.get(g.student_id) ?? [];
      list.push(g);
      map.set(g.student_id, list);
    }
    return map;
  });
  // Im Sammelmodus offene Schüler (noch nicht im Sammelmodus erfasst), in Tabellenreihenfolge.
  const batchOpenIds = $derived(
    batchMode
      ? avgRowsSorted.filter((r) => !batchCaptured.has(r.student_id)).map((r) => r.student_id)
      : [],
  );
  // Effektive Schwellentabelle der Leistung (pro-Leistungs-Overrides bei 'points', für
  // BEIDE Schema-Kinds — die Feldnamen grade1_from/grade6_upto sind historisch und meinen
  // die Best/Worst-Anker „Beste Note ab X %“ / „Schlechteste Note bis Y %“).
  const effectiveSchemeThresholds = $derived(
    overview
      ? effectiveThresholds(overview.scheme, overview.grade1_from, overview.grade6_upto)
      : [],
  );
  // Effektive Benotungsschwellen („Beste Note ab X %“, „Schlechteste Note bis Y %“) für
  // Anzeige/Dialog-Vorbelegung — für BEIDE Schema-Kinds (Reihenfolge kind-abhängig,
  // beste Stufe zuerst, siehe bestWorstValues).
  const effectiveBoundaries = $derived(
    overview
      ? effectiveGradeThresholdsLocal(overview.scheme, overview.grade1_from, overview.grade6_upto)
      : null,
  );
  /** Klasse des Edit-Dialogs und daraus abgeleitetes Fach (Migration 0010: Fach folgt aus der Klasse). */
  const editClass = $derived(classes.find((c) => c.id === editClassId) ?? null);
  const editSubject = $derived(
    editClass ? subjects.find((s) => s.id === editClass.subject_id) ?? null : null,
  );

  const inputModeOptions: { value: InputMode; label: string }[] = [
    { value: "points", label: "Berechnete Leistung (aus Punkten)" },
    { value: "direct", label: "Einfache Leistung (Note direkt)" },
    { value: "average", label: "Durchschnittsleistung (mündliche Einzelnoten)" },
  ];

  // Notenspiegel: Verteilung der berechneten Noten über die Werte des Schemas
  // (beste zuerst: grade -> Wert aufsteigend, points -> Wert absteigend).
  const gradeBuckets = $derived.by(() => {
    const o = overview;
    if (!o) return [] as { grade: number; label: string; count: number }[];
    const values = [...o.scheme.thresholds.map((t) => t.value)].sort((a, b) =>
      o.scheme.kind === "grade" ? a - b : b - a,
    );
    return values.map((g) => ({
      grade: g,
      label: formatSchemeValue(o.scheme.kind, g),
      count: o.rows.filter((r) => r.grade !== null && Math.abs(r.grade - g) < 1e-9).length,
    }));
  });
  const maxBucketCount = $derived(Math.max(1, ...gradeBuckets.map((b) => b.count)));
  const mitgeschrieben = $derived(overview?.rows.filter((r) => r.grade !== null).length ?? 0);

  // KPI-Block: schema-agnostisch aus den vorhandenen Noten berechnet (computeGradeKpis) —
  // Ø/Median/Quote/sd numerisch aus der Notenliste, Fortschritt = Zeilen mit Note.
  // Notenquelle je Erfassungsmodus: 'points' -> Zeilen der Punkte-Übersicht (r.grade —
  // dieselbe Quelle wie „Mitgeschrieben“ und affectedGrades), 'average'/'direct' -> die
  // grades-Zeilen der Leistung (avgEntries). Damit laufen KPIs und Fortschritt nie auseinander.
  const kpiGrades = $derived(
    assessment?.input_mode === "points"
      ? (overview?.rows ?? []).map((r) => r.grade)
      : avgEntries.map((g) => g.value),
  );
  const kpis = $derived(
    overview
      ? computeGradeKpis(
          kpiGrades,
          overview.scheme,
          effectiveSchemeThresholds,
          overview.rows.length,
          appSettings.passFallbackPercent,
        )
      : null,
  );
  // Trennschärfe erst ab etwa 10 erfassten Schülern aussagekräftig — Kriterium ist der
  // Erfassungsstand der Arbeit (kpis.recorded), keine eigene Zähllogik.
  const fewRecorded = $derived(kpis !== null && kpis.recorded < 10);

  // ---------- Vollständigkeit der Leistung (gemeinsame Basis für Toast + Export-Button) ----------

  // Vollständig ⇔ für jeden Schüler der Klasse ein Wert erfasst (total > 0 && recorded === total).
  // Gleiche Datenbasis wie die KPI-Karten (recorded/total): bei 'points' die vollständigen
  // Zeilen der Punkte-Übersicht (isRowComplete — reine Wert-Vollständigkeit, bewusst unabhängig
  // von row_state „locked“), bei 'average'/'direct' die Schüler mit grades-Zeile der Leistung.
  // Rein reaktiv: fällt zurück, wenn ein Wert entfernt oder ein Schüler hinzugefügt wird.
  const completeness = $derived.by(() => {
    const o = overview;
    const total = o?.rows.length ?? 0;
    let recorded = 0;
    if (assessment?.input_mode === "points") {
      recorded = (o?.rows ?? []).filter((r) => isRowComplete(r)).length;
    } else {
      recorded = new Set(avgEntries.map((g) => g.student_id)).size;
    }
    return { recorded, total };
  });
  const assessmentComplete = $derived(
    completeness.total > 0 && completeness.recorded === completeness.total,
  );

  // Einmal-Pulse auf dem Export-Button beim Übergang zu „vollständig“ (State-Weiche, Dauer
  // 1600 ms passend zu export-ready-pulse in exam-header.svelte; kein dauerhaftes Pulsieren).
  const EXPORT_PULSE_MS = 1600;
  let exportPulse = $state(false);
  let exportPulseTimer: ReturnType<typeof setTimeout> | undefined;

  /**
   * Vergleich des Vollständigkeitszustands vor/nach einem Speichervorgang: feuert den
   * Vollständigkeits-Toast genau einmal beim Übergang „unvollständig → vollständig“
   * (beim erneuten Übergang nach einem Rückfall erneut; nie beim Seitenladen, da der
   * Aufruf nur aus den Speicherpfaden heraus erfolgt). Eine laufende Fehlermeldung im
   * Toast hat Vorrang — dann wird kein Info-Toast ausgelöst.
   */
  function notifyCompletenessTransition(wasComplete: boolean) {
    if (wasComplete || !assessmentComplete) return;
    // Pulse über State-Weiche neu starten (Klasse kurz entfernen, dann wieder setzen).
    exportPulse = false;
    requestAnimationFrame(() => {
      exportPulse = true;
    });
    clearTimeout(exportPulseTimer);
    exportPulseTimer = setTimeout(() => (exportPulse = false), EXPORT_PULSE_MS);
    if (currentToast() !== null && currentToastKind() === "error") return;
    showToast(
      assessment?.input_mode === "points"
        ? "Alle Punkte erfasst. Diese Leistung kann jetzt als PDF exportiert werden."
        : "Alle Noten erfasst. Diese Leistung kann jetzt als PDF exportiert werden.",
      "info",
    );
  }

  // Darstellungsmodus des Notenspiegels: Balkendiagramm (Standard beim Laden) oder Dot-Plot.
  // Reiner UI-Zustand — bewusst nicht persistiert (kein localStorage).
  let spiegelView = $state("bars");

  // Mindesthöhe der Notenspiegel-Card: Beide Spalten des oberen Blocks werden gleich hoch
  // gestreckt (das höhere Panel bestimmt die Höhe); die Card ist nie kleiner als dieser
  // Wert (konfigurierbar als Konstante).
  const SPIEGEL_CARD_HEIGHT_PX = 300;

  // X-Achse BEIDER Notenspiegel-Darstellungen wird aus dem aktiven Schema abgeleitet
  // (distributionAxis: min/max/step/kind, Reihenfolge „beste zuerst“, Zählung je Stufe,
  // failing-Flags an der Bestehensgrenze, Achsenbeschriftung) — keine hartkodierte 1..6/0,25-Achse.
  const spiegelAxis = $derived(
    overview
      ? distributionAxis(
          overview.scheme,
          effectiveSchemeThresholds,
          gradeBuckets,
          appSettings.passFallbackPercent,
        )
      : null,
  );

  // Vom Löschen der Leistung betroffene Datensätze, direkt aus den geladenen Detaildaten
  // (overview) abgeleitet — keine zusätzliche Query nötig. Noten mit exam_id entstehen genau
  // dann, wenn alle Aufgabenpunkte vorliegen (r.grade !== null).
  const affectedGrades = $derived(overview?.rows.filter((r) => r.grade !== null).length ?? null);
  const affectedTaskPoints = $derived(
    overview?.rows.reduce((acc, r) => acc + r.points.filter((p) => p !== null).length, 0) ?? null,
  );

  // Eine Zeile der Notenschlüssel-Tabelle: Typ GradeKeyTableRow aus
  // grade-key-table.svelte (eine Quelle für Kompaktzeilen-HoverCard und Panel).

  // Notenschlüssel-Tabelle: die effektiven Schwellen (beste Note zuerst) je Notenschritt.
  // Punkte-Spalte = Prozent × Summe der Aufgaben-Maxima — nur Anzeige, keine Neuberechnung
  // der Notenformel; Schüler-Spalte zählt die vorhandenen grades-Zeilen (0,25-stufig).
  const thresholdTableRows = $derived.by((): GradeKeyTableRow[] => {
    const o = overview;
    if (!o) return [];
    const sorted = [...effectiveSchemeThresholds].sort((a, b) =>
      o.scheme.kind === "grade" ? a.value - b.value : b.value - a.value,
    );
    return sorted.map((t, i) => ({
      label: formatSchemeValue(o.scheme.kind, t.value),
      minPercent: t.min_percent,
      points: (t.min_percent / 100) * tasksMaxSum,
      isLast: i === sorted.length - 1,
      students: gradeBuckets.find((b) => b.grade === t.value)?.count ?? 0,
    }));
  });

  // Erläuterung im Info-Tooltip der Kompaktzeile (ersetzt den bisherigen Erklärtext unter
  // der Tabelle). Schema-abhängig: beste/schlechteste Stufe und Schrittraster kommen aus
  // dem Schema; die Linearisierung der Schwellen gilt für BEIDE Schema-Kinds (Overrides
  // sind für beide freigeschaltet). Die Grenzen sind im Notenschlüssel-Panel änderbar.
  const keyExplanation = $derived.by(() => {
    const o = overview;
    if (!o || !effectiveBoundaries) return "";
    const [bestValue, worstValue] = bestWorstValues(
      o.scheme.kind,
      o.scheme.min_value,
      o.scheme.max_value,
    );
    const best = formatSchemeValue(o.scheme.kind, bestValue);
    const worst = formatSchemeValue(o.scheme.kind, worstValue);
    return `Der Notenwert wird linear aus der Punktesumme berechnet: ${best} ab ${formatNumDe(effectiveBoundaries[0])} %, ${worst} bis ${formatNumDe(effectiveBoundaries[1])} %. Zwischenwerte in ${formatNumDe(o.scheme.step)}-Schritten. Grenzen sind direkt im Notenschlüssel-Panel änderbar.`;
  });

  // Mapping zwischen den number|null-IDs und den string-Werten der Selects (UI-Grenze).
  function idToValue(id: number | null): string {
    return id === null ? "" : String(id);
  }

  function todayIso(): string {
    const now = new Date();
    const month = String(now.getMonth() + 1).padStart(2, "0");
    const day = String(now.getDate()).padStart(2, "0");
    return `${now.getFullYear()}-${month}-${day}`;
  }

  function valueToId(value: string): number | null {
    return value === "" ? null : Number(value);
  }

  function className(id: number): string {
    return allClasses.find((c) => c.id === id)?.name ?? classes.find((c) => c.id === id)?.name ?? "—";
  }

  /** Klassen-Label mit Fachname (Klassennamen sind nicht eindeutig, Migration 0024) —
   *  nutzt die bereits geladene Fächerliste, keine zusätzliche Abfrage. */
  function classLabel(c: Class): string {
    const subject = subjects.find((s) => s.id === c.subject_id)?.name;
    return subject ? `${c.name} · ${subject}` : c.name;
  }

  /** Klasse der Leistung archiviert? (Badge im Kopf; die Leistung bleibt über das Archiv erreichbar.) */
  const assessmentClassArchived = $derived(
    allClasses.find((c) => c.id === assessment?.class_id)?.archived ?? false,
  );

  function subjectName(id: number): string {
    return subjects.find((s) => s.id === id)?.name ?? "—";
  }

  /** Dezimalzahl mit deutschem Komma, auf 4 Nachkommastellen gerundet (keine Float-Artefakte). */
  function formatNum(n: number): string {
    return String(Math.round(n * 10000) / 10000).replace(".", ",");
  }

  /** Wert gemäß dem Schema der Klasse formatieren (Noten/Punkte); „–“ bei null. */
  function formatGrade(g: number | null): string {
    return formatSchemeValue(overview?.scheme.kind ?? "grade", g);
  }

  /**
   * Farbklasse für einen Notenwert gemäß dem Schema der Klasse (grün = gut bis rot = schlecht).
   * null = keine Färbung (fehlende Note oder Toggle in den Einstellungen aus). Nur für echte
   * Schema-Werte (berechnete Noten) — nicht für rohe Punktzahlen/Summen.
   */
  function gradeColorClass(g: number | null): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorClass(g, overview?.scheme ?? null);
  }

  /** Solide Balkenfarbe (Notenspiegel) für einen Schema-Wert; null -> Standardfarbe (bg-primary). */
  function gradeBarClass(g: number | null): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorBarClass(g, overview?.scheme ?? null);
  }

  /** Ungerundeter Durchschnittswert mit genau zwei Dezimalstellen, deutsche Formatierung (z. B. „1,83“). */
  function formatAvg2(n: number): string {
    return n.toLocaleString("de-DE", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  }

  /**
   * Prozentwirkung einer Gewichtung im Kontext Klasse+Fach des Edit-Dialogs debounced
   * abrufen (replaceWeight = bisherige Gewichtung der Leistung, damit sie ersetzt statt
   * doppelt gezählt wird).
   */
  function scheduleEditPercent() {
    const current = assessment;
    const w = editWeighting;
    clearTimeout(percentTimer);
    if (!current || w === null || !Number.isFinite(w) || w <= 0) {
      editPercent = null;
      return;
    }
    percentTimer = setTimeout(() => {
      void (async () => {
        try {
          editPercent = await weightPercent(
            current.class_id,
            w,
            null,
            current.weighting,
          );
        } catch {
          editPercent = null;
        }
      })();
    }, 200);
  }

  function assessmentLabel(e: Exam): string {
    const title = e.title ? ` — ${e.title}` : "";
    return `${formatDate(e.date)} — ${e.kind}${title}`;
  }

  // Quick-Erfassung „Korrekturzeit" (Sheet) für die angezeigte Leistung.
  let timeSheetOpen = $state(false);

  function openTimeSheet() {
    if (assessment) timeSheetOpen = true;
  }

  /** Effektive Grenzen gespiegelt zu effective_grade_thresholds in grading.rs. */
  function effectiveGradeThresholdsLocal(
    scheme: GradingScheme,
    grade1From: number | null,
    grade6Upto: number | null,
  ): [number, number] {
    const [d1, d6] = schemeGradeBoundaries(scheme);
    return [
      grade1From !== null && Number.isFinite(grade1From) ? grade1From : d1,
      grade6Upto !== null && Number.isFinite(grade6Upto) ? grade6Upto : d6,
    ];
  }

  /**
   * Notenwert aus der Punktsumme — gespiegelt zu scheme_value_for_sum_thresholds in
   * src-tauri/src/commands/mod.rs: Prozentanteil (Summe / Nenner) -> Wert über die
   * EFFEKTIVE Schwellentabelle (overview.scheme + pro-Leistungs-Overrides bei 'points',
   * für beide Schema-Kinds).
   * Nenner ist immer die Summe der Aufgaben-Maxima (tasksMaxSum).
   */
  function schemeValueForSumLocal(sum: number): number | null {
    const o = overview;
    if (!o) return null;
    return schemeValueForSumThresholds(o.scheme, effectiveSchemeThresholds, sum, tasksMaxSum);
  }

  /** Parst eine Punkte-Eingabe: leer -> null (Eintrag entfernen), sonst Zahl; ungültig -> error. */
  function parsePointsInput(raw: string): { value: number | null } | { error: true } {
    if (raw === "") return { value: null };
    const n = Number(raw.replace(",", "."));
    if (!Number.isFinite(n)) return { error: true };
    return { value: n };
  }

  /** true, wenn die Zelle das Maximum der Aufgabe überschreitet (Bonuspunkte -> Warnung). */
  function cellOverMax(row: ExamPointOverviewRow, taskIndex: number): boolean {
    const p = row.points[taskIndex];
    const task = tasks[taskIndex];
    return p !== null && task !== undefined && p > task.max_points;
  }

  /** true, wenn die Punktsumme die Summe der Aufgaben-Maxima überschreitet (Bonuspunkte -> Warnung). */
  function sumOverMax(row: ExamPointOverviewRow): boolean {
    return row.sum !== null && pointsDenominator !== null && row.sum > pointsDenominator;
  }

  /** Irgendeine Zelle/Summe über dem Maximum? Steuert den Summen-Hinweis unter dem Raster. */
  const anyOverMax = $derived(
    rows.some((r) => sumOverMax(r) || tasks.some((_, i) => cellOverMax(r, i))),
  );

  // Staleness-Guard: nur die zuletzt gestartete Ladung darf State schreiben.
  let loadSeq = 0;

  // Alle Daten zur Leistung der Route nachladen. Abhängigkeit: assessmentId.
  $effect(() => {
    void reload(assessmentId);
  });

  async function reload(id: number) {
    const seq = ++loadSeq;
    if (!Number.isFinite(id)) {
      assessment = null;
      assessmentMissing = true;
      overview = null;
      gradeAverage = null;
      taskStatistics = null;
      statsError = null;
      return;
    }
    try {
      // listExams mit includeArchived: Leistungen archivierter Klassen müssen über das
      // Archiv auflösbar bleiben; die Klassenauswahl für Dropdowns bleibt auf aktive beschränkt.
      const [
        loadedClasses,
        loadedAllClasses,
        loadedSubjects,
        loadedSchemes,
        loadedKinds,
        loadedAssessments,
      ] = await Promise.all([
        listClasses(),
        listClasses(true),
        listSubjects(),
        listGradingSchemes(),
        listExamKinds(),
        listExams(null, null, true),
      ]);
      if (seq !== loadSeq) return;
      classes = loadedClasses;
      allClasses = loadedAllClasses;
      subjects = loadedSubjects;
      schemes = loadedSchemes;
      examKinds = loadedKinds;
      const found = loadedAssessments.find((e) => e.id === id) ?? null;
      assessment = found;
      assessmentMissing = found === null;
      if (found === null) {
        overview = null;
        gradeAverage = null;
        taskStatistics = null;
        statsError = null;
        return;
      }
      syncThresholdDrafts(found);
      const loadedOverview = await examPointOverview(found.id);
      if (seq !== loadSeq) return;
      overview = loadedOverview;
      rebuildDrafts();
      // Durchschnittsleistung: Durchschnitt je Schüler + alle Einzelnoten laden.
      // Bei 'direct' genügt die reine Notenliste (avgEntries) als KPI-Notenquelle —
      // die Punkte-Übersicht (overview) liefert dort keine Noten je Zeile.
      if (found.input_mode === "average") {
        const [loadedAvgRows, loadedAvgEntries] = await Promise.all([
          listExamOverview(found.id),
          listExamGrades(found.id),
        ]);
        if (seq !== loadSeq) return;
        avgRows = loadedAvgRows;
        avgEntries = loadedAvgEntries;
        avgError = null;
        batchMode = false;
        batchDrafts = {};
        batchCaptured = new Set();
        editingGradeId = null;
      } else if (found.input_mode === "direct") {
        avgRows = [];
        avgEntries = await listExamGrades(found.id);
        avgError = null;
      } else {
        avgRows = [];
        avgEntries = [];
      }
      // Jede (Neu-)Ladung startet im View-Mode; der Edit-Mode ist reiner UI-Zustand.
      editMode = false;
      // Kennzahl-Spalten der Aufgaben-Tabelle parallel zu den übrigen Kennzahlen laden
      // (task_statistics in einem Promise.all — keine sequentiellen Waterfalls). Eigener
      // Fehlerzustand: bei Fehler bleiben Punkte-Raster und KPI-Karten funktional,
      // die Kennzahl-Spalten zeigen dann „–“ plus Hinweistext.
      statsError = null;
      const [statsResult, loadedGradeAverage, loadedHeaderPercent] = await Promise.all([
        getTaskStatistics(found.id).then(
          (tasks) => ({ ok: true as const, tasks }),
          (e) => ({ ok: false as const, message: errorMessage(e) }),
        ),
        // Gesamtnotendurchschnitt der Leistung (grades mit dieser exam_id, Backend-Rechnung).
        examGradeAverage(found.id).catch(() => null),
        // Prozentwirkung der Gewichtung im Kopf (bestehende Gewichtung ersetzt sich selbst).
        weightPercent(found.class_id, found.weighting, null, found.weighting).catch(() => null),
      ]);
      if (seq !== loadSeq) return;
      if (statsResult.ok) {
        taskStatistics = statsResult.tasks;
      } else {
        taskStatistics = null;
        statsError = statsResult.message;
      }
      gradeAverage = loadedGradeAverage;
      headerPercent = loadedHeaderPercent;
      error = null;
    } catch (e) {
      if (seq !== loadSeq) return;
      error = errorMessage(e);
    }
  }

  // ---------- Kopf: Edit-Dialog ----------

  /** Klasse im Edit-Dialog gewechselt. */
  function handleEditClassChange(value: string) {
    editClassId = valueToId(value);
  }

  function openEditDialog() {
    const current = assessment;
    if (!current) return;
    editClassId = current.class_id;
    editKind = current.kind;
    editDate = current.date;
    editTitle = current.title ?? "";
    editWeighting = current.weighting;
    editInputMode = current.input_mode;
    editError = null;
    editPercent = null;
    scheduleEditPercent();
    editOpen = true;
  }

  async function handleUpdate(event: SubmitEvent) {
    event.preventDefault();
    const current = assessment;
    const classId = editClassId;
    if (!current || classId === null) {
      editError = "Bitte eine Klasse auswählen.";
      return;
    }
    try {
      await updateExam(current.id, {
        classId,
        date: editDate,
        kind: editKind,
        title: editTitle.trim() || null,
        weighting: editWeighting,
        // Bewertungsparameter werden hier nicht geändert — die Schwellen liegen im
        // Kopfbereich. Nenner ist immer die Summe der Aufgaben-Maxima, daher
        // max_points = null; bei 'direct' setzt das Backend ohnehin null.
        maxPoints: null,
        inputMode: editInputMode,
        grade1From: current.grade1_from,
        grade6Upto: current.grade6_upto,
      });
      editOpen = false;
      await reload(assessmentId);
    } catch (e) {
      editError = errorMessage(e);
    }
  }

  // ---------- Durchschnittsleistung: mündliche Einzelnoten (input_mode 'average') ----------

  /** Einzelnote lokal in avgEntries einsortieren (chronologisch aufsteigend wie list_exam_grades). */
  function insertAvgEntry(entry: Grade) {
    const list = [...(avgEntriesByStudent.get(entry.student_id) ?? []), entry];
    list.sort((a, b) => a.date.localeCompare(b.date) || a.id - b.id);
    avgEntries = [...avgEntries.filter((g) => g.student_id !== entry.student_id), ...list];
  }

  /** Durchschnitts-Zeile eines Schülers lokal aus dessen Einzelnoten neu berechnen (kein Reload nötig). */
  function recomputeAvgRow(studentId: number) {
    const values = (avgEntriesByStudent.get(studentId) ?? []).map((g) => g.value);
    const raw = values.length > 0 ? values.reduce((a, b) => a + b, 0) / values.length : null;
    avgRows = avgRows.map((r) =>
      r.student_id === studentId
        ? { ...r, value: raw, average: raw === null ? null : { raw, n_grades: values.length } }
        : r,
    );
  }

  /** Gesamtnotendurchschnitt der Leistung nach einer Änderung neu laden (Backend-Rechnung). */
  async function refreshGradeAverage() {
    gradeAverage = await examGradeAverage(assessmentId).catch(() => gradeAverage);
  }

  /** Öffnet das Modal „Einzelnote erfassen“ für einen Schüler (Datum default = heute). */
  function openGradeDialog(studentId: number) {
    gradeDialogStudentId = studentId;
    gradeDialogValue = "";
    gradeDialogDate = todayIso();
    gradeDialogNote = "";
    gradeDialogError = null;
    gradeDialogOpen = true;
  }

  /** Bestätigt das Modal: Note (Pflicht) wird über add_grade gespeichert, Modal schließt. */
  async function handleGradeDialogSubmit(event: SubmitEvent) {
    event.preventDefault();
    const current = assessment;
    const studentId = gradeDialogStudentId;
    if (!current || studentId === null) return;
    const raw = gradeDialogValue.trim();
    const scheme = overview?.scheme;
    const value = raw === "" ? null : scheme ? parseSchemeValueInput(raw, scheme) : null;
    if (value === null) {
      gradeDialogError =
        raw === ""
          ? "Bitte eine Note eingeben."
          : scheme
            ? schemeValueError(scheme)
            : "Notenwert ist ungültig.";
      return;
    }
    const date = gradeDialogDate.trim() || todayIso();
    const note = gradeDialogNote.trim();
    // Vollständigkeitszustand VOR dem Speichern merken (Toast nur beim Übergang, nie beim Laden).
    const wasComplete = assessmentComplete;
    try {
      const entry = await addGrade(current.id, studentId, value, date, note === "" ? null : note);
      gradeDialogOpen = false;
      avgError = null;
      error = null;
      insertAvgEntry(entry);
      recomputeAvgRow(studentId);
      notifyCompletenessTransition(wasComplete);
      await refreshGradeAverage();
    } catch (e) {
      gradeDialogError = errorMessage(e);
    }
  }

  /** Löscht eine mündliche Einzelnote (delete_grade) und aktualisiert die Anzeige lokal. */
  async function handleDeleteAvgGrade(gradeId: number) {
    try {
      await deleteGrade(gradeId);
      const entry = avgEntries.find((g) => g.id === gradeId);
      avgEntries = avgEntries.filter((g) => g.id !== gradeId);
      if (entry) recomputeAvgRow(entry.student_id);
      if (editingGradeId === gradeId) editingGradeId = null;
      avgError = null;
      await refreshGradeAverage();
    } catch (e) {
      avgError = errorMessage(e);
    }
  }

  // ---------- Inline-Edit eines Noten-Chips (update_grade) ----------

  /** Chip-Klick: Chip wird zum kleinen Eingabefeld mit dem aktuellen Wert. */
  function startEditGrade(entry: Grade) {
    editingGradeId = entry.id;
    editingGradeValue = formatGrade(entry.value);
  }

  /** Speichert den Inline-Edit über update_grade; blur oder Enter bestätigt, Escape bricht ab. */
  async function commitEditGrade(entry: Grade) {
    editingGradeId = null;
    const raw = editingGradeValue.trim();
    if (raw === "") return;
    const scheme = overview?.scheme;
    const value = scheme ? parseSchemeValueInput(raw, scheme) : null;
    if (value === null) {
      avgError = scheme ? schemeValueError(scheme) : "Notenwert ist ungültig.";
      return;
    }
    if (value === entry.value) return;
    try {
      const updated = await updateGrade(entry.id, value);
      avgEntries = avgEntries.map((g) => (g.id === entry.id ? updated : g));
      recomputeAvgRow(entry.student_id);
      avgError = null;
      error = null;
      await refreshGradeAverage();
    } catch (e) {
      avgError = errorMessage(e);
    }
  }

  function handleEditGradeKeydown(event: KeyboardEvent, entry: Grade) {
    if (event.key === "Enter") {
      event.preventDefault();
      void commitEditGrade(entry);
    } else if (event.key === "Escape") {
      event.preventDefault();
      editingGradeId = null;
    }
  }

  // ---------- Sammelmodus „Für alle erfassen“ ----------

  /** Startet den Sammelmodus und fokussiert das erste offene Eingabefeld. */
  function startBatchMode() {
    batchMode = true;
    batchDrafts = {};
    batchCaptured = new Set();
    avgError = null;
    queueMicrotask(() => focusBatchInput(batchOpenIds[0] ?? null));
  }

  /** Beendet den Sammelmodus (Fertig-Button oder letzter offener Schüler). */
  function endBatchMode() {
    batchMode = false;
    batchDrafts = {};
    batchCaptured = new Set();
  }

  function focusBatchInput(studentId: number | null) {
    if (studentId === null) return;
    document.querySelector<HTMLInputElement>(`input[data-batch-student="${studentId}"]`)?.focus();
  }

  /** Speichert die Sammelmodus-Note eines Schülers (Datum = heute, Notiz = leer); true = gespeichert. */
  async function saveBatchGrade(studentId: number): Promise<boolean> {
    const current = assessment;
    if (!current) return false;
    const raw = (batchDrafts[studentId] ?? "").trim();
    if (raw === "") return false;
    const scheme = overview?.scheme;
    const value = scheme ? parseSchemeValueInput(raw, scheme) : null;
    if (value === null) {
      avgError = scheme ? schemeValueError(scheme) : "Notenwert ist ungültig.";
      return false;
    }
    // Vollständigkeitszustand VOR dem Speichern merken (Toast nur beim Übergang, nie beim Laden).
    const wasComplete = assessmentComplete;
    try {
      const entry = await addGrade(current.id, studentId, value, todayIso(), null);
      batchCaptured = new Set(batchCaptured).add(studentId);
      batchDrafts = { ...batchDrafts, [studentId]: "" };
      avgError = null;
      error = null;
      insertAvgEntry(entry);
      recomputeAvgRow(studentId);
      notifyCompletenessTransition(wasComplete);
      await refreshGradeAverage();
      return true;
    } catch (e) {
      avgError = errorMessage(e);
      return false;
    }
  }

  /** blur im Sammelmodus: Note speichern, Feld sperrt sich (wird zum Chip). */
  async function handleBatchBlur(studentId: number) {
    if (!batchMode || batchCaptured.has(studentId)) return;
    const saved = await saveBatchGrade(studentId);
    // Nach dem letzten offenen Schüler (keiner mehr übrig) endet der Sammelmodus automatisch.
    if (saved && batchOpenIds.length === 0) endBatchMode();
  }

  /** Enter im Sammelmodus: speichern und ins Eingabefeld der nächsten offenen Zeile springen. */
  async function handleBatchKeydown(event: KeyboardEvent, studentId: number) {
    if (event.key !== "Enter") return;
    event.preventDefault();
    if (!batchMode || batchCaptured.has(studentId)) return;
    // Nächstes offenes Feld VOR dem Speichern bestimmen — danach ist der Schüler bereits
    // in batchCaptured und steht nicht mehr in batchOpenIds.
    const openIds = [...batchOpenIds];
    const nextId = openIds[openIds.indexOf(studentId) + 1] ?? null;
    const saved = await saveBatchGrade(studentId);
    if (!saved) return;
    if (batchOpenIds.length === 0) {
      endBatchMode();
    } else {
      focusBatchInput(nextId);
    }
  }

  // ---------- Notenschlüssel ----------

  /** Schwellen-Entwürfe aus der Leistung vorbelegen: gespeicherter Override, sonst
   *  Schema-Default der Klasse (effektive Werte). Für BEIDE Schema-Kinds — die
   *  Feldnamen grade1_from/grade6_upto meinen die Best/Worst-Anker (historisch). */
  function syncThresholdDrafts(e: Exam) {
    const scheme =
      schemes.find(
        (s) => s.id === allClasses.find((c) => c.id === e.class_id)?.grading_scheme_id,
      ) ?? null;
    if (scheme) {
      const [d1, d6] = schemeGradeBoundaries(scheme);
      keyGrade1Draft = e.grade1_from ?? d1;
      keyGrade6Draft = e.grade6_upto ?? d6;
    } else {
      keyGrade1Draft = null;
      keyGrade6Draft = null;
    }
    keyThresholdInvalid = null;
  }

  function resetThresholdDrafts() {
    const current = assessment;
    if (!current) return;
    syncThresholdDrafts(current);
  }

  /** Speichert die Schwellen („Beste Note ab“ / „Schlechteste Note bis“) per onBlur der
   *  Inline-Felder (leer = Schema-Default). Idempotent: unveränderte effektive Werte lösen
   *  keinen Schreibzugriff aus. Speichert über updateExam (wie der Bearbeiten-Dialog) —
   *  das Backend berechnet die Noten in derselben Transaktion neu. Gilt für BEIDE
   *  Schema-Kinds (Backend-Freischaltung aus Session 1; Feldnamen historisch). */
  async function handleThresholdCommit() {
    const current = assessment;
    const o = overview;
    if (!current || !o) return;
    if (keyThresholdInvalid === "grade1") {
      keyError = "„Beste Note ab“ muss eine Zahl zwischen 0 und 100 sein (im Punkt-Modus: 0 bis Summe der Aufgaben-Maxima).";
      resetThresholdDrafts();
      return;
    }
    if (keyThresholdInvalid === "grade6") {
      keyError = "„Schlechteste Note bis“ muss eine Zahl zwischen 0 und 100 sein (im Punkt-Modus: 0 bis Summe der Aufgaben-Maxima).";
      resetThresholdDrafts();
      return;
    }
    const invalidRange = (v: number | null) =>
      v !== null && (!Number.isFinite(v) || v < 0 || v > 100);
    if (invalidRange(keyGrade1Draft) || invalidRange(keyGrade6Draft)) {
      keyError = "Schwellen müssen zwischen 0 und 100 Prozent liegen.";
      resetThresholdDrafts();
      return;
    }
    // Leer (null) = Schema-Default; Vergleich auf effektiver Ebene, damit eine Anzeige
    // des Defaults nicht als Änderung gewertet wird.
    const [d1, d6] = schemeGradeBoundaries(o.scheme);
    const unchanged =
      (keyGrade1Draft ?? d1) === (current.grade1_from ?? d1) &&
      (keyGrade6Draft ?? d6) === (current.grade6_upto ?? d6);
    if (unchanged) {
      resetThresholdDrafts();
      keyError = null;
      return;
    }
    try {
      await updateExam(current.id, {
        classId: current.class_id,
        date: current.date,
        kind: current.kind,
        title: current.title,
        weighting: current.weighting,
        // Nenner ist immer die Summe der Aufgaben-Maxima — max_points bleibt null.
        maxPoints: null,
        inputMode: current.input_mode,
        grade1From: keyGrade1Draft,
        grade6Upto: keyGrade6Draft,
      });
      keyError = null;
      error = null;
      await reload(assessmentId);
    } catch (e) {
      keyError = errorMessage(e);
      resetThresholdDrafts();
    }
  }

  // ---------- Aufgaben ----------

  function openCreateTaskDialog() {
    taskDialogMode = "create";
    editingTaskId = null;
    formTaskTitle = "";
    formMaxPoints = null;
    taskDialogError = null;
    taskDialogOpen = true;
  }

  function openEditTaskDialog(task: ExamPointOverviewTask) {
    taskDialogMode = "edit";
    editingTaskId = task.id;
    formTaskTitle = task.title ?? "";
    formMaxPoints = task.max_points;
    taskDialogError = null;
    taskDialogOpen = true;
  }

  async function handleTaskSubmit(event: SubmitEvent) {
    event.preventDefault();
    const current = assessment;
    const maxPoints = formMaxPoints;
    if (!current) return;
    if (maxPoints === null || !Number.isFinite(maxPoints) || maxPoints <= 0) {
      taskDialogError = "Bitte eine positive Maximalpunktzahl eingeben.";
      return;
    }
    // Die Nr wird serverseitig vergeben (add) bzw. nur per Drag-and-Drop geändert (reorder).
    const title = formTaskTitle.trim() || null;
    try {
      if (taskDialogMode === "create") {
        await addExamTask(current.id, title, maxPoints);
      } else if (editingTaskId !== null) {
        await updateExamTask(editingTaskId, title, maxPoints);
      }
      taskDialogOpen = false;
      await reload(assessmentId);
    } catch (e) {
      taskDialogError = errorMessage(e);
    }
  }

  // ---------- Mehrere Aufgaben anlegen (Bulk) ----------

  let bulkTaskDialogOpen = $state(false);
  let bulkTaskText = $state("");
  let bulkTaskError = $state<string | null>(null);
  let bulkTaskImporting = $state(false);

  // Live-Preview der eingefügten Liste (Parser ist eine reine Funktion in $lib).
  const parsedBulkTasks = $derived(parseExamTaskList(bulkTaskText));
  const validBulkTasks = $derived(parsedBulkTasks.filter((t) => t.valid));
  const invalidBulkCount = $derived(parsedBulkTasks.length - validBulkTasks.length);
  // Summe der Maximalpunkte der gültigen Zeilen (prominent angezeigt). Früher gab es hier
  // einen Hinweis, wenn die Summe nicht auf exams.max_points lag — entfernt, da max_points
  // nicht mehr gepflegt wird: Die Summe der Aufgaben-Maxima IST die Gesamtpunktzahl.
  const validBulkSum = $derived(validBulkTasks.reduce((acc, t) => acc + t.maxPoints, 0));

  function openBulkTaskDialog() {
    bulkTaskText = "";
    bulkTaskError = null;
    bulkTaskDialogOpen = true;
  }

  async function handleBulkTaskSubmit(event: SubmitEvent) {
    event.preventDefault();
    const current = assessment;
    if (!current) return;
    if (validBulkTasks.length === 0) {
      bulkTaskError = "Keine gültigen Aufgaben in der Liste.";
      return;
    }
    bulkTaskImporting = true;
    bulkTaskError = null;
    try {
      // Nur die gültigen Zeilen werden übernommen; der Command läuft in einer Transaktion.
      await addExamTasksBulk(
        current.id,
        validBulkTasks.map((t) => ({ title: t.title, maxPoints: t.maxPoints })),
      );
      bulkTaskDialogOpen = false;
      bulkTaskText = "";
      await reload(assessmentId);
    } catch (e) {
      bulkTaskError = errorMessage(e);
    } finally {
      bulkTaskImporting = false;
    }
  }

  // ---------- Aufgaben per Drag-and-Drop sortieren ----------

  function handleDndConsider(e: CustomEvent<DndEvent<ExamPointOverviewTask>>) {
    // Während des Drags lokal mitlaufen (optimistisch).
    dndTasks = e.detail.items;
  }

  async function handleDndFinalize(e: CustomEvent<DndEvent<ExamPointOverviewTask>>) {
    const items = e.detail.items;
    const current = assessment;
    if (!current) {
      dndTasks = items;
      return;
    }
    const serverIds = tasks.map((t) => t.id);
    const newIds = items.map((t) => t.id);
    const changed =
      newIds.length === serverIds.length && newIds.some((id, i) => id !== serverIds[i]);
    dndTasks = items;
    if (!changed) return;
    reorderError = null;
    try {
      await reorderExamTasks(current.id, newIds);
      // Optimistische Neuvergabe der Nummern (1..n in neuer Reihenfolge) bis zum Reload.
      dndTasks = items.map((t, i) => ({ ...t, nr: i + 1 }));
      await reload(assessmentId);
    } catch (err) {
      // Rollback auf den letzten Server-Zustand — kein stecken bleibender Zwischenzustand.
      reorderError = errorMessage(err);
      dndTasks = tasks.map((t) => ({ ...t }));
    }
  }

  async function handleDeleteTask() {
    const task = taskToDelete;
    if (!task) return;
    deleteTaskError = null;
    try {
      await deleteExamTask(task.id);
      taskToDelete = null;
      await reload(assessmentId);
    } catch (e) {
      deleteTaskError = errorMessage(e);
    }
  }

  /** Nach erfolgreichem Löschen der Leistung zurück zur Übersicht (lädt frisch). */
  async function handleExamDeleted() {
    await goto("/assessments");
  }

  /**
   * Startet den PDF-Export der Leistungsübersicht: save()-Dialog → export_exam_pdf →
   * Datei öffnen (Best-Effort). Namensformat und Schüler-Reihenfolge kommen aus der
   * aktuell angezeigten Tabelle (nameMode / rows), damit das PDF exakt der Detailansicht
   * entspricht.
   */
  async function handleExportPdf() {
    const current = assessment;
    if (!current || !overview || exportBusy) return;
    exportBusy = true;
    exportStatus = null;
    try {
      const stem = current.title ?? `${current.kind} ${className(current.class_id)}`;
      exportStatus = await exportExam(
        current.id,
        stem,
        nameMode,
        rows.map((r) => r.student_id),
      );
    } finally {
      exportBusy = false;
    }
  }

  // ---------- Punkte-Raster ----------

  function rebuildDrafts() {
    const o = overview;
    const next: Record<string, string> = {};
    if (o) {
      for (const row of o.rows) {
        row.points.forEach((p, i) => {
          const task = o.tasks[i];
          if (task) next[`${row.student_id}:${task.id}`] = p === null ? "" : formatNum(p);
        });
      }
    }
    drafts = next;
  }

  /** Summe und Note einer Zeile lokal neu berechnen (gespiegelt zu exam_point_overview im Backend: Prozent -> Schema-Wert). */
  function recomputeRow(row: ExamPointOverviewRow) {
    const o = overview;
    if (!o) return;
    const complete = isRowComplete(row);
    const sum =
      complete && o.tasks.length > 0 ? row.points.reduce((acc: number, p) => acc + (p ?? 0), 0) : null;
    const grade = sum === null ? null : schemeValueForSumLocal(sum);
    row.sum = sum;
    row.grade = grade;
  }

  /**
   * Zeile vollständig erfasst? Gespiegelt zur Backend-Prüfung in exam_point_overview:
   * für jede Aufgabe existiert ein task_points-Eintrag; bei Leistungen ohne Aufgaben
   * zählt eine gesetzte Note (grades).
   */
  function isRowComplete(row: ExamPointOverviewRow): boolean {
    const o = overview;
    if (!o) return false;
    if (o.tasks.length === 0) return row.grade !== null;
    return row.points.length === o.tasks.length && row.points.every((p) => p !== null);
  }

  /** Zeile im View-Mode gesperrt (readonly)? Der Edit-Mode hebt die Sperre rein lokal auf. */
  function rowLocked(row: ExamPointOverviewRow): boolean {
    return !editMode && row.row_state === "locked";
  }

  /**
   * Best-effort beim Verlassen der Detailansicht: alle vollständigen, noch nicht
   * gesperrten Zeilen an lock_exam_rows übergeben (deckt z. B. Zeilen ab, die vor
   * Migration 0013 vollständig erfasst wurden). Primär passiert das Sperren aber direkt
   * beim Erreichen der Vollständigkeit in handlePointBlur — unter Tauri können asynchrone
   * invoke-Aufrufe beim Komponenten-Unmount/App-Quit abgebrochen werden, daher darf
   * das Persistieren nicht allein vom Verlassen der Ansicht abhängen.
   */
  beforeNavigate(() => {
    const o = overview;
    if (!o) return;
    const completeIds = o.rows
      .filter((r) => r.row_state !== "locked" && isRowComplete(r))
      .map((r) => r.student_id);
    if (completeIds.length > 0) {
      void lockExamRows(o.exam_id, completeIds).catch(() => {});
    }
  });

  /** Speichert eine Punktezelle per onBlur; leer entfernt den Eintrag, fehlende Werte bleiben leer.
   *  Bonuspunkte über dem Aufgaben-Maximum sind erlaubt (amber Warnung in der Zelle, Speichern
   *  klappt); negative Punkte werden blockiert. */
  async function handlePointBlur(row: ExamPointOverviewRow, taskIndex: number) {
    const o = overview;
    const task = o?.tasks[taskIndex];
    if (!o || !task) return;
    const key = `${row.student_id}:${task.id}`;
    const raw = (drafts[key] ?? "").trim();
    const stored = row.points[taskIndex] ?? null;
    const restore = () => {
      drafts[key] = stored === null ? "" : formatNum(stored);
    };
    const parsed = parsePointsInput(raw);
    if ("error" in parsed) {
      pointError = `„${raw}“ ist keine gültige Punktzahl.`;
      restore();
      return;
    }
    const value = parsed.value;
    // Negative Punkte bleiben strikt invalide (Block, kein Speichern) — nur die
    // Obergrenze (max_points) ist als Bonuspunkte erlaubt.
    if (value !== null && value < 0) {
      pointError = "Punktzahl darf nicht negativ sein.";
      restore();
      return;
    }
    if (value === stored) {
      // Unverändert: nur Anzeige normalisieren, kein Schreibzugriff.
      drafts[key] = value === null ? "" : formatNum(value);
      pointError = null;
      return;
    }
    // Vollständigkeitszustand VOR dem Speichern merken (Toast nur beim Übergang, nie beim Laden).
    const wasComplete = assessmentComplete;
    try {
      await setTaskPoints(task.id, row.student_id, value);
      row.points[taskIndex] = value;
      recomputeRow(row);
      drafts[key] = value === null ? "" : formatNum(value);
      notifyCompletenessTransition(wasComplete);
      // Notendurchschnitt live mitführen (Backend-Rechnung, kein Reload nötig).
      gradeAverage = await examGradeAverage(o.exam_id).catch(() => gradeAverage);
      // Zeile soeben vollständig geworden: sofort persistent sperren (nicht erst beim
      // Verlassen der Ansicht — Tauri bricht invoke-Aufrufe beim Unmount ggf. ab).
      if (row.row_state !== "locked" && isRowComplete(row)) {
        try {
          await lockExamRows(o.exam_id, [row.student_id]);
          row.row_state = "locked";
        } catch {
          row.row_state = "complete";
        }
      }
      pointError = null;
      error = null;
    } catch (e) {
      pointError = errorMessage(e);
      restore();
    }
  }
</script>

<svelte:head>
  <title>ClassMate — {assessment ? assessmentLabel(assessment) : "Leistung"}</title>
</svelte:head>

<svelte:window onkeydown={handleGlobalKeydown} />

<a href="/assessments" class="inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground">
  <ArrowLeftIcon class="size-4" /> Alle Leistungen
</a>

{#if error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error}
  </p>
{/if}

{#if exportStatus}
  <p
    role={exportStatus.kind === "error" ? "alert" : "status"}
    class="break-all rounded-md border px-3 py-2 text-sm {exportStatus.kind === "error"
      ? 'border-destructive/50 bg-destructive/10 text-destructive'
      : 'border-primary/30 bg-primary/5 text-foreground'}"
  >
    {exportStatus.text}
  </p>
{/if}

{#if assessment}
  <!-- Kopfbereich als eigene Komponente (Titel + Metadaten); Breadcrumb steht direkt darüber. -->
  <ExamHeader
    {assessment}
    classLabel={className(assessment.class_id)}
    classArchived={assessmentClassArchived}
    subjectLabel={subjectName(assessment.subject_id)}
    {headerPercent}
    onEdit={openEditDialog}
    onTimeEntry={openTimeSheet}
    onDelete={() => (deleteTarget = assessment)}
    onExportPdf={() => void handleExportPdf()}
    exportBusy={exportBusy}
    exportReady={assessmentComplete}
    exportPulse={exportPulse}
  />

  {#if isAverage}
  <!-- Kompakter KPI-Streifen (fünf Karten, ohne punktebasierte Karten) für Leistungen
       ohne Aufgaben; schema-agnostisch aus den vorhandenen Noten berechnet (computeGradeKpis). -->
  <ExamKpiStrip
    {kpis}
    scheme={overview?.scheme ?? null}
    loading={overview === null}
  />

  <section class="overflow-hidden rounded-md border bg-background" aria-label="Durchschnittsleistung — mündliche Einzelnoten">
    <div class="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-2">
      <h2 class="text-sm font-semibold">Mündliche Einzelnoten</h2>
      <div class="flex flex-wrap items-center gap-2">
        <span class="text-xs text-muted-foreground">
          {#if assessment}Gewichtung {formatNumDe(assessment.weighting)} —{/if}
          alle Einzelnoten gleichgewichtet; die Klassenübersicht zeigt den ungerundeten Durchschnitt
        </span>
        <Button
          variant={batchMode ? "default" : "outline"}
          size="sm"
          onclick={() => (batchMode ? endBatchMode() : startBatchMode())}
          aria-pressed={batchMode}
        >
          {#if batchMode}
            <CheckIcon /> Fertig
          {:else}
            <ListPlusIcon /> Für alle erfassen
          {/if}
        </Button>
        <NameFormatToggle />
      </div>
    </div>
    {#if avgError}
      <p role="alert" class="border-b px-3 py-2 text-xs text-destructive">{avgError}</p>
    {/if}
    <div class="overflow-x-auto">
      <Table>
        <TableHeader>
          <TableRow class="hover:bg-transparent">
            <TableHead class="h-8 px-2 text-xs">Schüler</TableHead>
            <TableHead class="h-8 px-2 text-right text-xs">Durchschnitt</TableHead>
            <TableHead class="h-8 px-2 text-right text-xs">Erfasste Einzelnoten</TableHead>
            <TableHead class="h-8 w-10 px-2 text-right text-xs">
              <span class="sr-only">Note erfassen</span>
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {#each avgRowsSorted as row, i (row.student_id)}
            {@const entries = avgEntriesByStudent.get(row.student_id) ?? []}
            <TableRow
              class={cn(
                i > 0 && i % 5 === 0 && "border-t-2 border-muted-foreground/50",
                // Default-Rand (border-b) an der Trennkante unterdrücken (5. Zeile und
                // Folgezeile), damit nur die border-t-2-Linie als eine Trennlinie bleibt.
                (i % 5 === 4 || (i > 0 && i % 5 === 0)) && "border-b-0",
              )}
            >
              <TableCell class="px-2 py-1 font-medium">
                <div class="flex items-center gap-1.5">
                  <span
                    class="w-6 shrink-0 select-none text-right text-xs tabular-nums text-muted-foreground"
                  >
                    {i + 1}
                  </span>
                  <span>{formatStudentName(row, nameMode)}</span>
                </div>
              </TableCell>
              <TableCell class="px-2 py-1 text-right tabular-nums">
                {#if row.value !== null}
                  <span class={cn("font-medium", gradeColorClass(row.value))}>
                    {formatAvg2(row.value)}
                  </span>
                {:else}
                  <span class="text-muted-foreground">–</span>
                {/if}
              </TableCell>
              <TableCell class="px-2 py-1 text-right">
                {#if entries.length > 0}
                  <ul class="flex flex-wrap justify-end gap-1">
                    {#each entries as entry (entry.id)}
                      <li class="inline-flex items-center gap-0.5">
                        {#if editingGradeId === entry.id}
                          <Input
                            type="text"
                            inputmode="decimal"
                            bind:value={editingGradeValue}
                            onblur={() => {
                              if (editingGradeId === entry.id) void commitEditGrade(entry);
                            }}
                            onkeydown={(e) => handleEditGradeKeydown(e, entry)}
                            aria-label={`Einzelnote ${formatGrade(entry.value)} von ${formatStudentName(row, nameMode)} bearbeiten`}
                            class="h-6 w-14 px-1 text-center text-xs tabular-nums"
                            autofocus
                          />
                        {:else}
                          <button
                            type="button"
                            class="inline-flex h-6 items-center rounded-md border bg-muted/40 px-1.5 text-xs tabular-nums hover:bg-muted focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                            title={`${formatDate(entry.date)}${entry.note ? ` – ${entry.note}` : ""}`}
                            aria-label={`Einzelnote ${formatGrade(entry.value)} vom ${formatDate(entry.date)}${entry.note ? `, Notiz: ${entry.note}` : ""} — Klick zum Bearbeiten`}
                            onclick={() => startEditGrade(entry)}
                          >
                            <span class={gradeColorClass(entry.value)}>{formatGrade(entry.value)}</span>
                          </button>
                          <button
                            type="button"
                            class="inline-flex size-4 items-center justify-center rounded-sm text-muted-foreground hover:bg-destructive/10 hover:text-destructive"
                            onclick={() => void handleDeleteAvgGrade(entry.id)}
                            aria-label={`Einzelnote ${formatGrade(entry.value)} vom ${formatDate(entry.date)} löschen`}
                            title="Einzelnote löschen"
                          >
                            <Trash2Icon class="size-3" />
                          </button>
                        {/if}
                      </li>
                    {/each}
                  </ul>
                {:else}
                  <span class="text-xs text-muted-foreground">noch keine</span>
                {/if}
              </TableCell>
              <TableCell class="px-2 py-1 text-right">
                {#if batchMode && !batchCaptured.has(row.student_id)}
                  <Input
                    type="text"
                    inputmode="decimal"
                    placeholder="Note"
                    aria-label={`Mündliche Note für ${formatStudentName(row, nameMode)} (Sammelerfassung)`}
                    bind:value={batchDrafts[row.student_id]}
                    onblur={() => void handleBatchBlur(row.student_id)}
                    onkeydown={(e) => void handleBatchKeydown(e, row.student_id)}
                    data-batch-student={row.student_id}
                    class="ml-auto h-7 w-16 px-1 text-center tabular-nums"
                  />
                {:else}
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    onclick={() => openGradeDialog(row.student_id)}
                    aria-label={`Einzelnote für ${formatStudentName(row, nameMode)} erfassen`}
                    title="Einzelnote erfassen"
                  >
                    <PlusIcon />
                  </Button>
                {/if}
              </TableCell>
            </TableRow>
          {/each}
          {#if avgRowsSorted.length === 0}
            <TableRow>
              <TableCell colspan={4} class="px-3 py-6 text-center text-sm text-muted-foreground">
                Keine Schüler in dieser Klasse.
              </TableCell>
            </TableRow>
          {/if}
        </TableBody>
      </Table>
    </div>
  </section>
  {:else if !isDirect}
  <!-- Erster Block, zweispaltig: Notenspiegel links (60 %), KPI-Karten rechts (40 %,
       zweispaltiges Mini-Grid). Beide Spalten werden gleich hoch gestreckt (items-stretch —
       das höhere Panel bestimmt die Höhe; Notenspiegel mindestens SPIEGEL_CARD_HEIGHT_PX).
       Bei schmalem Fenster (< lg) untereinander — Notenspiegel zuerst, KPI-Karten danach
       in vollem Umbruch (kein horizontales Scrollen des Blocks). -->
  <div class="grid items-stretch gap-4 lg:grid-cols-[6fr_4fr]">
    <section
      class="flex flex-col overflow-hidden rounded-md border bg-background"
      style:min-height={`${SPIEGEL_CARD_HEIGHT_PX}px`}
      aria-label="Notenspiegel"
    >
      <div class="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-2">
        <h2 class="text-sm font-semibold">Notenspiegel</h2>
        <ToggleGroup
          type="single"
          bind:value={spiegelView}
          aria-label="Darstellung des Notenspiegels"
        >
          <ToggleGroupItem value="bars" size="sm">Balken</ToggleGroupItem>
          <ToggleGroupItem value="dots" size="sm">Dot-Plot</ToggleGroupItem>
        </ToggleGroup>
      </div>
      <div class="flex min-h-0 flex-1 flex-col p-3">
        {#if overview && spiegelAxis && rows.length > 0}
          {#if spiegelView === "dots"}
            <GradeDistributionDotPlot axis={spiegelAxis} gradeAverage={kpis?.average ?? null} />
          {:else}
            <!-- Balkendiagramm: vertikale, schmale Balken auf der schema-geleiteten X-Achse
                 (min..max im Schema-Schritt, beste Stufe zuerst, wie der Dot-Plot);
                 Null-Stufen als dezente Markierung ohne Balken. Die Plot-Zeile hat eine
                 feste Höhe (h-44): Prozent-Höhen der Balken brauchen eine definite Höhe —
                 in der flex-1/min-h-0-Kette kollabieren sie sonst auf 0. -->
            <div class="flex min-h-0 flex-1 flex-col">
              <div
                class="flex h-44 shrink-0 items-end gap-0.5 border-b border-muted-foreground/60"
                aria-hidden="true"
              >
                {#each spiegelAxis.steps as step (step.value)}
                  <div
                    class="flex h-full flex-1 items-end justify-center"
                    title={`${step.label}: ${step.count}`}
                  >
                    {#if step.count > 0}
                      <div
                        class={cn(
                          "w-full max-w-5 rounded-t-[2px]",
                          gradeBarClass(step.value) ?? "bg-primary",
                        )}
                        style:height={`${Math.max(8, (step.count / maxBucketCount) * 100)}%`}
                      ></div>
                    {:else}
                      <div class="mb-px h-0.5 w-2/3 rounded-full bg-muted-foreground/30"></div>
                    {/if}
                  </div>
                {/each}
              </div>
              <div class="mt-1 flex gap-0.5" aria-hidden="true">
                {#each spiegelAxis.steps as step (step.value)}
                  <span
                    class={cn(
                      "flex-1 text-center text-[9px] tabular-nums text-muted-foreground",
                      // Nicht beschriftete Stufen bleiben als Platzhalter unsichtbar,
                      // damit das Raster steht (Achse liefert das labeled-Flag).
                      !step.labeled && "invisible",
                    )}
                  >
                    {step.label}
                  </span>
                {/each}
              </div>
            </div>
          {/if}
          <p class="mt-2 text-xs text-muted-foreground">
            Mitgeschrieben: {mitgeschrieben} von {rows.length}
          </p>
        {:else}
          <p class="text-sm text-muted-foreground">Noch keine Noten berechnet.</p>
        {/if}
      </div>
    </section>

    <!-- KPI-Karten: fünf Kennzahlen, schema-agnostisch aus den vorhandenen Noten
         berechnet (computeGradeKpis) — konsistent zu „Mitgeschrieben“. „Note bei 50 %“
         und „Maximalpunktzahl“ sind in die Kompaktzeile unten gewandert. -->
    <ExamStatisticsCards
      {kpis}
      scheme={overview?.scheme ?? null}
      loading={overview === null}
    />
  </div>

  <!-- Kompaktzeile „Bewertungsparameter“ (ersetzt die einstige Card
       exam-grading-params.svelte): Schema-Badge, Grenzwert-Badges, die beiden umgezogenen
       KPIs, Info-Tooltip und der Trigger „Notenschlüssel“ (HoverCard zum Nachschlagen,
       Klick dockt das Panel an). Steht nur in diesem Points-Zweig der Route — bei
       'direct'/'average' entfällt der Bereich (dort war die einstige Card ebenfalls
       nicht sichtbar). -->
  {#if overview}
    <ExamGradingCompactRow
      scheme={overview.scheme}
      rows={thresholdTableRows}
      {tasksMaxSum}
      gradeAtHalfPoints={overview.grade_at_half_points ?? null}
      {keyExplanation}
      onOpenKeyPanel={() => (keyPanelOpen = true)}
    />
  {/if}

  <section class="overflow-hidden rounded-md border bg-background" aria-label="Aufgaben">
    <div class="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-2">
      <h2 class="text-sm font-semibold">Aufgaben</h2>
      <div class="flex items-center gap-2">
        <Tooltip.Root>
          <Tooltip.Trigger>
            {#snippet child({ props })}
              <!-- Spread zuerst: props enthaelt ein eigenes onclick (Touch-Tooltip),
                   das sonst den onclick des Buttons ueberschreiben wuerde. -->
              <Button
                variant="secondary"
                size="icon-sm"
                {...props}
                onclick={openBulkTaskDialog}
                aria-label="Mehrere Aufgaben anlegen"
              >
                <ListPlusIcon />
              </Button>
            {/snippet}
          </Tooltip.Trigger>
          <Tooltip.Content side="bottom">Mehrere Aufgaben anlegen</Tooltip.Content>
        </Tooltip.Root>
        <Button size="sm" onclick={openCreateTaskDialog}>
          <PlusIcon /> Aufgabe anlegen
        </Button>
      </div>
    </div>
    <!-- overflow-x-auto: bei schmalem Fenster horizontal scrollen statt Spalten umzubrechen. -->
    <div class="overflow-x-auto p-3">
      {#if reorderError}
        <p role="alert" class="mb-2 text-xs text-destructive">{reorderError}</p>
      {/if}
      {#if statsError}
        <p class="mb-2 text-xs text-muted-foreground">
          Aufgaben-Kennzahlen konnten nicht geladen werden.
        </p>
      {/if}
      {#if tasks.length > 0}
        <Table>
          <TableHeader>
            <TableRow class="hover:bg-transparent">
              <TableHead class="h-8 w-8 px-1 text-xs">
                <span class="sr-only">Sortieren</span>
              </TableHead>
              <TableHead class="h-8 w-16 px-2 text-xs">Nr</TableHead>
              <TableHead class="h-8 px-2 text-xs">Titel</TableHead>
              <TableHead class="h-8 px-2 text-right text-xs">Max-Punkte</TableHead>
              <!-- Kennzahl-Spalten aus task_statistics (Zuordnung per Index); statisch, nicht sortierbar. -->
              <TableHead class="h-8 px-2 text-right text-xs whitespace-nowrap">Lösungsquote</TableHead>
              <TableHead class="h-8 px-2 text-right text-xs whitespace-nowrap">Trennschärfe</TableHead>
              <TableHead class="h-8 px-2 text-right text-xs whitespace-nowrap">Gewichtung</TableHead>
              <TableHead class="h-8 px-2 text-right text-xs">Aktionen</TableHead>
            </TableRow>
          </TableHeader>
          <!-- dnd-Zone: direktes <tbody>, weil Svelte-Actions nicht an Komponenten hängen.
               Griff-Spalte je Zeile ist das Drag-Handle (dragHandle), die Zone ist dragHandleZone. -->
          <tbody
            class="[&_tr:last-child]:border-0"
            use:dragHandleZone={{ items: dndTasks, flipDurationMs: 150 }}
            onconsider={handleDndConsider}
            onfinalize={(e) => void handleDndFinalize(e)}
          >
            {#each dndTasks as task, i (task.id)}
              {@const stat = taskStatistics?.[i] ?? null}
              <tr
                animate:flip={{ duration: 150 }}
                class="border-b transition-colors hover:bg-muted/50"
              >
                <td
                  class="w-8 cursor-grab px-1 py-1 text-muted-foreground touch-none"
                  use:dragHandle
                  aria-label={`Aufgabe ${task.nr} verschieben`}
                  title="Per Drag-and-Drop verschieben"
                >
                  <GripVerticalIcon class="size-4" aria-hidden="true" />
                </td>
                <TableCell class="px-2 py-1 tabular-nums">{task.nr}</TableCell>
                <TableCell class="px-2 py-1">{task.title ?? "—"}</TableCell>
                <TableCell class="px-2 py-1 text-right tabular-nums">{formatNum(task.max_points)}</TableCell>
                <!-- Lösungsquote: ganzzahlige Prozent; null (keine erfassten Punkte) als „–“ ohne Tooltip. -->
                <TableCell class="px-2 py-1 text-right tabular-nums whitespace-nowrap">
                  {#if stat?.solution_rate == null}
                    <span class="text-muted-foreground">–</span>
                  {:else}
                    {formatPercentDe(stat.solution_rate)}
                  {/if}
                </TableCell>
                <!-- Trennschärfe: zwei Dezimalstellen. „–“ mit Tooltip bei null (nicht berechenbar)
                     sowie in Klassen mit weniger als 10 erfassten Schülern (progress.recorded). -->
                <TableCell class="px-2 py-1 text-right tabular-nums whitespace-nowrap">
                  {#if taskStatistics === null}
                    <span class="text-muted-foreground">–</span>
                  {:else if fewRecorded}
                    <Tooltip.Root>
                      <Tooltip.Trigger
                        type="button"
                        aria-label="Erklärung: Trennschärfe erst ab etwa 10 Schülern aussagekräftig"
                        class="cursor-help rounded-sm text-muted-foreground underline decoration-dotted underline-offset-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                      >
                        –
                      </Tooltip.Trigger>
                      <Tooltip.Content side="top" class="max-w-xs text-left">
                        Erst ab etwa 10 Schülern aussagekräftig.
                      </Tooltip.Content>
                    </Tooltip.Root>
                  {:else if stat?.discrimination == null}
                    <Tooltip.Root>
                      <Tooltip.Trigger
                        type="button"
                        aria-label="Erklärung: Trennschärfe nicht berechenbar"
                        class="cursor-help rounded-sm text-muted-foreground underline decoration-dotted underline-offset-2 hover:text-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                      >
                        –
                      </Tooltip.Trigger>
                      <Tooltip.Content side="top" class="max-w-xs whitespace-pre-line text-left">
                        Trennschärfe: zeigt, ob eine Aufgabe gute und schwächere Schüler
                        unterscheidet. Hier nicht berechenbar (zu wenig unterschiedliche Werte).
                      </Tooltip.Content>
                    </Tooltip.Root>
                  {:else}
                    {formatDe(stat.discrimination, 2)}
                  {/if}
                </TableCell>
                <!-- Gewichtung: ganzzahlige Prozent; null als „–“ ohne Tooltip. -->
                <TableCell class="px-2 py-1 text-right tabular-nums whitespace-nowrap">
                  {#if stat?.weight == null}
                    <span class="text-muted-foreground">–</span>
                  {:else}
                    {formatPercentDe(stat.weight)}
                  {/if}
                </TableCell>
                <TableCell class="px-2 py-1 text-right whitespace-nowrap">
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    onclick={() => openEditTaskDialog(task)}
                    aria-label={`Aufgabe ${task.nr} bearbeiten`}
                    title="Bearbeiten"
                  >
                    <PencilIcon />
                  </Button>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    onclick={() => {
                      taskToDelete = task;
                      deleteTaskError = null;
                    }}
                    aria-label={`Aufgabe ${task.nr} löschen`}
                    title="Löschen"
                  >
                    <Trash2Icon />
                  </Button>
                </TableCell>
              </tr>
            {/each}
          </tbody>
        </Table>
        <p class="mt-2 text-xs text-muted-foreground">
          Reihenfolge per Drag-and-Drop (Griff) ändern — die Nummern werden dabei neu vergeben.
        </p>
      {:else}
        <p class="text-sm text-muted-foreground">Noch keine Aufgaben angelegt.</p>
      {/if}
    </div>
  </section>

  <!-- Punktebereich: CSS-Grid mit Hauptspalte (Punkteraster, minmax(0,1fr)) und optionaler
       rechter Aside-Spalte (~340 px) für das Notenschlüssel-Panel. Die Aside wird NUR
       gerendert, wenn das Panel offen ist und das Fenster den Breakpoint überschreitet
       (schmal -> Sheet-Fallback weiter unten). KEIN items-start: die Aside muss in der
       Grid-Reihenhöhe gestreckt werden, damit das sticky Element innen scrollend stehen
       bleiben kann. -->
  <div
    class={cn(
      "grid gap-4",
      keyPanelOpen && !narrowWindow && "grid-cols-[minmax(0,1fr)_340px]",
    )}
  >
  <section class="overflow-hidden rounded-md border bg-background" aria-label="Punkte-Raster">
    <div class="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-2">
      <h2 class="text-sm font-semibold">Punkte-Raster</h2>
      <div class="flex flex-wrap items-center gap-2">
        {#if editMode}
          <span
            class="inline-flex items-center gap-1 rounded-md border border-amber-500/50 bg-amber-500/10 px-1.5 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-400"
            title="Die gesamte Tabelle ist für diese Sitzung entsperrt; beim Verlassen der Ansicht werden vollständige Zeilen wieder gesperrt."
          >
            <LockOpenIcon class="size-3.5" aria-hidden="true" /> Tabelle entsperrt — alle Zeilen bearbeitbar
          </span>
          <Button variant="outline" size="sm" onclick={() => (editMode = false)}>
            <LockIcon /> Sperren
          </Button>
        {:else}
          <Button
            variant="outline"
            size="sm"
            onclick={() => (editMode = true)}
            title="Entsperrt die gesamte Tabelle für diese Sitzung (rein lokaler UI-Zustand, wird nicht gespeichert)."
          >
            <PencilIcon /> Bearbeiten
          </Button>
        {/if}
        <NameFormatToggle />
      </div>
    </div>
    <div class="overflow-x-auto p-3">
      <div class="mb-3">
        <StudentSearch
          bind:this={searchRef}
          students={rows}
          {nameMode}
          onSelect={selectStudent}
          bind:notice={searchNotice}
        />
      </div>
      {#if pointError}
        <p role="alert" class="mb-2 text-xs text-destructive">{pointError}</p>
      {/if}
      {#if tasks.length === 0}
        <p class="text-sm text-muted-foreground">Zuerst Aufgaben anlegen, um Punkte zu erfassen.</p>
      {:else if rows.length === 0}
        <p class="text-sm text-muted-foreground">Keine Schüler in dieser Klasse.</p>
      {:else if overview}
        <Table class="points-grid">
          <TableHeader>
            <TableRow class="hover:bg-transparent">
              <TableHead class="h-8 w-8 px-1 text-xs">
                <span class="sr-only">Sperre</span>
              </TableHead>
              <TableHead class="h-8 px-2 text-xs whitespace-nowrap">Schüler</TableHead>
              {#each tasks as task (task.id)}
                <TableHead
                  class="h-8 px-1 text-center text-xs whitespace-nowrap"
                  title={task.title ?? undefined}
                >
                  <span class="block">{task.nr}</span>
                  <span class="block text-[10px] font-normal text-muted-foreground">
                    max {formatNum(task.max_points)}
                  </span>
                </TableHead>
              {/each}
              <TableHead class="h-8 px-2 text-right text-xs whitespace-nowrap" title="Summe der erreichten Punkte">Σ</TableHead>
              <TableHead class="h-8 px-2 text-right text-xs whitespace-nowrap">
                {overview?.scheme.kind === "points" ? "Punkte" : "Note"}
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {#each rows as row, ri (row.student_id)}
              {@const locked = rowLocked(row)}
              <TableRow
                class={cn(
                  "transition-colors",
                  locked && "bg-muted/40",
                  highlightStudentId === row.student_id && "bg-primary/10",
                  // 5er-Gruppierung: nach jedem 5. Schüler (Zeilenindex 5, 10, …) Trennlinie.
                  ri > 0 && ri % 5 === 0 && "border-t-2 border-muted-foreground/50",
                  // Default-Rand (border-b) der Tabellenzeile an der Trennkante
                  // unterdrücken (5. Zeile und Folgezeile): sonst zeichnet sich neben der
                  // border-t-2-Linie eine zweite Linie ab — es bleibt genau eine Trennlinie.
                  (ri % 5 === 4 || (ri > 0 && ri % 5 === 0)) && "border-b-0",
                  // Hinweis „zuletzt bearbeitet“: Akzent-Füllung + linke Leiste auf den
                  // Zellen (siehe .row-hint in app.css), koexistiert mit hover.
                  lastRowHintId === row.student_id && "row-hint",
                )}
              >
                <TableCell class="w-8 px-1 py-1 text-center">
                  {#if locked}
                    <LockIcon
                      class="size-4 text-muted-foreground"
                      aria-label={`Zeile von ${formatStudentName(row, nameMode)} gesperrt`}
                      title="Zeile vollständig erfasst und gesperrt — über „Bearbeiten“ entsperrbar"
                    />
                  {/if}
                </TableCell>
                <TableCell
                  class={cn("px-2 py-1 whitespace-nowrap", locked && "text-muted-foreground")}
                >
                  <div class="flex items-center gap-1.5">
                    <span
                      class="w-6 shrink-0 select-none text-right text-xs tabular-nums text-muted-foreground"
                    >
                      {ri + 1}
                    </span>
                    <span>{formatStudentName(row, nameMode)}</span>
                  </div>
                </TableCell>
                {#each tasks as task, i (task.id)}
                  {@const key = `${row.student_id}:${task.id}`}
                  {@const overMax = cellOverMax(row, i)}
                  {@const entered = row.points[i]}
                  <TableCell class="px-1 py-1 text-center">
                    <Input
                      type="text"
                      inputmode="decimal"
                      aria-label={`Punkte für ${formatStudentName(row, nameMode)}, Aufgabe ${task.nr}`}
                      bind:value={drafts[key]}
                      onblur={() => void handlePointBlur(row, i)}
                      onkeydown={(e) =>
                        handleGridKeydown(e, { quarterChars, onRowEnd: handleRowEnd })}
                      data-row={ri}
                      data-col={i}
                      readonly={locked}
                      title={locked
                        ? "Zeile gesperrt (vollständig erfasst) — über „Bearbeiten“ entsperrbar"
                        : overMax && entered !== null
                          ? `${formatNum(entered)}/${formatNum(task.max_points)} Punkte (über Maximum)`
                          : undefined}
                      class={cn(
                        "h-7 w-16 px-1 text-center tabular-nums",
                        locked && "cursor-not-allowed bg-muted/60 text-muted-foreground",
                        overMax &&
                          !locked &&
                          "border-amber-500/50 bg-amber-500/10 text-amber-700 focus-visible:border-amber-500/50 focus-visible:ring-amber-500/20 dark:text-amber-400",
                      )}
                    />
                  </TableCell>
                {/each}
                {@const overSum = sumOverMax(row)}
                {@const flashed = flashRowId === row.student_id}
                <TableCell
                  class={cn(
                    "px-2 py-1 text-right tabular-nums",
                    locked && "text-muted-foreground",
                    overSum && "font-medium text-amber-700 dark:text-amber-400",
                    flashed && "cell-flash",
                  )}
                  title={overSum && row.sum !== null && pointsDenominator !== null
                    ? `${formatNum(row.sum)}/${formatNum(pointsDenominator)} Punkte (über Maximum)`
                    : undefined}
                >
                  {row.sum === null ? "—" : formatNum(row.sum)}
                </TableCell>
                <TableCell
                  class={cn(
                    "px-2 py-1 text-right tabular-nums font-medium",
                    (row.grade === null || locked) && "text-muted-foreground",
                    gradeColorClass(row.grade),
                    flashed && "cell-flash",
                  )}
                >
                  {row.grade === null ? "—" : formatGrade(row.grade)}
                </TableCell>
              </TableRow>
            {/each}
          </TableBody>
        </Table>
        {#if anyOverMax}
          <p class="mt-2 text-xs text-amber-700 dark:text-amber-400">
            Hinweis: Werte über dem Maximum sind Bonuspunkte und werden so gespeichert — bei über
            100 % ergibt sich die Bestnote der Skala.
          </p>
        {/if}
      {/if}
    </div>
  </section>
  {#if overview && keyPanelOpen && !narrowWindow}
    <!-- Aside des Notenschlüssel-Panels: sticky, bleibt beim Scrollen durch die
         Schülerzeilen stehen. Close-Button oben rechts. -->
    <aside aria-label="Notenschlüssel-Panel">
      <div class="sticky top-4 overflow-hidden rounded-md border bg-background">
        <div class="flex items-center justify-between border-b px-3 py-2">
          <h2 class="text-sm font-semibold">Notenschlüssel</h2>
          <Button
            variant="ghost"
            size="icon-sm"
            onclick={() => (keyPanelOpen = false)}
            aria-label="Notenschlüssel-Panel schließen"
          >
            <XIcon />
          </Button>
        </div>
        <div class="p-3">
          <GradeKeyPanel
            scheme={overview.scheme}
            rows={thresholdTableRows}
            {tasksMaxSum}
            bind:grade1Draft={keyGrade1Draft}
            bind:grade6Draft={keyGrade6Draft}
            bind:thresholdInvalid={keyThresholdInvalid}
            {keyError}
            onThresholdCommit={() => void handleThresholdCommit()}
          />
        </div>
      </div>
    </aside>
  {/if}
  </div>

  <!-- Sheet-Fallback des Notenschlüssel-Panels für schmale Fenster (Breakpoint in der
       Route): derselbe Inhalt wie das aside-Panel (grade-key-panel.svelte, keine
       Duplikate). Der Container wird beim Breakpoint-Wechsel ungemountet — der
       Panel-Zustand (keyPanelOpen) bleibt dabei erhalten. -->
  {#if narrowWindow}
    <Sheet.Root bind:open={keyPanelOpen}>
      <Sheet.Content side="right" class="w-[400px] sm:max-w-[400px]">
        <Sheet.Header>
          <Sheet.Title>Notenschlüssel</Sheet.Title>
        </Sheet.Header>
        {#if overview}
          <div class="px-4 pb-4">
            <GradeKeyPanel
              scheme={overview.scheme}
              rows={thresholdTableRows}
              {tasksMaxSum}
              bind:grade1Draft={keyGrade1Draft}
              bind:grade6Draft={keyGrade6Draft}
              bind:thresholdInvalid={keyThresholdInvalid}
              {keyError}
              onThresholdCommit={() => void handleThresholdCommit()}
            />
          </div>
        {/if}
      </Sheet.Content>
    </Sheet.Root>
  {/if}
  {:else}
  <!-- Kompakter KPI-Streifen (fünf Karten, ohne punktebasierte Karten) für Leistungen
       ohne Aufgaben; schema-agnostisch aus den vorhandenen Noten berechnet (computeGradeKpis). -->
  <ExamKpiStrip
    {kpis}
    scheme={overview?.scheme ?? null}
    loading={overview === null}
  />
  <section class="overflow-hidden rounded-md border bg-background" aria-label="Direkte Noteneingabe">
    <div class="border-b px-3 py-2">
      <h2 class="text-sm font-semibold">Direkte Noteneingabe</h2>
    </div>
    <div class="p-3">
      <p class="text-sm text-muted-foreground">
        Diese Leistung ist eine einfache Leistung (Note direkt): Es gibt keine Punktefelder und
        keine Aufgaben. Die Note wird im Notenraster der Klasse erfasst.
      </p>
      {#if assessment}
        <p class="mt-2 text-sm">
          <a class="underline underline-offset-2 hover:text-foreground" href={`/classes/${assessment.class_id}`}>
            Zum Notenraster der Klasse {className(assessment.class_id)}
          </a>
        </p>
      {/if}
    </div>
  </section>
  {/if}
{:else if assessmentMissing}
  <section class="rounded-md border border-dashed bg-background px-3 py-6 text-center text-sm text-muted-foreground">
    Keine Leistung mit dieser ID gefunden.
    <a href="/assessments" class="underline underline-offset-2 hover:text-foreground">Zurück zur Übersicht</a>
  </section>
{:else}
  <section class="rounded-md border border-dashed bg-background px-3 py-6 text-center text-sm text-muted-foreground">
    Laden…
  </section>
{/if}

<Dialog.Root bind:open={editOpen}>
  <!-- Breite adaptiv: bis sm volle Fensterbreite minus Rand (Basis-Komponente), darüber max-w-xl. -->
  <Dialog.Content class="sm:max-w-xl">
    <Dialog.Header>
      <Dialog.Title>Leistung bearbeiten</Dialog.Title>
      <Dialog.Description>Metadaten der Leistung nachträglich anpassen.</Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleUpdate}>
      <div class="grid grid-cols-2 gap-3">
        <div class="flex flex-col gap-1.5">
          <Label for="edit-class" class="text-xs text-muted-foreground">Klasse</Label>
          <Select.Root
            type="single"
            items={classes.map((c) => ({ value: String(c.id), label: classLabel(c) }))}
            value={idToValue(editClassId)}
            onValueChange={handleEditClassChange}
          >
            <Select.Trigger id="edit-class" size="sm" class="w-full">
              <Select.Value placeholder="Klasse wählen…" />
            </Select.Trigger>
            <Select.Content>
              {#each classes as cls (cls.id)}
                <Select.Item value={String(cls.id)} label={classLabel(cls)}>{classLabel(cls)}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label class="text-xs text-muted-foreground">Fach</Label>
          <!-- Fach folgt aus der Klasse (Migration 0010: eine Klasse = ein Fach) -->
          <p class="flex h-8 items-center gap-1.5 rounded-md border bg-muted/40 px-2 text-xs">
            {#if editSubject}
              <span class="size-2 shrink-0 rounded-full" style:background-color={editSubject.color} aria-hidden="true"></span>
              {editSubject.name}
            {:else}
              <span class="text-muted-foreground">— Klasse wählen —</span>
            {/if}
          </p>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="edit-kind" class="text-xs text-muted-foreground">Art</Label>
          <Select.Root
            type="single"
            items={assessmentKinds.map((k) => ({ value: k, label: k }))}
            bind:value={editKind}
          >
            <Select.Trigger id="edit-kind" size="sm" class="w-full">
              <Select.Value />
            </Select.Trigger>
            <Select.Content>
              {#each assessmentKinds as kind (kind)}
                <Select.Item value={kind} label={kind}>{kind}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="edit-date" class="text-xs text-muted-foreground">Datum</Label>
          <Input id="edit-date" type="date" bind:value={editDate} required class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="edit-title" class="text-xs text-muted-foreground">Thema</Label>
          <Input
            id="edit-title"
            bind:value={editTitle}
            placeholder="optional"
            aria-label="Thema"
            class="h-8"
          />
        </div>
        <div class="flex flex-col gap-1.5">
          <div class="flex items-center gap-1">
            <Label for="edit-weighting" class="text-xs text-muted-foreground">Gewichtung</Label>
            <WeightingInfo />
          </div>
          <div class="flex items-center gap-1.5">
            <Input
              id="edit-weighting"
              type="number"
              step="any"
              bind:value={editWeighting}
              oninput={scheduleEditPercent}
              aria-label="Gewichtung"
              class="h-8"
            />
            {#if editPercent !== null}
              <span class="text-xs text-muted-foreground tabular-nums whitespace-nowrap">
                ({Math.round(editPercent * 100)} %)
              </span>
            {/if}
          </div>
        </div>
        <div class="col-span-2 flex flex-col gap-1.5">
          <Label for="edit-input-mode" class="text-xs text-muted-foreground">Erfassung</Label>
          <Select.Root
            type="single"
            items={inputModeOptions}
            bind:value={editInputMode}
          >
            <Select.Trigger id="edit-input-mode" size="sm" class="w-full">
              <Select.Value />
            </Select.Trigger>
            <Select.Content>
              {#each inputModeOptions as option (option.value)}
                <Select.Item value={option.value} label={option.label}>{option.label}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
      </div>
      {#if assessment && editInputMode !== assessment.input_mode}
        <p role="alert" class="rounded-md border border-amber-500/50 bg-amber-500/10 px-2 py-1.5 text-xs text-amber-700 dark:text-amber-400">
          {#if editInputMode === "direct"}
            Modus-Wechsel auf „Note direkt“: Aufgaben und eingetragene Punkte ({affectedTaskPoints ?? 0})
            bleiben gespeichert, werden aber nicht mehr verwendet; die bisher berechneten Noten
            bleiben als direkt erfasste Noten stehen. Im Klassenraster kann die Note danach direkt
            bearbeitet werden.
          {:else}
            Modus-Wechsel auf „aus Punkten berechnet“: Die Noten werden erneut aus den
            eingetragenen Punkten berechnet (unvollständige Punkte → keine Note).
          {/if}
        </p>
      {/if}
      {#if editInputMode === "direct"}
        <p class="text-xs text-muted-foreground">
          Einfache Leistung: Es werden keine Punkte und Aufgaben erfasst — die Note wird direkt im
          Notenraster der Klasse eingetragen (Klassen → Übersicht).
        </p>
      {:else}
        <p class="text-xs text-muted-foreground">
          Erreichbare Punkte und Notenschlüssel richten Sie direkt im Notenschlüssel-Bereich
          auf dieser Seite ein.
        </p>
      {/if}
      {#if editError}
        <p role="alert" class="text-xs text-destructive">{editError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (editOpen = false)}>Abbrechen</Button>
        <Button type="submit">Speichern</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={gradeDialogOpen}>
  <Dialog.Content class="sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>Einzelnote erfassen</Dialog.Title>
      <Dialog.Description>
        {#if gradeDialogStudentId !== null}
          Mündliche Einzelnote für {formatStudentName(
            avgRows.find((r) => r.student_id === gradeDialogStudentId) ?? {
              student_id: gradeDialogStudentId,
              first_name: "",
              last_name: "",
            },
            nameMode,
          )}.
        {/if}
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleGradeDialogSubmit}>
      <div class="flex flex-col gap-3">
        <div class="flex flex-col gap-1.5">
          <Label for="grade-value" class="text-xs text-muted-foreground">Note</Label>
          <Input
            id="grade-value"
            type="text"
            inputmode="decimal"
            bind:value={gradeDialogValue}
            placeholder="z. B. 2,25"
            required
            aria-label="Note (Pflicht)"
            class="h-8 tabular-nums"
            autofocus
          />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="grade-date" class="text-xs text-muted-foreground">Datum</Label>
          <Input id="grade-date" type="date" bind:value={gradeDialogDate} required class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="grade-note" class="text-xs text-muted-foreground">Notiz</Label>
          <Input
            id="grade-note"
            bind:value={gradeDialogNote}
            placeholder="optional"
            aria-label="Notiz (optional)"
            class="h-8"
          />
        </div>
      </div>
      {#if gradeDialogError}
        <p role="alert" class="text-xs text-destructive">{gradeDialogError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (gradeDialogOpen = false)}>Abbrechen</Button>
        <Button type="submit">Speichern</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={taskDialogOpen}>
  <Dialog.Content class="sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>{taskDialogMode === "create" ? "Aufgabe anlegen" : "Aufgabe bearbeiten"}</Dialog.Title>
      <Dialog.Description>
        {taskDialogMode === "create"
          ? "Neue Aufgabe der Leistung mit Titel und Maximalpunktzahl. Die Nummer wird automatisch vergeben."
          : "Titel oder Maximalpunktzahl der Aufgabe anpassen. Die Nummer ändert sich nur per Drag-and-Drop in der Liste."}
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleTaskSubmit}>
      <div class="flex flex-col gap-3">
        <div class="flex flex-col gap-1.5">
          <Label for="task-max" class="text-xs text-muted-foreground">Max-Punkte</Label>
          <Input
            id="task-max"
            type="number"
            step="any"
            bind:value={formMaxPoints}
            required
            class="h-8"
          />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="task-title" class="text-xs text-muted-foreground">Titel</Label>
          <Input
            id="task-title"
            bind:value={formTaskTitle}
            placeholder="optional"
            aria-label="Aufgabentitel"
            class="h-8"
          />
        </div>
      </div>
      {#if taskDialogError}
        <p role="alert" class="text-xs text-destructive">{taskDialogError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (taskDialogOpen = false)}>Abbrechen</Button>
        <Button type="submit">{taskDialogMode === "create" ? "Anlegen" : "Speichern"}</Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<Dialog.Root bind:open={bulkTaskDialogOpen}>
  <Dialog.Content class="max-h-[85vh] overflow-y-auto sm:max-w-[42rem]">
    <Dialog.Header>
      <Dialog.Title>Mehrere Aufgaben anlegen</Dialog.Title>
      <Dialog.Description>
        Eine Aufgabe pro Zeile: Titel und Maximalpunktzahl durch Tab oder Leerzeichen getrennt,
        z.&nbsp;B. „Aufgabe 1 5“ oder „Textaufgabe&lt;Tab&gt;7“. Zeile nur mit Zahl = Aufgabe ohne
        Titel. Deutsches Komma erlaubt („12,5“).
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleBulkTaskSubmit}>
      <div class="flex flex-col gap-1.5">
        <Label for="bulk-task-text" class="text-xs text-muted-foreground">Aufgabenliste</Label>
        <Textarea
          id="bulk-task-text"
          bind:value={bulkTaskText}
          rows={8}
          placeholder={"Aufgabe 1 5\nAufgabe 2 10\nTextaufgabe\t7\n12,5"}
          aria-label="Aufgabenliste"
          class="max-h-56 font-mono text-xs"
        />
      </div>
      {#if parsedBulkTasks.length > 0}
        <div class="flex flex-col gap-1.5">
          <p class="text-xs text-muted-foreground">
            {validBulkTasks.length}
            {validBulkTasks.length === 1 ? "Aufgabe wird" : "Aufgaben werden"} angelegt{#if invalidBulkCount > 0}
              , {invalidBulkCount}
              {invalidBulkCount === 1 ? "ungültige Zeile wird" : "ungültige Zeilen werden"} übersprungen
            {/if}. Summe der Maximalpunkte: <strong class="font-medium text-foreground">{formatNumDe(validBulkSum)}</strong>
          </p>
          <div class="max-h-48 overflow-y-auto rounded-md border">
            <Table>
              <TableHeader>
                <TableRow class="hover:bg-transparent">
                  <TableHead class="h-8 w-10 px-2 text-xs">Nr</TableHead>
                  <TableHead class="h-8 px-2 text-xs">Titel</TableHead>
                  <TableHead class="h-8 px-2 text-right text-xs">Punkte</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {#each parsedBulkTasks as task, i (i)}
                  <TableRow class={cn(!task.valid && "text-destructive")}>
                    <TableCell class="px-2 py-1 text-xs tabular-nums text-muted-foreground">{i + 1}</TableCell>
                    <TableCell class="px-2 py-1 text-sm">
                      {task.valid ? (task.title ?? "—") : task.line}
                    </TableCell>
                    <TableCell class="px-2 py-1 text-right text-sm tabular-nums">
                      {task.valid ? formatNumDe(task.maxPoints) : "— ungültig"}
                    </TableCell>
                  </TableRow>
                {/each}
              </TableBody>
            </Table>
          </div>
        </div>
      {/if}
      {#if bulkTaskError}
        <p role="alert" class="text-xs text-destructive">{bulkTaskError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (bulkTaskDialogOpen = false)}>Abbrechen</Button>
        <Button type="submit" disabled={validBulkTasks.length === 0 || bulkTaskImporting}>
          {bulkTaskImporting ? "Wird angelegt …" : "Übernehmen"}
        </Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

{#if taskToDelete}
  <div
    class="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
    role="dialog"
    aria-modal="true"
    aria-label="Aufgabe löschen bestätigen"
  >
    <div class="w-full max-w-sm rounded-md border bg-background p-4 shadow-lg">
      <h2 class="text-sm font-semibold">Aufgabe {taskToDelete.nr} löschen?</h2>
      <p class="mt-1 text-sm text-muted-foreground">
        Alle eingetragenen Punkte dieser Aufgabe werden mitgelöscht; dadurch können berechnete
        Noten entfallen.
      </p>
      {#if deleteTaskError}
        <p role="alert" class="mt-2 text-xs text-destructive">{deleteTaskError}</p>
      {/if}
      <div class="mt-4 flex justify-end gap-2">
        <Button variant="outline" size="sm" onclick={() => (taskToDelete = null)}>Abbrechen</Button>
        <Button variant="destructive" size="sm" onclick={() => void handleDeleteTask()}>
          Löschen
        </Button>
      </div>
    </div>
  </div>
{/if}

<DeleteExamDialog
  bind:exam={deleteTarget}
  label={assessment ? assessmentLabel(assessment) : ""}
  gradeCount={affectedGrades}
  taskPointCount={affectedTaskPoints}
  onDeleted={() => void handleExamDeleted()}
/>

{#if assessment}
  <QuickTimeEntrySheet
    bind:open={timeSheetOpen}
    exam={assessment}
    subtitle={`${assessmentLabel(assessment)} — Klasse ${className(assessment.class_id)}`}
  />
{/if}
