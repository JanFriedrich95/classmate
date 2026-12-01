<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import {
    addExamTask,
    deleteExamTask,
    errorMessage,
    examPointOverview,
    listClasses,
    listExams,
    listGradingSchemes,
    listSubjects,
    reorderExamTasks,
    setTaskPoints,
    updateExam,
    updateExamTask,
    weightPercent,
    type Class,
    type Exam,
    type ExamPointOverview,
    type ExamPointOverviewRow,
    type ExamPointOverviewTask,
    type GradingScheme,
    type InputMode,
    type Subject,
  } from "$lib/ipc";
  import { dragHandle, dragHandleZone, type DndEvent } from "svelte-dnd-action";
  import { flip } from "svelte/animate";
  import { formatWeightingWithPercent } from "$lib/weighting-model.js";
  import { EXAM_KINDS } from "$lib/exam-kinds.js";
  import { formatDateDe as formatDate } from "$lib/date-format.js";
  import {
    effectiveThresholds,
    formatNumDe,
    formatSchemeValue,
    schemeGradeBoundaries,
    schemeValueForSumThresholds,
  } from "$lib/grading-model.js";
  import { scoreColorBarClass, scoreColorClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { cn } from "$lib/utils.js";
  import DeleteExamDialog from "$lib/components/delete-exam-dialog.svelte";
  import GradeThresholdFields from "$lib/components/grade-threshold-fields.svelte";
  import WeightingInfo from "$lib/components/weighting-info.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";
  import ArrowLeftIcon from "@lucide/svelte/icons/arrow-left";
  import GripVerticalIcon from "@lucide/svelte/icons/grip-vertical";
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";

  /** Wählbare Leistungsarten — zentral in exam-kinds.ts gepflegt. */
  const assessmentKinds = EXAM_KINDS;

  // Notenschlüssel: nur noch max_points (Nenner für den Prozentwert) wird pro Arbeit gesetzt;
  // die Umrechnung in den Notenwert läuft über das Schema der Klasse (overview.scheme).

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
  // Eingabepuffer der Punktezellen, Schlüssel `${student_id}:${task_id}`; leer = nicht eingetragen.
  let drafts = $state<Record<string, string>>({});

  let error = $state<string | null>(null);
  // Fehler des Notenschlüssels (inline unter den Eingabefeldern).
  let keyError = $state<string | null>(null);
  // Fehler des Punkte-Rasters (inline über der Tabelle).
  let pointError = $state<string | null>(null);

  // Edit-Dialog (shadcn Dialog) für die Metadaten im Kopf.
  let editOpen = $state(false);
  let editError = $state<string | null>(null);
  let editClassId = $state<number | null>(null);
  let editKind = $state<string>(assessmentKinds[0]);
  let editDate = $state("");
  let editTitle = $state("");
  let editWeighting = $state<number | null>(1);
  // Erfassungsmodus (Migration 0008) und Schwellen-Overrides in PROZENT (null = Default);
  // die Einheit (Prozent/Punkte) ist reine Anzeige in GradeThresholdFields.
  let editInputMode = $state<InputMode>("points");
  let editGrade1From = $state<number | null>(null);
  let editGrade6Upto = $state<number | null>(null);
  // Welches Schwellenfeld zuletzt eine ungültige Eingabe enthielt.
  let editThresholdInvalid = $state<"grade1" | "grade6" | null>(null);
  // Prozentwirkung der Gewichtung im Kopf (bestehend) und im Edit-Dialog (live, debounced).
  let headerPercent = $state<number | null>(null);
  let editPercent = $state<number | null>(null);
  let percentTimer: ReturnType<typeof setTimeout> | undefined;

  // Notenschlüssel: Eingabepuffer für max_points (leer = nicht gesetzt).
  let keyMaxDraft = $state("");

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

  const assessmentId = $derived(Number(page.params.id));
  const tasks = $derived(overview?.tasks ?? []);
  const rows = $derived(overview?.rows ?? []);
  // Summe der Aufgaben-Maxima als Vergleichswert zum Notenschlüssel.
  const tasksMaxSum = $derived(tasks.reduce((acc, t) => acc + t.max_points, 0));
  // Nenner für die Summen-Warnung (Bonuspunkte): max_points, hilfsweise Summe der
  // Aufgaben-Maxima — gleiche Regel wie bei der Notenberechnung (schemeValueForSumLocal).
  const pointsDenominator = $derived.by(() => {
    const mp = overview?.max_points ?? null;
    if (mp !== null && Number.isFinite(mp) && mp > 0) return mp;
    return tasksMaxSum > 0 ? tasksMaxSum : null;
  });
  // Ist die Leistung eine direkte Leistung (Note direkt im Raster, Migration 0008)?
  const isDirect = $derived(assessment?.input_mode === "direct");
  // Effektive Schwellentabelle der Leistung (pro-Leistungs-Overrides bei 'points' + 'grade').
  const effectiveSchemeThresholds = $derived(
    overview && overview.scheme.kind === "grade"
      ? effectiveThresholds(overview.scheme, overview.grade1_from, overview.grade6_upto)
      : (overview?.scheme.thresholds ?? []),
  );
  // Effektive Benotungsschwellen („1 ab X %“, „6 bis Y %“) für Anzeige/Dialog-Vorbelegung.
  const effectiveBoundaries = $derived(
    overview && overview.scheme.kind === "grade"
      ? effectiveGradeThresholdsLocal(overview.scheme, overview.grade1_from, overview.grade6_upto)
      : null,
  );
  // Notenschema der im Edit-Dialog gewählten Klasse (steuert Schwellenfelder/KMK-Referenz).
  const editScheme = $derived(
    schemes.find(
      (s) => s.id === classes.find((c) => c.id === editClassId)?.grading_scheme_id,
    ) ?? null,
  );

  /** Klasse des Edit-Dialogs und daraus abgeleitetes Fach (Migration 0010: Fach folgt aus der Klasse). */
  const editClass = $derived(classes.find((c) => c.id === editClassId) ?? null);
  const editSubject = $derived(
    editClass ? subjects.find((s) => s.id === editClass.subject_id) ?? null : null,
  );

  const inputModeOptions: { value: InputMode; label: string }[] = [
    { value: "points", label: "Berechnete Leistung (aus Punkten)" },
    { value: "direct", label: "Einfache Leistung (Note direkt)" },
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

  // Vom Löschen der Leistung betroffene Datensätze, direkt aus den geladenen Detaildaten
  // (overview) abgeleitet — keine zusätzliche Query nötig. Noten mit exam_id entstehen genau
  // dann, wenn alle Aufgabenpunkte vorliegen (r.grade !== null).
  const affectedGrades = $derived(overview?.rows.filter((r) => r.grade !== null).length ?? null);
  const affectedTaskPoints = $derived(
    overview?.rows.reduce((acc, r) => acc + r.points.filter((p) => p !== null).length, 0) ?? null,
  );

  // Aufgaben-Statistik: je Aufgabe der Durchschnitt der eingetragenen Punkte.
  const taskStats = $derived.by(() => {
    const o = overview;
    if (!o) return [] as { task: ExamPointOverviewTask; avg: number | null; count: number }[];
    return o.tasks.map((task, i) => {
      const values = o.rows.map((r) => r.points[i] ?? null).filter((p): p is number => p !== null);
      const avg = values.length > 0 ? values.reduce((a, b) => a + b, 0) / values.length : null;
      return { task, avg, count: values.length };
    });
  });

  // Mapping zwischen den number|null-IDs und den string-Werten der Selects (UI-Grenze).
  function idToValue(id: number | null): string {
    return id === null ? "" : String(id);
  }

  function valueToId(value: string): number | null {
    return value === "" ? null : Number(value);
  }

  function className(id: number): string {
    return allClasses.find((c) => c.id === id)?.name ?? classes.find((c) => c.id === id)?.name ?? "—";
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

  /** Durchschnitt mit zwei Nachkommastellen (deutsches Komma). */
  function formatAvg(n: number): string {
    return (Math.round(n * 100) / 100).toFixed(2).replace(".", ",");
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
   * EFFEKTIVE Schwellentabelle (overview.scheme + pro-Leistungs-Overrides bei 'grade').
   */
  function schemeValueForSumLocal(sum: number): number | null {
    const o = overview;
    if (!o) return null;
    return schemeValueForSumThresholds(
      o.scheme,
      effectiveSchemeThresholds,
      sum,
      o.max_points,
      tasksMaxSum,
    );
  }

  /** Schwellen vorbelegen (in Prozent): gespeicherter Override, sonst Schema-Default der Klasse. */
  function prefillEditThresholds(scheme: GradingScheme | null, exam: Exam) {
    if (scheme && scheme.kind === "grade") {
      const [d1, d6] = schemeGradeBoundaries(scheme);
      editGrade1From = exam.grade1_from !== null ? exam.grade1_from : d1;
      editGrade6Upto = exam.grade6_upto !== null ? exam.grade6_upto : d6;
    } else {
      editGrade1From = null;
      editGrade6Upto = null;
    }
    editThresholdInvalid = null;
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

  /** true, wenn die Punktsumme den Nenner (max_points) überschreitet (Bonuspunkte -> Warnung). */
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
      return;
    }
    try {
      // listExams mit includeArchived: Leistungen archivierter Klassen müssen über das
      // Archiv auflösbar bleiben; die Klassenauswahl für Dropdowns bleibt auf aktive beschränkt.
      const [loadedClasses, loadedAllClasses, loadedSubjects, loadedSchemes, loadedAssessments] =
        await Promise.all([
          listClasses(),
          listClasses(true),
          listSubjects(),
          listGradingSchemes(),
          listExams(null, null, true),
        ]);
      if (seq !== loadSeq) return;
      classes = loadedClasses;
      allClasses = loadedAllClasses;
      subjects = loadedSubjects;
      schemes = loadedSchemes;
      const found = loadedAssessments.find((e) => e.id === id) ?? null;
      assessment = found;
      assessmentMissing = found === null;
      if (found === null) {
        overview = null;
        return;
      }
      syncKeyDrafts(found);
      const loadedOverview = await examPointOverview(found.id);
      if (seq !== loadSeq) return;
      overview = loadedOverview;
      rebuildDrafts();
      // Prozentwirkung der Gewichtung im Kopf (bestehende Gewichtung ersetzt sich selbst).
      headerPercent = await weightPercent(
        found.class_id,
        found.weighting,
        null,
        found.weighting,
      ).catch(() => null);
      error = null;
    } catch (e) {
      if (seq !== loadSeq) return;
      error = errorMessage(e);
    }
  }

  // ---------- Kopf: Edit-Dialog ----------

  /** Klasse im Edit-Dialog gewechselt: Schwellen-Entwürfe an das Schema der neuen Klasse anpassen. */
  function handleEditClassChange(value: string) {
    editClassId = valueToId(value);
    const current = assessment;
    if (current) prefillEditThresholds(editScheme, current);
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
    prefillEditThresholds(editScheme, current);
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
    // Schwellen nur bei 'points' + 'grade'-Schema übergeben; sonst null (Backend normalisiert).
    let grade1From: number | null = null;
    let grade6Upto: number | null = null;
    if (editInputMode === "points" && editScheme?.kind === "grade") {
      // Einheit (Prozent/Punkte) und Umrechnung liegen in GradeThresholdFields; die Werte
      // sind bereits Prozent. Schwellen bleiben strikt 0..=100 (bzw. 0..maxPoints in Punkten).
      if (editThresholdInvalid === "grade1") {
        editError = "„1 ab“ muss eine Zahl zwischen 0 und 100 sein (im Punkt-Modus: 0 bis max_points).";
        return;
      }
      if (editThresholdInvalid === "grade6") {
        editError = "„6 bis“ muss eine Zahl zwischen 0 und 100 sein (im Punkt-Modus: 0 bis max_points).";
        return;
      }
      grade1From = editGrade1From;
      grade6Upto = editGrade6Upto;
    }
    try {
      await updateExam(current.id, {
        classId,
        date: editDate,
        kind: editKind,
        title: editTitle.trim() || null,
        weighting: editWeighting,
        // Notenschlüssel unverändert mitgeben, damit er durch das Speichern nicht geleert wird;
        // bei 'direct' wird max_points im Backend ohnehin auf null gesetzt.
        maxPoints: editInputMode === "direct" ? null : current.max_points,
        inputMode: editInputMode,
        grade1From,
        grade6Upto,
      });
      editOpen = false;
      await reload(assessmentId);
    } catch (e) {
      editError = errorMessage(e);
    }
  }

  // ---------- Notenschlüssel ----------

  function syncKeyDrafts(e: Exam) {
    keyMaxDraft = e.max_points === null ? "" : formatNum(e.max_points);
  }

  function resetKeyDraft() {
    const current = assessment;
    if (!current) return;
    keyMaxDraft = current.max_points === null ? "" : formatNum(current.max_points);
  }

  /** Speichert das Notenschlüssel-Feld max_points per onBlur (leer = nicht gesetzt). */
  async function handleKeyBlur() {
    const current = assessment;
    if (!current) return;
    const raw = keyMaxDraft.trim();
    const parsed = parsePointsInput(raw);
    if ("error" in parsed) {
      keyError = `„${raw}“ ist keine gültige Zahl.`;
      resetKeyDraft();
      return;
    }
    const value = parsed.value;
    if (value === current.max_points) {
      // Unverändert: nur Anzeige normalisieren, kein Schreibzugriff.
      resetKeyDraft();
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
        maxPoints: value,
        // Modus und Schwellen unverändert mitgeben, damit sie nicht auf Defaults zurückgesetzt werden.
        inputMode: current.input_mode,
        grade1From: current.grade1_from,
        grade6Upto: current.grade6_upto,
      });
      keyError = null;
      error = null;
      await reload(assessmentId);
    } catch (e) {
      keyError = errorMessage(e);
      resetKeyDraft();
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
    const complete =
      o.tasks.length > 0 &&
      row.points.length === o.tasks.length &&
      row.points.every((p) => p !== null);
    const sum = complete ? row.points.reduce((acc: number, p) => acc + (p ?? 0), 0) : null;
    const grade = sum === null ? null : schemeValueForSumLocal(sum);
    row.sum = sum;
    row.grade = grade;
  }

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
    try {
      await setTaskPoints(task.id, row.student_id, value);
      row.points[taskIndex] = value;
      recomputeRow(row);
      drafts[key] = value === null ? "" : formatNum(value);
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

<a href="/assessments" class="inline-flex items-center gap-1 text-sm text-muted-foreground hover:text-foreground">
  <ArrowLeftIcon class="size-4" /> Alle Leistungen
</a>

{#if error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error}
  </p>
{/if}

{#if assessment}
  <section class="overflow-hidden rounded-md border bg-background" aria-label="Metadaten">
    <div class="flex flex-wrap items-center justify-between gap-x-3 border-b px-3 py-2">
      <h1 class="text-sm font-semibold">{assessmentLabel(assessment)}</h1>
      <div class="flex items-center gap-1">
        <span
          class="rounded-md border px-1.5 py-0.5 text-xs text-muted-foreground"
          title={isDirect
            ? "Einfache Leistung: Die Note wird direkt im Notenraster der Klasse erfasst."
            : "Berechnete Leistung: Die Note wird aus den Aufgabenpunkten über das Notenschema der Klasse berechnet."}
        >
          {isDirect ? "Note direkt" : "Aus Punkten berechnet"}
        </span>
        <Button variant="outline" size="sm" onclick={openEditDialog}>
          <PencilIcon /> Bearbeiten
        </Button>
        <Button
          variant="ghost"
          size="icon-sm"
          class="text-destructive hover:bg-destructive/10 hover:text-destructive"
          onclick={() => (deleteTarget = assessment)}
          aria-label={`Leistung löschen: ${assessmentLabel(assessment)}`}
          title="Leistung löschen"
        >
          <Trash2Icon />
        </Button>
      </div>
    </div>
    <dl class="grid grid-cols-2 gap-x-4 gap-y-2 px-3 py-3 text-sm sm:grid-cols-3 lg:grid-cols-6">
      <div>
        <dt class="text-xs text-muted-foreground">Klasse</dt>
        <dd>
          <a
            class="underline underline-offset-2 hover:text-foreground"
            href={`/classes/${assessment.class_id}`}
            title={`Zur Klasse ${className(assessment.class_id)}`}
          >
            {className(assessment.class_id)}
          </a>
          {#if assessmentClassArchived}
            <span
              class="ml-1 rounded-md border border-amber-500/50 bg-amber-500/10 px-1.5 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-400"
              title="Die Klasse dieser Leistung ist archiviert (nur über den Archiv-Bereich erreichbar)."
            >
              Archiviert
            </span>
          {/if}
        </dd>
      </div>
      <div>
        <dt class="text-xs text-muted-foreground">Fach</dt>
        <dd>{subjectName(assessment.subject_id)}</dd>
      </div>
      <div>
        <dt class="text-xs text-muted-foreground">Art</dt>
        <dd>{assessment.kind}</dd>
      </div>
      <div>
        <dt class="text-xs text-muted-foreground">Datum</dt>
        <dd class="whitespace-nowrap">{formatDate(assessment.date)}</dd>
      </div>
      <div>
        <dt class="text-xs text-muted-foreground">Thema</dt>
        <dd>{assessment.title ?? "—"}</dd>
      </div>
      <div>
        <dt class="text-xs text-muted-foreground">
          <span class="inline-flex items-center gap-1">Gewichtung <WeightingInfo /></span>
        </dt>
        <dd class="tabular-nums">
          {formatWeightingWithPercent(assessment.weighting, headerPercent)}
        </dd>
      </div>
    </dl>
  </section>

  {#if !isDirect}
  <section class="overflow-hidden rounded-md border bg-background" aria-label="Notenschlüssel">
    <div class="border-b px-3 py-2">
      <h2 class="text-sm font-semibold">Notenschlüssel</h2>
    </div>
    <div class="p-3">
      <div class="grid gap-3 sm:grid-cols-3">
        <div class="flex flex-col gap-1.5">
          <Label for="key-max" class="text-xs text-muted-foreground">Erreichbare Punkte gesamt</Label>
          <Input
            id="key-max"
            type="text"
            inputmode="decimal"
            placeholder="optional"
            aria-label="Erreichbare Punkte gesamt (Nenner für den Prozentwert)"
            bind:value={keyMaxDraft}
            onblur={() => void handleKeyBlur()}
            class="h-8"
          />
        </div>
      </div>
      {#if overview}
        <p class="mt-2 text-xs text-muted-foreground">
          Umrechnung über das Notenschema der Klasse: <span class="font-medium">{overview.scheme.name}</span>
          ({overview.scheme.kind === "points" ? "Notenpunkte, größer ist besser" : "Noten, kleiner ist besser"})
          — Prozentanteil der Punktsumme → Wert laut Schwellentabelle.
        </p>
      {/if}
      {#if effectiveBoundaries}
        <p class="mt-1 text-xs text-muted-foreground">
          Effektive Schwellen dieser Leistung: 1 ab {formatNumDe(effectiveBoundaries[0])} % · 6 bis{" "}
          {formatNumDe(effectiveBoundaries[1])} %
          {#if overview && (overview.grade1_from !== null || overview.grade6_upto !== null)}
            (pro-Leistungs-Override, ansonsten Schema-Default)
          {:else}
            (Schema-Default der Klasse)
          {/if}
          — änderbar im Bearbeiten-Dialog.
        </p>
      {/if}
      {#if tasks.length > 0}
        <p class="mt-2 text-xs text-muted-foreground">
          Summe der Aufgaben-Maxima: {formatNum(tasksMaxSum)} P
        </p>
      {/if}
      {#if keyError}
        <p role="alert" class="mt-2 text-xs text-destructive">{keyError}</p>
      {/if}
    </div>
  </section>

  <section class="overflow-hidden rounded-md border bg-background" aria-label="Aufgaben">
    <div class="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-2">
      <h2 class="text-sm font-semibold">Aufgaben</h2>
      <Button size="sm" onclick={openCreateTaskDialog}>
        <PlusIcon /> Aufgabe anlegen
      </Button>
    </div>
    <div class="p-3">
      {#if reorderError}
        <p role="alert" class="mb-2 text-xs text-destructive">{reorderError}</p>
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
            {#each dndTasks as task (task.id)}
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

  <section class="overflow-hidden rounded-md border bg-background" aria-label="Punkte-Raster">
    <div class="border-b px-3 py-2">
      <h2 class="text-sm font-semibold">Punkte-Raster</h2>
    </div>
    <div class="overflow-x-auto p-3">
      {#if pointError}
        <p role="alert" class="mb-2 text-xs text-destructive">{pointError}</p>
      {/if}
      {#if tasks.length === 0}
        <p class="text-sm text-muted-foreground">Zuerst Aufgaben anlegen, um Punkte zu erfassen.</p>
      {:else if rows.length === 0}
        <p class="text-sm text-muted-foreground">Keine Schüler in dieser Klasse.</p>
      {:else if overview}
        <Table>
          <TableHeader>
            <TableRow class="hover:bg-transparent">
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
            {#each rows as row (row.student_id)}
              <TableRow>
                <TableCell class="px-2 py-1 whitespace-nowrap">
                  {row.last_name}, {row.first_name}
                </TableCell>
                {#each tasks as task, i (task.id)}
                  {@const key = `${row.student_id}:${task.id}`}
                  {@const overMax = cellOverMax(row, i)}
                  {@const entered = row.points[i]}
                  <TableCell class="px-1 py-1 text-center">
                    <Input
                      type="text"
                      inputmode="decimal"
                      aria-label={`Punkte für ${row.first_name} ${row.last_name}, Aufgabe ${task.nr}`}
                      bind:value={drafts[key]}
                      onblur={() => void handlePointBlur(row, i)}
                      title={overMax && entered !== null
                        ? `${formatNum(entered)}/${formatNum(task.max_points)} Punkte (über Maximum)`
                        : undefined}
                      class={cn(
                        "h-7 w-16 px-1 text-center tabular-nums",
                        overMax &&
                          "border-amber-500/50 bg-amber-500/10 text-amber-700 focus-visible:border-amber-500/50 focus-visible:ring-amber-500/20 dark:text-amber-400",
                      )}
                    />
                  </TableCell>
                {/each}
                {@const overSum = sumOverMax(row)}
                <TableCell
                  class={cn(
                    "px-2 py-1 text-right tabular-nums",
                    overSum && "font-medium text-amber-700 dark:text-amber-400",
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
                    row.grade === null && "text-muted-foreground",
                    gradeColorClass(row.grade),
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

  <div class="grid items-start gap-4 lg:grid-cols-2">
    <section class="overflow-hidden rounded-md border bg-background" aria-label="Notenspiegel">
      <div class="border-b px-3 py-2">
        <h2 class="text-sm font-semibold">Notenspiegel</h2>
      </div>
      <div class="p-3">
        {#if overview && rows.length > 0}
          <div class="flex flex-col gap-1">
            {#each gradeBuckets as bucket (bucket.grade)}
              <div class="flex items-center gap-2">
                <span
                  class={cn(
                    "w-9 rounded-sm px-0.5 text-right text-xs tabular-nums",
                    gradeColorClass(bucket.grade) ?? "text-muted-foreground",
                  )}
                >
                  {bucket.label}
                </span>
                <div class="h-3 flex-1 overflow-hidden rounded-full bg-muted" aria-hidden="true">
                  <div
                    class={cn("h-full rounded-full", gradeBarClass(bucket.grade) ?? "bg-primary")}
                    style:width={`${(bucket.count / maxBucketCount) * 100}%`}
                  ></div>
                </div>
                <span class="w-6 text-xs tabular-nums">{bucket.count}</span>
              </div>
            {/each}
          </div>
          <p class="mt-2 text-xs text-muted-foreground">
            Mitgeschrieben: {mitgeschrieben} von {rows.length}
          </p>
        {:else}
          <p class="text-sm text-muted-foreground">Noch keine Noten berechnet.</p>
        {/if}
      </div>
    </section>

    <section class="overflow-hidden rounded-md border bg-background" aria-label="Aufgaben-Statistik">
      <div class="border-b px-3 py-2">
        <h2 class="text-sm font-semibold">Aufgaben-Statistik</h2>
      </div>
      <div class="p-3">
        {#if taskStats.length > 0}
          <Table>
            <TableHeader>
              <TableRow class="hover:bg-transparent">
                <TableHead class="h-8 px-2 text-xs">Aufgabe</TableHead>
                <TableHead class="h-8 px-2 text-right text-xs">Ø Punkte</TableHead>
                <TableHead class="h-8 px-2 text-right text-xs">Erfasst</TableHead>
                <TableHead class="h-8 px-2 text-right text-xs">Max</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {#each taskStats as stat (stat.task.id)}
                <TableRow>
                  <TableCell class="px-2 py-1 whitespace-nowrap">
                    {stat.task.nr}{stat.task.title ? ` — ${stat.task.title}` : ""}
                  </TableCell>
                  <TableCell class="px-2 py-1 text-right tabular-nums">
                    {stat.avg === null ? "—" : formatAvg(stat.avg)}
                  </TableCell>
                  <TableCell class="px-2 py-1 text-right tabular-nums">
                    {stat.count}/{rows.length}
                  </TableCell>
                  <TableCell class="px-2 py-1 text-right tabular-nums">
                    {formatNum(stat.task.max_points)}
                  </TableCell>
                </TableRow>
              {/each}
            </TableBody>
          </Table>
        {:else}
          <p class="text-sm text-muted-foreground">Noch keine Aufgaben angelegt.</p>
        {/if}
      </div>
    </section>
  </div>
  {:else}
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
            items={classes.map((c) => ({ value: String(c.id), label: c.name }))}
            value={idToValue(editClassId)}
            onValueChange={handleEditClassChange}
          >
            <Select.Trigger id="edit-class" size="sm" class="w-full">
              <Select.Value placeholder="Klasse wählen…" />
            </Select.Trigger>
            <Select.Content>
              {#each classes as cls (cls.id)}
                <Select.Item value={String(cls.id)} label={cls.name}>{cls.name}</Select.Item>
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
      {:else if editScheme?.kind === "grade"}
        <GradeThresholdFields
          scheme={editScheme}
          maxPoints={assessment?.max_points ?? null}
          bind:grade1From={editGrade1From}
          bind:grade6Upto={editGrade6Upto}
          bind:invalidField={editThresholdInvalid}
        />
        <p class="text-xs text-muted-foreground">
          Schema „{editScheme.name}“: vorausgefüllt mit den effektiven Schwellen (Override bzw.
          Schema-Default); leer lassen = Default der Klasse. Die Noten-Vorschau im Punkte-Raster
          rechnet mit diesen Schwellen live mit. Gespeichert werden die Schwellen immer als
          Prozentsatz.
        </p>
      {:else if editScheme?.kind === "points"}
        <div class="flex flex-col gap-1.5">
          <p class="text-xs text-muted-foreground">
            Schema „{editScheme.name}“ (Notenpunkte): KMK-Tabelle, nicht übersteuerbar.
          </p>
          <div class="max-h-40 overflow-y-auto rounded-md border">
            <Table>
              <TableHeader>
                <TableRow class="hover:bg-transparent">
                  <TableHead class="h-7 px-2 text-xs">Punkte</TableHead>
                  <TableHead class="h-7 px-2 text-right text-xs">ab Prozent</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {#each [...editScheme.thresholds].sort((a, b) => b.value - a.value) as t (t.value)}
                  <TableRow>
                    <TableCell class="px-2 py-0.5 text-xs tabular-nums">{formatNumDe(t.value)}</TableCell>
                    <TableCell class="px-2 py-0.5 text-right text-xs tabular-nums">
                      {formatNumDe(t.min_percent)} %
                    </TableCell>
                  </TableRow>
                {/each}
              </TableBody>
            </Table>
          </div>
        </div>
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
