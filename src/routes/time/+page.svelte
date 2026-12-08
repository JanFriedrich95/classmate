<script lang="ts">
  import {
    errorMessage,
    listClasses,
    listExams,
    listSubjects,
    listTimeEntries,
    type Class,
    type Exam,
    type Subject,
    type TimeEntry,
    type TimeEntryCategory,
    type TimeEntryFilter,
  } from "$lib/ipc";
  import { formatDateDe } from "$lib/date-format.js";
  import {
    addDaysIso,
    mondayOfWeek,
    monthNameDe,
    TIME_CATEGORIES,
    TIME_CATEGORY_LABELS,
    todayIso,
    weekDays,
  } from "$lib/time-utils.js";
  import TimeWeekView from "$lib/components/time/time-week-view.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import * as Select from "$lib/components/ui/select/index.js";
  import ChevronLeftIcon from "@lucide/svelte/icons/chevron-left";
  import ChevronRightIcon from "@lucide/svelte/icons/chevron-right";

  /** Sentinel-Wert der Filter-Selects für „keine Einschränkung“ (Backend: null). */
  const ALL = "all";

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
  let error = $state<string | null>(null);

  // --- Wochen-Navigation: angezeigte Woche liegt am dateFrom (Default: heute) ---
  const weekAnchor = $derived(filterDateFrom || todayIso());
  const days = $derived(weekDays(weekAnchor));
  const weekLabel = $derived(
    `${formatDateDe(days[0])} – ${formatDateDe(days[6])}`,
  );

  function shiftWeek(delta: number) {
    const monday = mondayOfWeek(weekAnchor);
    const next = addDaysIso(monday, delta * 7);
    filterDateFrom = next;
    filterDateTo = addDaysIso(next, 6);
  }

  function goToCurrentWeek() {
    const monday = mondayOfWeek(todayIso());
    filterDateFrom = monday;
    filterDateTo = addDaysIso(monday, 6);
  }

  function className(id: number): string {
    return classes.find((c) => c.id === id)?.name ?? "—";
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
      category: filterCategory === ALL ? null : (filterCategory as TimeEntryCategory),
      classId: toIdOrNull(filterClassId),
      subjectId: toIdOrNull(filterSubjectId),
      examId: toIdOrNull(filterExamId),
    };
  }

  // Stammdaten einmalig laden (Filter-Selects + Anzeige der Verknüpfungen).
  $effect(() => {
    void (async () => {
      try {
        const [loadedClasses, loadedSubjects, loadedExams] = await Promise.all([
          listClasses(),
          listSubjects(),
          listExams(),
        ]);
        classes = loadedClasses;
        subjects = loadedSubjects;
        exams = loadedExams;
      } catch (e) {
        error = errorMessage(e);
      }
    })();
  });

  // Bei Änderungen des effektiven Filters (Woche + Filterleiste) neu laden.
  $effect(() => {
    const filter = currentFilter();
    void (async () => {
      try {
        entries = await listTimeEntries(filter);
        error = null;
      } catch (e) {
        error = errorMessage(e);
      }
    })();
  });

  // Klick-Handler (Dialoge folgen in Stufe C).
  function handleEntryClick(_entry: TimeEntry) {
    // Stufe C: Edit-Dialog öffnen.
  }

  function handleSlotClick(_date: string, _start: string, _end: string) {
    // Stufe C: Anlege-Dialog mit vorbefülltem Datum und Zeitfenster öffnen.
  }
</script>

<svelte:head>
  <title>ClassMate — Zeiterfassung</title>
</svelte:head>

<div class="flex flex-wrap items-center justify-between gap-2">
  <h1 class="text-lg font-semibold tracking-tight">Zeiterfassung</h1>
</div>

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
      items={[{ value: ALL, label: "Alle" }, ...TIME_CATEGORIES.map((c) => ({ value: c, label: TIME_CATEGORY_LABELS[c] }))]}
      bind:value={filterCategory}
    >
      <Select.Trigger id="filter-category" size="sm" class="w-40">
        <Select.Value placeholder="Alle" />
      </Select.Trigger>
      <Select.Content>
        <Select.Item value={ALL} label="Alle">Alle</Select.Item>
        {#each TIME_CATEGORIES as category (category)}
          <Select.Item value={category} label={TIME_CATEGORY_LABELS[category]}>{TIME_CATEGORY_LABELS[category]}</Select.Item>
        {/each}
      </Select.Content>
    </Select.Root>
  </div>

  <div class="flex flex-col gap-1.5">
    <Label for="filter-class" class="text-xs text-muted-foreground">Klasse</Label>
    <Select.Root
      type="single"
      items={[{ value: ALL, label: "Alle" }, ...classes.map((c) => ({ value: String(c.id), label: c.name }))]}
      bind:value={filterClassId}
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

<section aria-label="Wochenansicht" class="space-y-2">
  <div class="flex flex-wrap items-center justify-between gap-2">
    <div class="flex items-center gap-1">
      <Button variant="outline" size="icon-sm" onclick={() => shiftWeek(-1)} aria-label="Vorherige Woche" title="Vorherige Woche">
        <ChevronLeftIcon />
      </Button>
      <Button variant="outline" size="sm" onclick={goToCurrentWeek}>Heute</Button>
      <Button variant="outline" size="icon-sm" onclick={() => shiftWeek(1)} aria-label="Nächste Woche" title="Nächste Woche">
        <ChevronRightIcon />
      </Button>
    </div>
    <h2 class="text-sm font-semibold tabular-nums">
      KW {weekLabel}
    </h2>
    <span class="text-xs text-muted-foreground tabular-nums">
      {monthNameDe(Number(weekAnchor.slice(5, 7)))} {weekAnchor.slice(0, 4)}
    </span>
  </div>
  <TimeWeekView {days} {entries} onEntryClick={handleEntryClick} onSlotClick={handleSlotClick} />
</section>
