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
    listSubjects,
    setTaskPoints,
    updateExam,
    updateExamTask,
    weightPercent,
    type Class,
    type Exam,
    type ExamPointOverview,
    type ExamPointOverviewRow,
    type ExamPointOverviewTask,
    type Subject,
  } from "$lib/ipc";
  import { formatWeightingWithPercent } from "$lib/weighting-model.js";
  import { formatSchemeValue, schemeValueForSum } from "$lib/grading-model.js";
  import { scoreColorBarClass, scoreColorClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { cn } from "$lib/utils.js";
  import DeleteExamDialog from "$lib/components/delete-exam-dialog.svelte";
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
  import PencilIcon from "@lucide/svelte/icons/pencil";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";

  const assessmentKinds = ["Klausur", "Test", "Mündlich", "Referat", "Hausaufgabe", "Sonstiges"];

  // Notenschlüssel: nur noch max_points (Nenner für den Prozentwert) wird pro Arbeit gesetzt;
  // die Umrechnung in den Notenwert läuft über das Schema der Klasse (overview.scheme).

  // Aktive Klassen für die Auswahlfelder (Dropdowns zeigen nie archivierte Klassen) …
  let classes = $state<Class[]>([]);
  // … und zusätzlich alle Klassen inkl. Archiv, nur für Anzeigename und Archiv-Badge.
  let allClasses = $state<Class[]>([]);
  let subjects = $state<Subject[]>([]);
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
  let editSubjectId = $state<number | null>(null);
  let editKind = $state(assessmentKinds[0]);
  let editDate = $state("");
  let editTitle = $state("");
  let editWeighting = $state<number | null>(1);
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
  let formNr = $state<number | null>(null);
  let formTaskTitle = $state("");
  let formMaxPoints = $state<number | null>(null);
  let taskDialogError = $state<string | null>(null);
  let taskToDelete = $state<ExamPointOverviewTask | null>(null);
  let deleteTaskError = $state<string | null>(null);

  // Lösch-Bestätigung der ganzen Leistung (AlertDialog, oben rechts im Kopf).
  let deleteTarget = $state<Exam | null>(null);

  const assessmentId = $derived(Number(page.params.id));
  const tasks = $derived(overview?.tasks ?? []);
  const rows = $derived(overview?.rows ?? []);
  // Summe der Aufgaben-Maxima als Vergleichswert zum Notenschlüssel.
  const tasksMaxSum = $derived(tasks.reduce((acc, t) => acc + t.max_points, 0));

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

  /** ISO-Datum (JJJJ-MM-TT) als TT.MM.JJJJ. */
  function formatDate(iso: string): string {
    const [year, month, day] = iso.split("-");
    return `${day}.${month}.${year}`;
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
            current.subject_id,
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

  /**
   * Notenwert aus der Punktsumme — gespiegelt zu scheme_value_for_sum in
   * src-tauri/src/commands/mod.rs: Prozentanteil (Summe / Nenner) -> Wert über die
   * Schwellentabelle des Notenschemas der Klasse (overview.scheme).
   */
  function schemeValueForSumLocal(sum: number): number | null {
    const o = overview;
    if (!o) return null;
    return schemeValueForSum(o.scheme, sum, o.max_points, tasksMaxSum);
  }

  /** Parst eine Punkte-Eingabe: leer -> null (Eintrag entfernen), sonst Zahl; ungültig -> error. */
  function parsePointsInput(raw: string): { value: number | null } | { error: true } {
    if (raw === "") return { value: null };
    const n = Number(raw.replace(",", "."));
    if (!Number.isFinite(n)) return { error: true };
    return { value: n };
  }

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
      // Archiv auflösbar bleiben; die Klassenliste für Dropdowns bleibt auf aktive beschränkt.
      const [loadedClasses, loadedAllClasses, loadedSubjects, loadedAssessments] = await Promise.all([
        listClasses(),
        listClasses(true),
        listSubjects(),
        listExams(null, null, true),
      ]);
      if (seq !== loadSeq) return;
      classes = loadedClasses;
      allClasses = loadedAllClasses;
      subjects = loadedSubjects;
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
        found.subject_id,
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

  function openEditDialog() {
    const current = assessment;
    if (!current) return;
    editClassId = current.class_id;
    editSubjectId = current.subject_id;
    editKind = current.kind;
    editDate = current.date;
    editTitle = current.title ?? "";
    editWeighting = current.weighting;
    editError = null;
    editPercent = null;
    scheduleEditPercent();
    editOpen = true;
  }

  async function handleUpdate(event: SubmitEvent) {
    event.preventDefault();
    const current = assessment;
    const classId = editClassId;
    const subjectId = editSubjectId;
    if (!current || classId === null || subjectId === null) {
      editError = "Bitte Klasse und Fach auswählen.";
      return;
    }
    try {
      await updateExam(current.id, {
        subjectId,
        classId,
        date: editDate,
        kind: editKind,
        title: editTitle.trim() || null,
        weighting: editWeighting,
        // Notenschlüssel unverändert mitgeben, damit er durch das Speichern nicht geleert wird.
        maxPoints: current.max_points,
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
        subjectId: current.subject_id,
        classId: current.class_id,
        date: current.date,
        kind: current.kind,
        title: current.title,
        weighting: current.weighting,
        maxPoints: value,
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
    const nextNr = tasks.length > 0 ? Math.max(...tasks.map((t) => t.nr)) + 1 : 1;
    taskDialogMode = "create";
    editingTaskId = null;
    formNr = nextNr;
    formTaskTitle = "";
    formMaxPoints = null;
    taskDialogError = null;
    taskDialogOpen = true;
  }

  function openEditTaskDialog(task: ExamPointOverviewTask) {
    taskDialogMode = "edit";
    editingTaskId = task.id;
    formNr = task.nr;
    formTaskTitle = task.title ?? "";
    formMaxPoints = task.max_points;
    taskDialogError = null;
    taskDialogOpen = true;
  }

  async function handleTaskSubmit(event: SubmitEvent) {
    event.preventDefault();
    const current = assessment;
    const nr = formNr;
    const maxPoints = formMaxPoints;
    if (!current) return;
    if (nr === null || !Number.isFinite(nr) || Math.trunc(nr) < 1) {
      taskDialogError = "Bitte eine gültige Aufgabennummer (ganze Zahl ab 1) eingeben.";
      return;
    }
    if (maxPoints === null || !Number.isFinite(maxPoints) || maxPoints <= 0) {
      taskDialogError = "Bitte eine positive Maximalpunktzahl eingeben.";
      return;
    }
    const title = formTaskTitle.trim() || null;
    const nrInt = Math.trunc(nr);
    try {
      if (taskDialogMode === "create") {
        await addExamTask(current.id, nrInt, title, maxPoints);
      } else if (editingTaskId !== null) {
        await updateExamTask(editingTaskId, nrInt, title, maxPoints);
      }
      taskDialogOpen = false;
      await reload(assessmentId);
    } catch (e) {
      taskDialogError = errorMessage(e);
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

  /** Speichert eine Punktezelle per onBlur; leer entfernt den Eintrag, fehlende Werte bleiben leer. */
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
          {className(assessment.class_id)}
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
      {#if tasks.length > 0}
        <Table>
          <TableHeader>
            <TableRow class="hover:bg-transparent">
              <TableHead class="h-8 w-16 px-2 text-xs">Nr</TableHead>
              <TableHead class="h-8 px-2 text-xs">Titel</TableHead>
              <TableHead class="h-8 px-2 text-right text-xs">Max-Punkte</TableHead>
              <TableHead class="h-8 px-2 text-right text-xs">Aktionen</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {#each tasks as task (task.id)}
              <TableRow>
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
              </TableRow>
            {/each}
          </TableBody>
        </Table>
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
                  <TableCell class="px-1 py-1 text-center">
                    <Input
                      type="text"
                      inputmode="decimal"
                      aria-label={`Punkte für ${row.first_name} ${row.last_name}, Aufgabe ${task.nr}`}
                      bind:value={drafts[key]}
                      onblur={() => void handlePointBlur(row, i)}
                      class="h-7 w-16 px-1 text-center tabular-nums"
                    />
                  </TableCell>
                {/each}
                <TableCell class="px-2 py-1 text-right tabular-nums">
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
  <Dialog.Content class="sm:max-w-lg">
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
            onValueChange={(value) => (editClassId = valueToId(value))}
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
          <Label for="edit-subject" class="text-xs text-muted-foreground">Fach</Label>
          <Select.Root
            type="single"
            items={subjects.map((s) => ({ value: String(s.id), label: s.name }))}
            value={idToValue(editSubjectId)}
            onValueChange={(value) => (editSubjectId = valueToId(value))}
          >
            <Select.Trigger id="edit-subject" size="sm" class="w-full">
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
      </div>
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
          ? "Neue Aufgabe der Leistung mit Nummer und Maximalpunktzahl."
          : "Nummer, Titel oder Maximalpunktzahl der Aufgabe anpassen."}
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleTaskSubmit}>
      <div class="grid grid-cols-2 gap-3">
        <div class="flex flex-col gap-1.5">
          <Label for="task-nr" class="text-xs text-muted-foreground">Nr</Label>
          <Input id="task-nr" type="number" step="1" min="1" bind:value={formNr} required class="h-8" />
        </div>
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
        <div class="col-span-2 flex flex-col gap-1.5">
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
