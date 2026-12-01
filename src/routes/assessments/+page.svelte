<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import {
    addExam,
    errorMessage,
    listClasses,
    listExamOverview,
    listExams,
    listGradingSchemes,
    listSubjects,
    weightPercent,
    type Class,
    type Exam,
    type GradingScheme,
    type InputMode,
    type Subject,
  } from "$lib/ipc";
  import { formatNumDe, schemeGradeBoundaries } from "$lib/grading-model.js";
  import { formatWeightingWithPercent } from "$lib/weighting-model.js";
  import { EXAM_KINDS } from "$lib/exam-kinds.js";
  import { formatDateDe as formatDate } from "$lib/date-format.js";
  import { assessmentViews, ALL_FILTER } from "$lib/assessment-views.svelte.js";
  import { assessmentComparator } from "$lib/assessment-views.js";
  import DeleteExamDialog from "$lib/components/delete-exam-dialog.svelte";
  import GradeThresholdFields from "$lib/components/grade-threshold-fields.svelte";
  import WeightingInfo from "$lib/components/weighting-info.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Dialog from "$lib/components/ui/dialog/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Popover from "$lib/components/ui/popover/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import BookmarkIcon from "@lucide/svelte/icons/bookmark";
  import BookmarkCheckIcon from "@lucide/svelte/icons/bookmark-check";

  /** Wählbare Leistungsarten — zentral in exam-kinds.ts gepflegt. */
  const assessmentKinds = EXAM_KINDS;

  /** Sentinel-Wert der Filter-Selects für „keine Einschränkung“. */
  const ALL = ALL_FILTER;

  function todayIso(): string {
    const now = new Date();
    const month = String(now.getMonth() + 1).padStart(2, "0");
    const day = String(now.getDate()).padStart(2, "0");
    return `${now.getFullYear()}-${month}-${day}`;
  }

  let classes = $state<Class[]>([]);
  let subjects = $state<Subject[]>([]);
  let schemes = $state<GradingScheme[]>([]);
  let assessments = $state<Exam[]>([]);

  // Filterzeile: Der Filter-/Sortierzustand lebt zentral im Singleton `assessmentViews`
  // (assessment-views.svelte.ts), damit die Sidebar denselben Zustand für die View-Liste
  // und die Aktiv-Erkennung sieht. Binden der Selects/Inputs erfolgt direkt daran.

  let error = $state<string | null>(null);

  // Lösch-Bestätigung (AlertDialog) je Tabellenzeile; die Noten-Anzahl wird beim Öffnen
  // über die bestehende list_exam_overview-Query nachgeladen.
  let deleteTarget = $state<Exam | null>(null);
  let deleteGradeCount = $state<number | null>(null);

  // Anlege-Dialog (shadcn Dialog) mit allen Metadaten.
  let createOpen = $state(false);
  let createError = $state<string | null>(null);
  // true, wenn der Dialog über den Shortcut aus der Klassenübersicht (?create=1&class=<id>)
  // geöffnet wurde: Die Klasse ist dann vorbelegt und im Dialog sichtbar, aber deaktiviert.
  let createClassLocked = $state(false);
  let formClassId = $state<number | null>(null);
  let formKind = $state<string>(assessmentKinds[0]);
  let formDate = $state(todayIso());
  let formTitle = $state("");
  let formWeighting = $state<number | null>(1);
  // Erfassungsmodus (Migration 0008): 'points' (berechnet aus Punkten, Default) oder
  // 'direct' (einfache Leistung — Note direkt im Raster).
  let formInputMode = $state<InputMode>("points");
  // Notenschlüssel: erreichbare Punkte gesamt (optional, nur bei 'points').
  let formMaxPoints = $state<number | null>(null);
  // Schwellen-Overrides in PROZENT (null = Schema-Default); die Einheit (Prozent/Punkte)
  // ist reine Anzeige in der Komponente GradeThresholdFields.
  let formGrade1From = $state<number | null>(null);
  let formGrade6Upto = $state<number | null>(null);
  // Welches Schwellenfeld zuletzt eine ungültige Eingabe enthielt.
  let formThresholdInvalid = $state<"grade1" | "grade6" | null>(null);

  /** Notenschema der im Anlege-Dialog gewählten Klasse (steuert Schwellenfelder/KMK-Referenz). */
  const createScheme = $derived(
    schemes.find(
      (s) => s.id === classes.find((c) => c.id === formClassId)?.grading_scheme_id,
    ) ?? null,
  );

  /** Fach der gewählten Klasse (Migration 0010: eine Klasse = ein Fach, nicht mehr wählbar). */
  const formClass = $derived(classes.find((c) => c.id === formClassId) ?? null);
  const formSubjectName = $derived(
    formClass ? subjects.find((s) => s.id === formClass.subject_id)?.name ?? "—" : "—",
  );

  const inputModeOptions: { value: InputMode; label: string }[] = [
    { value: "points", label: "Berechnete Leistung (aus Punkten)" },
    { value: "direct", label: "Einfache Leistung (Note direkt)" },
  ];

  /** Schwellen-Werte mit den Schema-Defaults der Klasse vorbelegen (in Prozent). */
  function prefillThresholdDrafts(scheme: GradingScheme | null) {
    if (scheme && scheme.kind === "grade") {
      const [d1, d6] = schemeGradeBoundaries(scheme);
      formGrade1From = d1;
      formGrade6Upto = d6;
    } else {
      formGrade1From = null;
      formGrade6Upto = null;
    }
    formThresholdInvalid = null;
  }
  // Live aufgelöste Prozentwirkung der Gewichtung im Anlege-Formular (debounced via Backend).
  let createPercent = $state<number | null>(null);
  // Prozentwirkung je Zeile der Liste, Schlüssel assessment.id.
  let rowPercents = $state<Record<number, number | null>>({});
  let percentTimer: ReturnType<typeof setTimeout> | undefined;

  // Mapping zwischen den number|null-IDs und den string-Werten der Selects (UI-Grenze).
  function idToValue(id: number | null): string {
    return id === null ? "" : String(id);
  }

  function valueToId(value: string): number | null {
    return value === "" ? null : Number(value);
  }

  function className(id: number): string {
    return classes.find((c) => c.id === id)?.name ?? "—";
  }

  function subjectName(id: number): string {
    return subjects.find((s) => s.id === id)?.name ?? "—";
  }

  // Gefilterte Tabelle; Sortierung über die Sortier-Kennung (assessmentComparator —
  // dieselbe Kennung, die in einer View gespeichert wird, keine Funktionsreferenz).
  // filter() liefert eine Kopie, das sort() verändert also nicht den State.
  const visibleAssessments = $derived(
    assessments
      .filter((e) => assessmentViews.classFilter === ALL || e.class_id === Number(assessmentViews.classFilter))
      .filter((e) => assessmentViews.subjectFilter === ALL || e.subject_id === Number(assessmentViews.subjectFilter))
      .filter((e) => assessmentViews.kindFilter === ALL || e.kind === assessmentViews.kindFilter)
      .filter((e) => {
        const q = assessmentViews.search.trim().toLowerCase();
        return q === "" || (e.title ?? "").toLowerCase().includes(q);
      })
      .sort(assessmentComparator(assessmentViews.sort)),
  );

  // Gespeicherte Views laden (einmalig pro Seitenaufruf; Sidebar lädt denselben Singleton).
  $effect(() => {
    void assessmentViews.reload();
  });

  // Start: Klassen, Fächer, Notenschemata laden.
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        const [loadedClasses, loadedSubjects, loadedSchemes] = await Promise.all([
          listClasses(),
          listSubjects(),
          listGradingSchemes(),
        ]);
        classes = loadedClasses;
        subjects = loadedSubjects;
        schemes = loadedSchemes;
        error = null;
        // Shortcut aus der Klassenübersicht (?create=1&class=<id>): Anlege-Dialog direkt mit
        // der Klasse vorbelegen. Parameter werden nach dem ersten await gelesen (damit der
        // Effekt nur einmal läuft) und anschließend aus der URL entfernt, damit ein Reload
        // den Dialog nicht erneut öffnet.
        const params = page.url.searchParams;
        if (params.get("create") === "1") {
          const requested = Number(params.get("class"));
          const preset = loadedClasses.some((c) => c.id === requested) ? requested : null;
          openCreateDialog(preset);
          await goto("/assessments", { replaceState: true, noScroll: true, keepFocus: true });
        }
      } catch (e) {
        error = errorMessage(e);
      }
    })();
  });

  // Leistungen laden — beim Start und immer, wenn sich der serverseitige Parameter
  // (Archiv via list_exams include_archived) ändert oder eine View angewendet/resetet
  // wird (reloadNonce des Singletons). Klasse/Fach/Art/Suche bleiben clientseitige Filter.
  $effect(() => {
    const includeArchived = assessmentViews.includeArchived;
    void assessmentViews.reloadNonce;
    void loadAssessments(includeArchived);
  });

  /** Lädt die Leistungen mit dem serverseitigen Archiv-Parameter und die Prozentwirkungen. */
  async function loadAssessments(includeArchived: boolean): Promise<void> {
    try {
      const list = await listExams(null, null, includeArchived);
      assessments = list;
      error = null;
      await loadRowPercents(list);
    } catch (e) {
      error = errorMessage(e);
    }
  }

  /**
   * Öffnet den Anlege-Dialog. Mit `presetClassId` (Shortcut aus der Klassenübersicht) wird
   * die Klasse vorbelegt und gegen Änderung gesperrt; ohne Vorgabe bleibt die Klasse wählbar.
   */
  function openCreateDialog(presetClassId: number | null = null) {
    createError = null;
    formDate = todayIso();
    formKind = assessmentKinds[0];
    formTitle = "";
    formWeighting = 1;
    formInputMode = "points";
    formMaxPoints = null;
    createClassLocked = presetClassId !== null;
    if (presetClassId !== null) {
      formClassId = presetClassId;
    } else {
      formClassId ??= classes[0]?.id ?? null;
    }
    prefillThresholdDrafts(createScheme);
    createPercent = null;
    scheduleCreatePercent();
    createOpen = true;
  }

  async function handleCreate(event: SubmitEvent) {
    event.preventDefault();
    const classId = formClassId;
    if (classId === null || !formClass) {
      createError = "Bitte eine Klasse auswählen.";
      return;
    }
    // Schwellen nur bei 'points' + 'grade'-Schema übergeben; sonst null (Backend normalisiert ohnehin).
    let grade1From: number | null = null;
    let grade6Upto: number | null = null;
    if (formInputMode === "points" && createScheme?.kind === "grade") {
      // Die Felder selbst (Einheit Prozent/Punkte, Umrechnung) liegen in GradeThresholdFields;
      // hier nur die serverseitige Schwelle: Prozent 0..=100 bzw. 0..maxPoints im Punkt-Modus.
      if (formThresholdInvalid === "grade1") {
        createError = "„1 ab“ muss eine Zahl zwischen 0 und 100 sein (im Punkt-Modus: 0 bis „Erreichbare Punkte gesamt“).";
        return;
      }
      if (formThresholdInvalid === "grade6") {
        createError = "„6 bis“ muss eine Zahl zwischen 0 und 100 sein (im Punkt-Modus: 0 bis „Erreichbare Punkte gesamt“).";
        return;
      }
      grade1From = formGrade1From;
      grade6Upto = formGrade6Upto;
    }
    // Notenschlüssel: leer = nicht gesetzt; sonst positive Zahl (Backend validiert).
    let maxPoints: number | null = null;
    if (formInputMode === "points") {
      if (formMaxPoints !== null && (!Number.isFinite(formMaxPoints) || formMaxPoints <= 0)) {
        createError = "„Erreichbare Punkte gesamt“ muss eine positive Zahl sein oder leer bleiben.";
        return;
      }
      maxPoints = formMaxPoints;
    }
    try {
      const created = await addExam({
        classId,
        date: formDate,
        kind: formKind,
        title: formTitle.trim() || null,
        weighting: formWeighting,
        maxPoints,
        inputMode: formInputMode,
        grade1From,
        grade6Upto,
      });
      createOpen = false;
      await loadAssessments(assessmentViews.includeArchived);
      // Nach dem Speichern direkt in die Detailansicht der neuen Arbeit.
      await goto(`/assessments/${created.id}`);
    } catch (e) {
      createError = errorMessage(e);
    }
  }

  function openDetail(assessment: Exam) {
    void goto(`/assessments/${assessment.id}`);
  }

  /** Öffnet den Lösch-Dialog einer Zeile und lädt die Anzahl der betroffenen Noten nach. */
  function openDeleteDialog(assessment: Exam) {
    deleteTarget = assessment;
    deleteGradeCount = null;
    void listExamOverview(assessment.id)
      .then((rows) => {
        if (deleteTarget?.id === assessment.id) {
          deleteGradeCount = rows.filter((row) => row.value !== null).length;
        }
      })
      .catch(() => {
        // Anzahl bleibt unbekannt — der Dialog zeigt dann „…“ an.
      });
  }

  /** Nach erfolgreichem Löschen die Liste frisch laden (inkl. Prozentwirkungen). */
  async function handleExamDeleted() {
    await loadAssessments(assessmentViews.includeArchived);
  }

  // „View speichern“: Inline-Popover mit Namensfeld; der aktuelle Filter-/Sortierzustand
  // wird über das Singleton als View gespeichert (Dubletten-Fehler inline angezeigt).
  let saveViewOpen = $state(false);
  let saveViewName = $state("");
  let saveViewError = $state<string | null>(null);
  let saveViewBusy = $state(false);

  function handleSaveViewOpenChange(next: boolean) {
    saveViewOpen = next;
    if (next) {
      saveViewName = "";
      saveViewError = null;
      saveViewBusy = false;
    }
  }

  async function handleSaveView(event: SubmitEvent) {
    event.preventDefault();
    if (saveViewBusy) return;
    saveViewBusy = true;
    saveViewError = null;
    try {
      await assessmentViews.saveCurrentAsView(saveViewName);
      saveViewOpen = false;
      saveViewName = "";
    } catch (e) {
      // z. B. „Eine View mit dem Namen … existiert bereits.“ — inline anzeigen.
      saveViewError = errorMessage(e);
    } finally {
      saveViewBusy = false;
    }
  }

  function rowKeydown(event: KeyboardEvent, assessment: Exam) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      openDetail(assessment);
    }
  }

  /**
   * Ruft die aufgelöste Prozentwirkung der Gewichtung im Anlege-Formular debounced ab
   * (Backend-Command weight_percent; Fach/Klasse des Formulars, keine Schüler-Ebene).
   */
  function scheduleCreatePercent() {
    const classId = formClassId;
    const w = formWeighting;
    clearTimeout(percentTimer);
    if (classId === null || w === null || !Number.isFinite(w) || w <= 0) {
      createPercent = null;
      return;
    }
    percentTimer = setTimeout(() => {
      void (async () => {
        try {
          createPercent = await weightPercent(classId, w, null, null);
        } catch {
          createPercent = null;
        }
      })();
    }, 200);
  }

  /** Prozentwirkung jeder Leistung der Liste (bestehende Gewichtung ersetzt sich selbst). */
  async function loadRowPercents(list: Exam[]) {
    const entries = await Promise.all(
      list.map(
        async (e) =>
          [
            e.id,
            await weightPercent(e.class_id, e.weighting, null, e.weighting).catch(
              () => null,
            ),
          ] as const,
      ),
    );
    rowPercents = Object.fromEntries(entries);
  }

  function assessmentLabel(assessment: Exam): string {
    const title = assessment.title ? ` — ${assessment.title}` : "";
    return `${formatDate(assessment.date)} — ${assessment.kind}${title}`;
  }
</script>

<svelte:head>
  <title>ClassMate — Leistungen</title>
</svelte:head>

<div class="flex flex-wrap items-center justify-between gap-2">
  <h1 class="text-lg font-semibold tracking-tight">Leistungen</h1>
  <Button onclick={() => openCreateDialog()}>
    <PlusIcon /> Leistung anlegen
  </Button>
</div>

{#if error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error}
  </p>
{/if}

<section class="flex flex-wrap items-end gap-x-3 gap-y-2 rounded-md border bg-background p-3" aria-label="Filter">
  <div class="flex flex-col gap-1.5">
    <Label for="filter-class" class="text-xs text-muted-foreground">Klasse</Label>
    <Select.Root
      type="single"
      items={[{ value: ALL, label: "Alle" }, ...classes.map((c) => ({ value: String(c.id), label: c.name }))]}
      bind:value={assessmentViews.classFilter}
    >
      <Select.Trigger id="filter-class" size="sm" class="w-40">
        <Select.Value placeholder="Alle" />
      </Select.Trigger>
      <Select.Content>
        <Select.Item value={ALL} label="Alle">Alle</Select.Item>
        {#each classes as cls (cls.id)}
          <Select.Item value={String(cls.id)} label={cls.name}>{cls.name}</Select.Item>
        {/each}
      </Select.Content>
    </Select.Root>
  </div>

  <div class="flex flex-col gap-1.5">
    <Label for="filter-subject" class="text-xs text-muted-foreground">Fach</Label>
    <Select.Root
      type="single"
      items={[{ value: ALL, label: "Alle" }, ...subjects.map((s) => ({ value: String(s.id), label: s.name }))]}
      bind:value={assessmentViews.subjectFilter}
    >
      <Select.Trigger id="filter-subject" size="sm" class="w-40">
        <Select.Value placeholder="Alle" />
      </Select.Trigger>
      <Select.Content>
        <Select.Item value={ALL} label="Alle">Alle</Select.Item>
        {#each subjects as subject (subject.id)}
          <Select.Item value={String(subject.id)} label={subject.name}>{subject.name}</Select.Item>
        {/each}
      </Select.Content>
    </Select.Root>
  </div>

  <div class="flex flex-col gap-1.5">
    <Label for="filter-kind" class="text-xs text-muted-foreground">Art</Label>
    <Select.Root
      type="single"
      items={[{ value: ALL, label: "Alle" }, ...assessmentKinds.map((k) => ({ value: k, label: k }))]}
      bind:value={assessmentViews.kindFilter}
    >
      <Select.Trigger id="filter-kind" size="sm" class="w-40">
        <Select.Value placeholder="Alle" />
      </Select.Trigger>
      <Select.Content>
        <Select.Item value={ALL} label="Alle">Alle</Select.Item>
        {#each assessmentKinds as kind (kind)}
          <Select.Item value={kind} label={kind}>{kind}</Select.Item>
        {/each}
      </Select.Content>
    </Select.Root>
  </div>

  <div class="flex flex-col gap-1.5">
    <Label for="filter-search" class="text-xs text-muted-foreground">Thema</Label>
    <Input
      id="filter-search"
      bind:value={assessmentViews.search}
      placeholder="Thema suchen…"
      aria-label="Thema suchen"
      class="h-8 w-52"
    />
  </div>

  <div class="flex flex-col gap-1.5">
    <Label for="filter-archived" class="text-xs text-muted-foreground">Archiv</Label>
    <div class="flex h-8 items-center gap-2">
      <Switch
        id="filter-archived"
        bind:checked={assessmentViews.includeArchived}
        size="sm"
        aria-label="Archivierte Klassen einbeziehen (serverseitiger Filter via list_exams)"
      />
      <span class="text-xs text-muted-foreground">einbeziehen</span>
    </div>
  </div>

  <div class="flex flex-col gap-1.5">
    <span class="text-xs text-muted-foreground">View</span>
    <div class="flex h-8 items-center gap-2">
      {#if assessmentViews.activeView}
        <span
          class="inline-flex max-w-40 items-center gap-1 truncate rounded-md border bg-muted/40 px-2 py-0.5 text-xs"
          title={`Aktive View: ${assessmentViews.activeView.name}`}
        >
          <BookmarkCheckIcon class="size-3.5 shrink-0" /> {assessmentViews.activeView.name}
        </span>
      {/if}
      <Popover.Root open={saveViewOpen} onOpenChange={handleSaveViewOpenChange}>
        <Popover.Trigger>
          {#snippet child({ props })}
            <Button
              variant="outline"
              size="sm"
              class="h-8"
              {...props}
              disabled={assessmentViews.isDefault}
              title={assessmentViews.isDefault
                ? "Default-Ansicht — erst aktiv, wenn Filter/Sortierung vom Default abweicht"
                : "Aktuellen Filter- und Sortierzustand als View speichern"}
            >
              <BookmarkIcon /> View speichern
            </Button>
          {/snippet}
        </Popover.Trigger>
        <Popover.Content side="bottom" align="end" class="w-72 p-3">
          <form class="flex flex-col gap-2" onsubmit={handleSaveView}>
            <p class="text-xs font-medium text-muted-foreground">
              Aktuellen Filter- und Sortierzustand als View speichern
            </p>
            <div class="flex flex-col gap-1">
              <Label for="save-view-name" class="text-xs text-muted-foreground">Name (Pflicht, max. 100 Zeichen)</Label>
              <Input
                id="save-view-name"
                bind:value={saveViewName}
                placeholder="z. B. Klausuren 10a"
                aria-label="Name der View"
                maxlength={100}
                class="h-8"
              />
            </div>
            {#if saveViewError}
              <p role="alert" class="text-xs text-destructive">{saveViewError}</p>
            {/if}
            <div class="flex justify-end gap-2">
              <Button type="button" variant="outline" size="sm" onclick={() => (saveViewOpen = false)}>Abbrechen</Button>
              <Button type="submit" size="sm" disabled={saveViewBusy || saveViewName.trim() === ""}>
                {saveViewBusy ? "Wird gespeichert …" : "Speichern"}
              </Button>
            </div>
          </form>
        </Popover.Content>
      </Popover.Root>
    </div>
  </div>
</section>

<section class="overflow-hidden rounded-md border bg-background" aria-label="Leistungen">
  {#if visibleAssessments.length > 0}
    <Table>
      <TableHeader>
        <TableRow class="hover:bg-transparent">
          <TableHead class="h-8 px-2 text-xs">Thema</TableHead>
          <TableHead class="h-8 px-2 text-xs">Klasse</TableHead>
          <TableHead class="h-8 px-2 text-xs">Fach</TableHead>
          <TableHead class="h-8 px-2 text-xs">Art</TableHead>
          <TableHead class="h-8 px-2 text-xs">Datum</TableHead>
          <TableHead class="h-8 px-2 text-right text-xs">
            <span class="inline-flex items-center justify-end gap-1">
              Gewichtung <WeightingInfo />
            </span>
          </TableHead>
          <TableHead class="h-8 px-2 text-right text-xs">Aktionen</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {#each visibleAssessments as assessment (assessment.id)}
          <TableRow
            class="cursor-pointer"
            role="link"
            tabindex={0}
            aria-label={`Details öffnen: ${assessmentLabel(assessment)}`}
            onclick={() => openDetail(assessment)}
            onkeydown={(event) => rowKeydown(event, assessment)}
          >
            <TableCell class="px-2 py-1 font-medium">{assessment.title ?? "—"}</TableCell>
            <TableCell class="px-2 py-1">{className(assessment.class_id)}</TableCell>
            <TableCell class="px-2 py-1">{subjectName(assessment.subject_id)}</TableCell>
            <TableCell class="px-2 py-1">{assessment.kind}</TableCell>
            <TableCell class="px-2 py-1 whitespace-nowrap">{formatDate(assessment.date)}</TableCell>
            <TableCell class="px-2 py-1 text-right tabular-nums">
              {formatWeightingWithPercent(assessment.weighting, rowPercents[assessment.id] ?? null)}
            </TableCell>
            <TableCell class="px-2 py-1 text-right whitespace-nowrap">
              <Button
                variant="ghost"
                size="icon-sm"
                class="text-destructive hover:bg-destructive/10 hover:text-destructive"
                onclick={(event) => {
                  // Zeilen-Klick (Detail öffnen) unterdrücken.
                  event.stopPropagation();
                  event.preventDefault();
                  openDeleteDialog(assessment);
                }}
                onkeydown={(event) => event.stopPropagation()}
                aria-label={`Leistung löschen: ${assessmentLabel(assessment)}`}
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
    <p class="px-3 py-6 text-center text-sm text-muted-foreground">
      Keine Leistungen gefunden.
    </p>
  {/if}
</section>

<Dialog.Root bind:open={createOpen}>
  <!-- Breite adaptiv: bis sm volle Fensterbreite minus Rand (Basis-Komponente), darüber max-w-xl. -->
  <Dialog.Content class="sm:max-w-xl">
    <Dialog.Header>
      <Dialog.Title>Leistung anlegen</Dialog.Title>
      <Dialog.Description>
        Alle Metadaten der neuen Leistung festlegen. Danach öffnet sich ihre Detailansicht.
      </Dialog.Description>
    </Dialog.Header>
    <form class="flex flex-col gap-3" onsubmit={handleCreate}>
      <div class="grid grid-cols-2 gap-3">
        <div class="flex flex-col gap-1.5">
          <Label for="create-class" class="text-xs text-muted-foreground">Klasse</Label>
          <Select.Root
            type="single"
            items={classes.map((c) => ({ value: String(c.id), label: c.name }))}
            value={idToValue(formClassId)}
            disabled={createClassLocked}
            onValueChange={(value) => {
              formClassId = valueToId(value);
              prefillThresholdDrafts(createScheme);
              scheduleCreatePercent();
            }}
          >
            <Select.Trigger id="create-class" size="sm" class="w-full">
              <Select.Value placeholder="Klasse wählen…" />
            </Select.Trigger>
            <Select.Content>
              {#each classes as cls (cls.id)}
                <Select.Item value={String(cls.id)} label={cls.name}>{cls.name}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
          {#if createClassLocked}
            <p class="text-xs text-muted-foreground">
              Klasse über den Shortcut aus der Klassenübersicht vorbelegt — hier nicht änderbar.
            </p>
          {/if}
        </div>
        <div class="flex flex-col gap-1.5">
          <Label class="text-xs text-muted-foreground">Fach</Label>
          <!-- Fach folgt aus der Klasse (Migration 0010: eine Klasse = ein Fach) -->
          <p class="flex h-8 items-center gap-1.5 rounded-md border bg-muted/40 px-2 text-xs">
            {#if formClass}
              {@const formSubjectColor = subjects.find((s) => s.id === formClass.subject_id)?.color}
              {#if formSubjectColor}
                <span class="size-2 shrink-0 rounded-full" style:background-color={formSubjectColor} aria-hidden="true"></span>
              {/if}
              {formSubjectName}
            {:else}
              <span class="text-muted-foreground">— Klasse wählen —</span>
            {/if}
          </p>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="create-kind" class="text-xs text-muted-foreground">Art</Label>
          <Select.Root
            type="single"
            items={assessmentKinds.map((k) => ({ value: k, label: k }))}
            bind:value={formKind}
          >
            <Select.Trigger id="create-kind" size="sm" class="w-full">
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
          <Label for="create-date" class="text-xs text-muted-foreground">Datum</Label>
          <Input id="create-date" type="date" bind:value={formDate} required class="h-8" />
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="create-title" class="text-xs text-muted-foreground">Thema</Label>
          <Input
            id="create-title"
            bind:value={formTitle}
            placeholder="optional"
            aria-label="Thema"
            class="h-8"
          />
        </div>
        <div class="flex flex-col gap-1.5">
          <div class="flex items-center gap-1">
            <Label for="create-weighting" class="text-xs text-muted-foreground">Gewichtung</Label>
            <WeightingInfo />
          </div>
          <div class="flex items-center gap-1.5">
            <Input
              id="create-weighting"
              type="number"
              step="any"
              bind:value={formWeighting}
              oninput={scheduleCreatePercent}
              aria-label="Gewichtung"
              class="h-8"
            />
            {#if createPercent !== null}
              <span class="text-xs text-muted-foreground tabular-nums whitespace-nowrap">
                ({Math.round(createPercent * 100)} %)
              </span>
            {/if}
          </div>
        </div>
        {#if formInputMode === "points"}
          <div class="flex flex-col gap-1.5">
            <Label for="create-max-points" class="text-xs text-muted-foreground">Erreichbare Punkte gesamt</Label>
            <Input
              id="create-max-points"
              type="number"
              step="any"
              min="0"
              bind:value={formMaxPoints}
              placeholder="optional"
              aria-label="Erreichbare Punkte gesamt (max_points, Nenner für den Prozentwert; optional)"
              class="h-8"
            />
          </div>
        {/if}
        <div class="col-span-2 flex flex-col gap-1.5">
          <Label for="create-input-mode" class="text-xs text-muted-foreground">Erfassung</Label>
          <Select.Root
            type="single"
            items={inputModeOptions}
            bind:value={formInputMode}
          >
            <Select.Trigger id="create-input-mode" size="sm" class="w-full">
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
      {#if formInputMode === "direct"}
        <p class="text-xs text-muted-foreground">
          Einfache Leistung: Es werden keine Punkte und Aufgaben erfasst — die Note wird direkt im
          Notenraster der Klasse eingetragen (Klassen → Übersicht).
        </p>
      {:else if createScheme?.kind === "grade"}
        <GradeThresholdFields
          scheme={createScheme}
          maxPoints={formMaxPoints}
          bind:grade1From={formGrade1From}
          bind:grade6Upto={formGrade6Upto}
          bind:invalidField={formThresholdInvalid}
        />
        <p class="text-xs text-muted-foreground">
          Schema „{createScheme.name}“: Felder mit den Schema-Defaults vorausgefüllt; leer lassen =
          Default der Klasse verwenden. Die Noten-Vorschau bei der Punkterfassung rechnet mit diesen
          Schwellen live mit. Gespeichert werden die Schwellen immer als Prozentsatz.
        </p>
      {:else if createScheme?.kind === "points"}
        <div class="flex flex-col gap-1.5">
          <p class="text-xs text-muted-foreground">
            Schema „{createScheme.name}“ (Notenpunkte): KMK-Tabelle, nicht übersteuerbar.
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
                {#each [...createScheme.thresholds].sort((a, b) => b.value - a.value) as t (t.value)}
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
      {#if classes.length === 0}
        <p class="text-xs text-muted-foreground">
          Es muss mindestens eine Klasse existieren, bevor eine Leistung angelegt werden kann.
        </p>
      {/if}
      {#if createError}
        <p role="alert" class="text-xs text-destructive">{createError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (createOpen = false)}>Abbrechen</Button>
        <Button type="submit" disabled={classes.length === 0}>
          Anlegen
        </Button>
      </Dialog.Footer>
    </form>
  </Dialog.Content>
</Dialog.Root>

<DeleteExamDialog
  bind:exam={deleteTarget}
  label={deleteTarget ? assessmentLabel(deleteTarget) : ""}
  gradeCount={deleteGradeCount}
  onDeleted={() => void handleExamDeleted()}
/>
