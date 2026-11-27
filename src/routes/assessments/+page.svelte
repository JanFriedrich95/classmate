<script lang="ts">
  import { goto } from "$app/navigation";
  import {
    addExam,
    errorMessage,
    listClasses,
    listExamOverview,
    listExams,
    listSubjects,
    weightPercent,
    type Class,
    type Exam,
    type Subject,
  } from "$lib/ipc";
  import { formatWeightingWithPercent } from "$lib/weighting-model.js";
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
  import PlusIcon from "@lucide/svelte/icons/plus";
  import Trash2Icon from "@lucide/svelte/icons/trash-2";

  const assessmentKinds = ["Klausur", "Test", "Mündlich", "Referat", "Hausaufgabe", "Sonstiges"];

  /** Sentinel-Wert der Filter-Selects für „keine Einschränkung“. */
  const ALL = "all";

  function todayIso(): string {
    const now = new Date();
    const month = String(now.getMonth() + 1).padStart(2, "0");
    const day = String(now.getDate()).padStart(2, "0");
    return `${now.getFullYear()}-${month}-${day}`;
  }

  let classes = $state<Class[]>([]);
  let subjects = $state<Subject[]>([]);
  let assessments = $state<Exam[]>([]);

  // Filterzeile.
  let classFilter = $state(ALL);
  let subjectFilter = $state(ALL);
  let kindFilter = $state(ALL);
  let search = $state("");

  let error = $state<string | null>(null);

  // Lösch-Bestätigung (AlertDialog) je Tabellenzeile; die Noten-Anzahl wird beim Öffnen
  // über die bestehende list_exam_overview-Query nachgeladen.
  let deleteTarget = $state<Exam | null>(null);
  let deleteGradeCount = $state<number | null>(null);

  // Anlege-Dialog (shadcn Dialog) mit allen Metadaten.
  let createOpen = $state(false);
  let createError = $state<string | null>(null);
  let formClassId = $state<number | null>(null);
  let formSubjectId = $state<number | null>(null);
  let formKind = $state(assessmentKinds[0]);
  let formDate = $state(todayIso());
  let formTitle = $state("");
  let formWeighting = $state<number | null>(1);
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

  // Gefilterte Tabelle; neueste zuerst (Datum absteigend, dann ID absteigend).
  // filter() liefert eine Kopie, das sort() verändert also nicht den State.
  const visibleAssessments = $derived(
    assessments
      .filter((e) => classFilter === ALL || e.class_id === Number(classFilter))
      .filter((e) => subjectFilter === ALL || e.subject_id === Number(subjectFilter))
      .filter((e) => kindFilter === ALL || e.kind === kindFilter)
      .filter((e) => {
        const q = search.trim().toLowerCase();
        return q === "" || (e.title ?? "").toLowerCase().includes(q);
      })
      .sort((a, b) => b.date.localeCompare(a.date) || b.id - a.id),
  );

  // Start: Klassen, Fächer und alle Leistungen laden.
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        const [loadedClasses, loadedSubjects, loadedAssessments] = await Promise.all([
          listClasses(),
          listSubjects(),
          listExams(),
        ]);
        classes = loadedClasses;
        subjects = loadedSubjects;
        assessments = loadedAssessments;
        error = null;
        await loadRowPercents(loadedAssessments);
      } catch (e) {
        error = errorMessage(e);
      }
    })();
  });

  function openCreateDialog() {
    createError = null;
    formDate = todayIso();
    formKind = assessmentKinds[0];
    formTitle = "";
    formWeighting = 1;
    formClassId ??= classes[0]?.id ?? null;
    formSubjectId ??= subjects[0]?.id ?? null;
    createPercent = null;
    scheduleCreatePercent();
    createOpen = true;
  }

  async function handleCreate(event: SubmitEvent) {
    event.preventDefault();
    const classId = formClassId;
    const subjectId = formSubjectId;
    if (classId === null || subjectId === null) {
      createError = "Bitte Klasse und Fach auswählen.";
      return;
    }
    try {
      const created = await addExam({
        subjectId,
        classId,
        date: formDate,
        kind: formKind,
        title: formTitle.trim() || null,
        weighting: formWeighting,
      });
      createOpen = false;
      assessments = await listExams();
      await loadRowPercents(assessments);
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
    assessments = await listExams();
    await loadRowPercents(assessments);
    error = null;
  }

  function rowKeydown(event: KeyboardEvent, assessment: Exam) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      openDetail(assessment);
    }
  }

  /** ISO-Datum (JJJJ-MM-TT) als TT.MM.JJJJ. */
  function formatDate(iso: string): string {
    const [year, month, day] = iso.split("-");
    return `${day}.${month}.${year}`;
  }

  /**
   * Ruft die aufgelöste Prozentwirkung der Gewichtung im Anlege-Formular debounced ab
   * (Backend-Command weight_percent; Fach/Klasse des Formulars, keine Schüler-Ebene).
   */
  function scheduleCreatePercent() {
    const classId = formClassId;
    const subjectId = formSubjectId;
    const w = formWeighting;
    clearTimeout(percentTimer);
    if (classId === null || subjectId === null || w === null || !Number.isFinite(w) || w <= 0) {
      createPercent = null;
      return;
    }
    percentTimer = setTimeout(() => {
      void (async () => {
        try {
          createPercent = await weightPercent(classId, subjectId, w, null, null);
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
            await weightPercent(e.class_id, e.subject_id, e.weighting, null, e.weighting).catch(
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
  <Button onclick={openCreateDialog}>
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
      bind:value={classFilter}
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
      bind:value={subjectFilter}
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
      bind:value={kindFilter}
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
      bind:value={search}
      placeholder="Thema suchen…"
      aria-label="Thema suchen"
      class="h-8 w-52"
    />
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
  <Dialog.Content class="sm:max-w-lg">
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
                <Select.Item value={String(cls.id)} label={cls.name}>{cls.name}</Select.Item>
              {/each}
            </Select.Content>
          </Select.Root>
        </div>
        <div class="flex flex-col gap-1.5">
          <Label for="create-subject" class="text-xs text-muted-foreground">Fach</Label>
          <Select.Root
            type="single"
            items={subjects.map((s) => ({ value: String(s.id), label: s.name }))}
            value={idToValue(formSubjectId)}
            onValueChange={(value) => {
              formSubjectId = valueToId(value);
              scheduleCreatePercent();
            }}
          >
            <Select.Trigger id="create-subject" size="sm" class="w-full">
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
      </div>
      {#if classes.length === 0 || subjects.length === 0}
        <p class="text-xs text-muted-foreground">
          Es muss mindestens eine Klasse und ein Fach existieren, bevor eine Leistung angelegt werden kann.
        </p>
      {/if}
      {#if createError}
        <p role="alert" class="text-xs text-destructive">{createError}</p>
      {/if}
      <Dialog.Footer>
        <Button type="button" variant="outline" onclick={() => (createOpen = false)}>Abbrechen</Button>
        <Button type="submit" disabled={classes.length === 0 || subjects.length === 0}>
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
