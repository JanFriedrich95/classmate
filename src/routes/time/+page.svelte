<script lang="ts">
  import {
    errorMessage,
    listClasses,
    listExams,
    listSubjects,
    listTimeCategories,
    listTimeEntries,
    updateTimeEntry,
    type Class,
    type Exam,
    type Subject,
    type TimeCategory,
    type TimeEntry,
    type TimeEntryFilter,
  } from "$lib/ipc";
  import { showToast } from "$lib/toast.svelte.js";
  import { formatDateDe } from "$lib/date-format.js";
  import {
    addDaysIso,
    firstOfMonth,
    lastOfMonth,
    mondayOfWeek,
    monthNameDe,
    monthOfIso,
    shiftMonth,
    todayIso,
    weekDays,
  } from "$lib/time-utils.js";
  import TimeWeekView from "$lib/components/time/time-week-view.svelte";
  import TimeMonthView from "$lib/components/time/time-month-view.svelte";
  import TimeListView from "$lib/components/time/time-list-view.svelte";
  import TimeStatsView from "$lib/components/time/time-stats-view.svelte";
  import TimeEntryDialog, { type TimeEntryPreset } from "$lib/components/time/time-entry-dialog.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import ChevronLeftIcon from "@lucide/svelte/icons/chevron-left";
  import ChevronRightIcon from "@lucide/svelte/icons/chevron-right";
  import PlusIcon from "@lucide/svelte/icons/plus";
  import { cn } from "$lib/utils.js";

  /** Sentinel-Wert der Filter-Selects für „keine Einschränkung“ (Backend: null). */
  const ALL = "all";

  type TimeView = "week" | "month" | "list" | "stats";
  const VIEW_OPTIONS: { value: TimeView; label: string }[] = [
    { value: "week", label: "Woche" },
    { value: "month", label: "Monat" },
    { value: "list", label: "Liste" },
    { value: "stats", label: "Auswertung" },
  ];

  let view = $state<TimeView>("week");

  // --- Filterzustand (Filterleiste, Semantik = Backend-Filter, alle optional) ---
  let filterDateFrom = $state("");
  let filterDateTo = $state("");
  let filterCategory = $state<string>(ALL);
  let filterClassId = $state<string>(ALL);
  let filterSubjectId = $state<string>(ALL);
  let filterExamId = $state<string>(ALL);

  // --- Daten ---
  let entries = $state<TimeEntry[]>([]);
  let classes = $state<Class[]>([]);
  let subjects = $state<Subject[]>([]);
  let exams = $state<Exam[]>([]);
  let categories = $state<TimeCategory[]>([]);
  let error = $state<string | null>(null);

  // --- Navigation: angezeigte Woche/Monat liegen am dateFrom (Default: heute) ---
  const weekAnchor = $derived(filterDateFrom || todayIso());
  const days = $derived(weekDays(weekAnchor));
  const weekLabel = $derived(
    `${formatDateDe(days[0])} – ${formatDateDe(days[6])}`,
  );
  const month = $derived(monthOfIso(weekAnchor));
  const monthLabel = $derived(
    `${monthNameDe(Number(month.slice(5, 7)))} ${month.slice(0, 4)}`,
  );

  function shiftWeek(delta: number) {
    const monday = mondayOfWeek(weekAnchor);
    const next = addDaysIso(monday, delta * 7);
    filterDateFrom = next;
    filterDateTo = addDaysIso(next, 6);
  }

  function shiftMonthBy(delta: number) {
    const next = shiftMonth(month, delta);
    filterDateFrom = firstOfMonth(next);
    filterDateTo = lastOfMonth(next);
  }

  function goToToday() {
    if (view === "month") {
      const current = monthOfIso(todayIso());
      filterDateFrom = firstOfMonth(current);
      filterDateTo = lastOfMonth(current);
    } else {
      const monday = mondayOfWeek(todayIso());
      filterDateFrom = monday;
      filterDateTo = addDaysIso(monday, 6);
    }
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

  function examLabel(id: number): string {
    const exam = exams.find((e) => e.id === id);
    if (!exam) return "—";
    const title = exam.title ? ` — ${exam.title}` : "";
    return `${formatDateDe(exam.date)} — ${exam.kind}${title}`;
  }

  function toIdOrNull(value: string): number | null {
    return value === ALL ? null : Number(value);
  }

  /** Baut den Backend-Filter aus der Filterleiste (alle Felder optional, UND-verknüpft). */
  function currentFilter(): TimeEntryFilter {
    return {
      dateFrom: filterDateFrom || null,
      dateTo: filterDateTo || null,
      categoryId: filterCategory === ALL ? null : Number(filterCategory),
      classId: toIdOrNull(filterClassId),
      subjectId: toIdOrNull(filterSubjectId),
      examId: toIdOrNull(filterExamId),
    };
  }

  // Stammdaten einmalig laden (Filter-Selects + Anzeige der Verknüpfungen + Kategorien).
  $effect(() => {
    void (async () => {
      try {
        const [loadedClasses, loadedSubjects, loadedExams, loadedCategories] = await Promise.all([
          listClasses(),
          listSubjects(),
          listExams(),
          listTimeCategories(),
        ]);
        classes = loadedClasses;
        subjects = loadedSubjects;
        exams = loadedExams;
        categories = loadedCategories;
      } catch (e) {
        error = errorMessage(e);
      }
    })();
  });

  /** Lädt die Einträge mit dem aktuellen Filter neu (Backend-Filter). */
  async function reload() {
    try {
      entries = await listTimeEntries(currentFilter());
      error = null;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  // Bei Änderungen des effektiven Filters (Zeitraum + Filterleiste) neu laden.
  $effect(() => {
    void reload();
  });

  // --- Dialog-Zustand (Anlegen/Bearbeiten) ---
  let dialogOpen = $state(false);
  let dialogMode = $state<"create" | "edit">("create");
  let editingEntry = $state<TimeEntry | null>(null);
  let createPreset = $state<TimeEntryPreset | null>(null);

  /** Klick auf Block/Badge/Listenzeile: Edit-Dialog. */
  function handleEntryClick(entry: TimeEntry) {
    editingEntry = entry;
    createPreset = null;
    dialogMode = "edit";
    dialogOpen = true;
  }

  /** Klick auf freie Fläche im Wochen-Grid: Anlege-Dialog mit Datum + Zeitfenster (15-Min-Raster). */
  function handleSlotClick(date: string, start: string, end: string) {
    editingEntry = null;
    createPreset = { date, startTime: start, endTime: end, durationMinutes: 60 };
    dialogMode = "create";
    dialogOpen = true;
  }

  /**
   * Drag-Ende in der Wochenansicht: persistiert die neue Position über updateTimeEntry.
   * Kein optimistisches Update — bei Fehler wird der Block nicht verschoben (Rückrollen
   * an die Ursprungsposition), die Backend-Fehlermeldung geht als Toast raus.
   */
  async function handleEntryMove(
    entry: TimeEntry,
    target: { date: string; start: string; end: string; durationMinutes: number },
  ): Promise<boolean> {
    try {
      const updated = await updateTimeEntry({
        id: entry.id,
        date: target.date,
        startTime: target.start,
        endTime: target.end,
        durationMinutes: target.durationMinutes,
        categoryId: entry.category_id,
        classId: entry.class_id,
        subjectId: entry.subject_id,
        examId: entry.exam_id,
        note: entry.note,
      });
      entries = entries.map((e) => (e.id === updated.id ? updated : e));
      return true;
    } catch (e) {
      showToast(errorMessage(e));
      return false;
    }
  }

  /** Klick auf Tageszelle in der Monatsansicht: Anlege-Dialog mit Datum (ohne Uhrzeit). */
  function handleDayClick(date: string) {
    editingEntry = null;
    createPreset = { date, durationMinutes: 60 };
    dialogMode = "create";
    dialogOpen = true;
  }

  /**
   * Toolbar-Button „Neuer Eintrag“ (nur Wochenansicht): Anlege-Dialog ohne Zeitfenster.
   * Datum = heute, falls heute in der angezeigten Woche liegt, sonst der Montag der Woche.
   */
  function handleToolbarCreate() {
    const today = todayIso();
    const monday = mondayOfWeek(weekAnchor);
    const sunday = addDaysIso(monday, 6);
    editingEntry = null;
    createPreset = { date: today >= monday && today <= sunday ? today : monday };
    dialogMode = "create";
    dialogOpen = true;
  }
</script>

<svelte:head>
  <title>ClassMate — Zeiterfassung</title>
</svelte:head>

{#if error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error}
  </p>
{/if}

<section class="flex flex-wrap items-end gap-x-3 gap-y-2 rounded-md border bg-background p-3" aria-label="Filter">
  <div class="flex flex-col gap-1.5">
    <Label for="filter-date-from" class="text-xs text-muted-foreground">Von</Label>
    <Input id="filter-date-from" type="date" bind:value={filterDateFrom} class="h-8 w-40" />
  </div>
  <div class="flex flex-col gap-1.5">
    <Label for="filter-date-to" class="text-xs text-muted-foreground">Bis</Label>
    <Input id="filter-date-to" type="date" bind:value={filterDateTo} class="h-8 w-40" />
  </div>

  <div class="flex flex-col gap-1.5">
    <Label for="filter-category" class="text-xs text-muted-foreground">Kategorie</Label>
    <Select.Root
      type="single"
      items={[{ value: ALL, label: "Alle" }, ...categories.map((c) => ({ value: String(c.id), label: c.name }))]}
      bind:value={filterCategory}
    >
      <Select.Trigger id="filter-category" size="sm" class="w-40">
        <Select.Value placeholder="Alle" />
      </Select.Trigger>
      <Select.Content>
        <Select.Item value={ALL} label="Alle">Alle</Select.Item>
        {#each categories as category (category.id)}
          <Select.Item value={String(category.id)} label={category.name}>{category.name}</Select.Item>
        {/each}
      </Select.Content>
    </Select.Root>
  </div>

  <div class="flex flex-col gap-1.5">
    <Label for="filter-class" class="text-xs text-muted-foreground">Klasse</Label>
    <Select.Root
      type="single"
      items={[{ value: ALL, label: "Alle" }, ...classes.map((c) => ({ value: String(c.id), label: classLabel(c) }))]}
      bind:value={filterClassId}
    >
      <Select.Trigger id="filter-class" size="sm" class="w-40">
        <Select.Value placeholder="Alle" />
      </Select.Trigger>
      <Select.Content>
        <Select.Item value={ALL} label="Alle">Alle</Select.Item>
        {#each classes as cls (cls.id)}
          <Select.Item value={String(cls.id)} label={classLabel(cls)}>{classLabel(cls)}</Select.Item>
        {/each}
      </Select.Content>
    </Select.Root>
  </div>

  <div class="flex flex-col gap-1.5">
    <Label for="filter-subject" class="text-xs text-muted-foreground">Fach</Label>
    <Select.Root
      type="single"
      items={[{ value: ALL, label: "Alle" }, ...subjects.map((s) => ({ value: String(s.id), label: s.name }))]}
      bind:value={filterSubjectId}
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
    <Label for="filter-exam" class="text-xs text-muted-foreground">Leistung</Label>
    <Select.Root
      type="single"
      items={[{ value: ALL, label: "Alle" }, ...exams.map((e) => ({ value: String(e.id), label: examLabel(e.id) }))]}
      bind:value={filterExamId}
    >
      <Select.Trigger id="filter-exam" size="sm" class="w-52">
        <Select.Value placeholder="Alle" />
      </Select.Trigger>
      <Select.Content>
        <Select.Item value={ALL} label="Alle">Alle</Select.Item>
        {#each exams as exam (exam.id)}
          <Select.Item value={String(exam.id)} label={examLabel(exam.id)}>{examLabel(exam.id)}</Select.Item>
        {/each}
      </Select.Content>
    </Select.Root>
  </div>
</section>

<section aria-label="Ansicht" class="space-y-2">
  <!-- Dreispaltiges Grid (1fr auto 1fr): Der Switcher bleibt links stehen und die
       Blättern-Buttons bleiben zentriert, auch wenn sie im Listenmodus ausgeblendet
       sind — der Switcher springt dann nicht nach rechts. -->
  <div class="grid grid-cols-[1fr_auto_1fr] items-center gap-2">
    <div class="inline-flex justify-self-start rounded-md border bg-muted/40 p-0.5" role="group" aria-label="Ansicht wählen">
      {#each VIEW_OPTIONS as option (option.value)}
        <Button
          variant={view === option.value ? "default" : "ghost"}
          size="sm"
          class={cn("h-7 px-2.5 text-xs", view !== option.value && "text-muted-foreground")}
          aria-pressed={view === option.value}
          onclick={() => (view = option.value)}
        >
          {option.label}
        </Button>
      {/each}
    </div>
    <div class="flex items-center gap-1 justify-self-center">
      {#if view === "week" || view === "month"}
        <Button
          variant="outline"
          size="icon-sm"
          onclick={() => (view === "week" ? shiftWeek(-1) : shiftMonthBy(-1))}
          aria-label={view === "week" ? "Vorherige Woche" : "Vorheriger Monat"}
          title={view === "week" ? "Vorherige Woche" : "Vorheriger Monat"}
        >
          <ChevronLeftIcon />
        </Button>
        <Button variant="outline" size="sm" onclick={goToToday}>Heute</Button>
        <Button
          variant="outline"
          size="icon-sm"
          onclick={() => (view === "week" ? shiftWeek(1) : shiftMonthBy(1))}
          aria-label={view === "week" ? "Nächste Woche" : "Nächster Monat"}
          title={view === "week" ? "Nächste Woche" : "Nächster Monat"}
        >
          <ChevronRightIcon />
        </Button>
      {/if}
    </div>
    <div class="flex items-center gap-2 justify-self-end">
      {#if view === "week"}
        <Button variant="default" size="sm" class="h-7 px-2.5 text-xs" onclick={handleToolbarCreate}>
          <PlusIcon />
          Neuer Eintrag
        </Button>
      {/if}
      {#if view === "week" || view === "month"}
        <h2 class="text-sm font-semibold tabular-nums">
          {view === "month" ? monthLabel : `KW ${weekLabel}`}
        </h2>
      {/if}
    </div>
  </div>

  {#if view === "week"}
    <TimeWeekView {days} {entries} {categories} onEntryClick={handleEntryClick} onSlotClick={handleSlotClick} onEntryMove={handleEntryMove} />
  {:else if view === "month"}
    <TimeMonthView {month} {entries} {categories} onDayClick={handleDayClick} />
  {:else if view === "stats"}
    <TimeStatsView {entries} filter={currentFilter()} {classes} {subjects} {categories} />
  {:else}
    <TimeListView
      {entries}
      {categories}
      className={className}
      subjectName={subjectName}
      examLabel={examLabel}
      onEntryClick={handleEntryClick}
    />
  {/if}
</section>

<TimeEntryDialog
  bind:open={dialogOpen}
  mode={dialogMode}
  entry={editingEntry}
  preset={createPreset}
  {classes}
  {subjects}
  {exams}
  {categories}
  onChanged={() => void reload()}
/>
