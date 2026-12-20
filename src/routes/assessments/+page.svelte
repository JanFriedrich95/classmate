<script lang="ts">
  import { goto } from "$app/navigation";
  import { page } from "$app/state";
  import {
    addExam,
    errorMessage,
    listClasses,
    listExamKinds,
    listExamOverview,
    listExams,
    listSubjects,
    weightPercent,
    type Class,
    type Exam,
    type ExamKind,
    type InputMode,
    type Subject,
  } from "$lib/ipc";
  import { formatWeightingWithPercent } from "$lib/weighting-model.js";
  import { formatDateDe as formatDate } from "$lib/date-format.js";
  import { assessmentViews } from "$lib/assessment-views.svelte.js";
  import {
    assessmentComparator,
    facetMatches,
    matchesSearch,
    type FilterMode,
  } from "$lib/assessment-views.js";
  import DeleteExamDialog from "$lib/components/delete-exam-dialog.svelte";
  import FacetFilter from "$lib/components/facet-filter.svelte";
  import QuickTimeEntrySheet from "$lib/components/time/quick-time-entry-sheet.svelte";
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
  import ClockIcon from "@lucide/svelte/icons/clock";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";
  import XIcon from "@lucide/svelte/icons/x";
  import BookmarkIcon from "@lucide/svelte/icons/bookmark";
  import BookmarkCheckIcon from "@lucide/svelte/icons/bookmark-check";

  /** Wählbare Leistungsarten — konfigurierbar (exam_kinds), geladen via listExamKinds. */
  let examKinds = $state<ExamKind[]>([]);
  const assessmentKinds = $derived(examKinds.map((k) => k.name));

  function todayIso(): string {
    const now = new Date();
    const month = String(now.getMonth() + 1).padStart(2, "0");
    const day = String(now.getDate()).padStart(2, "0");
    return `${now.getFullYear()}-${month}-${day}`;
  }

  let classes = $state<Class[]>([]);
  let subjects = $state<Subject[]>([]);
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
  let formKind = $state<string>("");
  let formDate = $state(todayIso());
  let formTitle = $state("");
  let formWeighting = $state<number | null>(1);
  // Erfassungsmodus (Migration 0008): 'points' (berechnet aus Punkten, Default) oder
  // 'direct' (einfache Leistung — Note direkt im Raster). Die Bewertungsparameter
  // (erreichbare Punkte, Notenschlüssel) werden nicht mehr hier erfasst, sondern auf
  // der Detailseite der Leistung.
  let formInputMode = $state<InputMode>("points");

  /** Fach der gewählten Klasse (Migration 0010: eine Klasse = ein Fach, nicht mehr wählbar). */
  const formClass = $derived(classes.find((c) => c.id === formClassId) ?? null);
  const formSubjectName = $derived(
    formClass ? subjects.find((s) => s.id === formClass.subject_id)?.name ?? "—" : "—",
  );

  const inputModeOptions: { value: InputMode; label: string }[] = [
    { value: "points", label: "Berechnete Leistung (aus Punkten)" },
    { value: "direct", label: "Einfache Leistung (Note direkt)" },
    { value: "average", label: "Durchschnittsleistung (mündliche Einzelnoten)" },
  ];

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

  /** Klassen-Label mit Fachname (Klassennamen sind nicht eindeutig, Migration 0024) —
   *  nutzt die bereits geladene Fächerliste, keine zusätzliche Abfrage. */
  function classLabel(c: Class): string {
    const subject = subjects.find((s) => s.id === c.subject_id)?.name;
    return subject ? `${c.name} · ${subject}` : c.name;
  }

  function subjectName(id: number): string {
    return subjects.find((s) => s.id === id)?.name ?? "—";
  }

  // Gefilterte Tabelle (clientseitig — serverseitig läuft nur das Archiv-Flag über
  // list_exams): Facets als Multiselect-Mengen mit include/exclude (facetMatches, leere
  // Menge = keine Einschränkung), Suche als AND-verknüpfte Substring-Begriffe
  // (matchesSearch). Sortierung über die Sortier-Kennung (assessmentComparator — dieselbe
  // Kennung, die in einer View gespeichert wird, keine Funktionsreferenz).
  // filter() liefert eine Kopie, das sort() verändert also nicht den State.
  const visibleAssessments = $derived(
    assessments
      .filter((e) => facetMatches(e.class_id, assessmentViews.classIds, assessmentViews.classMode))
      .filter((e) => facetMatches(e.subject_id, assessmentViews.subjectIds, assessmentViews.subjectMode))
      .filter((e) => facetMatches(e.kind, assessmentViews.kindIds, assessmentViews.kindMode))
      .filter((e) => matchesSearch(e.title, assessmentViews.search))
      .sort(assessmentComparator(assessmentViews.sort)),
  );

  // Aktive Facets als Chips in der Toolbar (leere Auswahl -> kein Chip).
  function chipText(label: string, names: string, mode: FilterMode): string {
    return mode === "exclude" ? `${label}: ohne ${names}` : `${label}: ${names}`;
  }

  const activeFacetChips = $derived(
    (
      [
        {
          key: "class" as const,
          label: "Klasse",
          active: assessmentViews.classIds.length > 0,
          text: chipText(
            "Klasse",
            assessmentViews.classIds.map((id) => className(id)).join(", "),
            assessmentViews.classMode,
          ),
        },
        {
          key: "subject" as const,
          label: "Fach",
          active: assessmentViews.subjectIds.length > 0,
          text: chipText(
            "Fach",
            assessmentViews.subjectIds.map((id) => subjectName(id)).join(", "),
            assessmentViews.subjectMode,
          ),
        },
        {
          key: "kind" as const,
          label: "Art",
          active: assessmentViews.kindIds.length > 0,
          text: chipText("Art", assessmentViews.kindIds.join(", "), assessmentViews.kindMode),
        },
      ] as const
    ).filter((chip) => chip.active),
  );

  /** true, wenn irgendein Toolbar-Filter aktiv ist (Facet oder Suche). */
  const hasActiveToolbarFilters = $derived(
    activeFacetChips.length > 0 || assessmentViews.search.trim() !== "",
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
        const [loadedClasses, loadedSubjects, loadedKinds] = await Promise.all([
          listClasses(),
          listSubjects(),
          listExamKinds(),
        ]);
        classes = loadedClasses;
        subjects = loadedSubjects;
        examKinds = loadedKinds;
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
    formKind = assessmentKinds[0] ?? "";
    formTitle = "";
    formWeighting = 1;
    formInputMode = "points";
    createClassLocked = presetClassId !== null;
    if (presetClassId !== null) {
      formClassId = presetClassId;
    } else {
      formClassId ??= classes[0]?.id ?? null;
    }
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
    try {
      const created = await addExam({
        classId,
        date: formDate,
        kind: formKind,
        title: formTitle.trim() || null,
        weighting: formWeighting,
        // Bewertungsparameter werden nicht im Modal erfasst: max_points und die
        // Schwellen bleiben null (Schema-Defaults der Klasse greifen) und werden auf
        // der Detailseite eingerichtet. Bei 'direct' setzt das Backend sie ohnehin null.
        maxPoints: null,
        inputMode: formInputMode,
        grade1From: null,
        grade6Upto: null,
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

  // Quick-Erfassung „Korrekturzeit" (Sheet) für eine Zeile.
  let timeSheetOpen = $state(false);
  let timeSheetExam = $state<Exam | null>(null);

  function openTimeSheet(assessment: Exam) {
    timeSheetExam = assessment;
    timeSheetOpen = true;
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

<div class="flex flex-wrap items-center justify-end gap-2">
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
    <Label class="text-xs text-muted-foreground">Klasse</Label>
    <FacetFilter
      label="Klasse"
      options={classes.map((c) => ({ value: c.id, label: classLabel(c) }))}
      bind:selected={assessmentViews.classIds}
      bind:mode={assessmentViews.classMode}
    />
  </div>

  <div class="flex flex-col gap-1.5">
    <Label class="text-xs text-muted-foreground">Fach</Label>
    <FacetFilter
      label="Fach"
      options={subjects.map((s) => ({ value: s.id, label: s.name }))}
      bind:selected={assessmentViews.subjectIds}
      bind:mode={assessmentViews.subjectMode}
    />
  </div>

  <div class="flex flex-col gap-1.5">
    <Label class="text-xs text-muted-foreground">Art</Label>
    <FacetFilter
      label="Art"
      options={assessmentKinds.map((k) => ({ value: k, label: k }))}
      bind:selected={assessmentViews.kindIds}
      bind:mode={assessmentViews.kindMode}
    />
  </div>

  <div class="flex flex-col gap-1.5">
    <Label for="filter-search" class="text-xs text-muted-foreground">Thema</Label>
    <Input
      id="filter-search"
      bind:value={assessmentViews.search}
      placeholder="Mehrere Begriffe: alle müssen stimmen"
      aria-label="Thema suchen (mehrere Begriffe, alle müssen stimmen)"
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

  {#if hasActiveToolbarFilters}
    <div class="flex w-full flex-wrap items-center gap-1.5 border-t pt-2">
      {#each activeFacetChips as chip (chip.key)}
        <span class="inline-flex items-center gap-1 rounded-md border bg-muted/40 px-2 py-0.5 text-xs">
          {chip.text}
          <Button
            variant="ghost"
            size="icon-sm"
            class="size-4"
            onclick={() => assessmentViews.resetFacet(chip.key)}
            aria-label={`${chip.label}-Filter zurücksetzen`}
            title={`${chip.label}-Filter zurücksetzen`}
          >
            <XIcon />
          </Button>
        </span>
      {/each}
      <Button
        variant="ghost"
        size="sm"
        class="h-6 px-2 text-xs"
        onclick={() => assessmentViews.resetFilters()}
      >
        Filter zurücksetzen
      </Button>
    </div>
  {/if}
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
                onclick={(event) => {
                  // Zeilen-Klick (Detail öffnen) unterdrücken.
                  event.stopPropagation();
                  event.preventDefault();
                  openTimeSheet(assessment);
                }}
                onkeydown={(event) => event.stopPropagation()}
                aria-label={`Korrekturzeit erfassen: ${assessmentLabel(assessment)}`}
                title="Korrekturzeit erfassen"
              >
                <ClockIcon />
              </Button>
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
            items={classes.map((c) => ({ value: String(c.id), label: classLabel(c) }))}
            value={idToValue(formClassId)}
            disabled={createClassLocked}
            onValueChange={(value) => {
              formClassId = valueToId(value);
              scheduleCreatePercent();
            }}
          >
            <Select.Trigger id="create-class" size="sm" class="w-full">
              <Select.Value placeholder="Klasse wählen…" />
            </Select.Trigger>
            <Select.Content>
              {#each classes as cls (cls.id)}
                <Select.Item value={String(cls.id)} label={classLabel(cls)}>{classLabel(cls)}</Select.Item>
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
        <div class="col-span-2 flex flex-col gap-1.5">
          <Label for="create-input-mode" class="text-xs text-muted-foreground">Bewertungstyp</Label>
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
      {:else if formInputMode === "average"}
        <p class="text-xs text-muted-foreground">
          Durchschnittsleistung: Beliebig viele mündliche Einzelnoten je Schüler über das Halbjahr
          erfassen — der Durchschnitt erscheint als eine Spalte in der Klassenübersicht und zählt
          mit der Gewichtung dieser Leistung in die Gesamtnote ein.
        </p>
      {:else}
        <p class="text-xs text-muted-foreground">
          Nach dem Anlegen richten Sie erreichbare Punkte und Notenschlüssel auf der Detailseite ein.
        </p>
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

<QuickTimeEntrySheet
  bind:open={timeSheetOpen}
  exam={timeSheetExam}
  subtitle={timeSheetExam
    ? `${assessmentLabel(timeSheetExam)} — Klasse ${className(timeSheetExam.class_id)}`
    : ""}
/>
