<script lang="ts">
  import {
    dashboardSummary,
    errorMessage,
    listGradingSchemes,
    type DashboardIncompleteExam,
    type DashboardRecentGrade,
    type DashboardSummary,
    type DashboardUpcomingExam,
    type GradingScheme,
  } from "$lib/ipc";
  import { formatSchemeValue } from "$lib/grading-model.js";
  import { formatDateDe as formatDate } from "$lib/date-format.js";
  import { classesState } from "$lib/classes-state.svelte.js";
  import { effectiveClassColor } from "$lib/class-colors";
  import { cn } from "$lib/utils.js";
  import ClassCard from "$lib/components/class-card.svelte";
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";
  import CalendarClockIcon from "@lucide/svelte/icons/calendar-clock";
  import ListChecksIcon from "@lucide/svelte/icons/list-checks";
  import UsersIcon from "@lucide/svelte/icons/users";
  import ClockIcon from "@lucide/svelte/icons/clock";
  import PlusIcon from "@lucide/svelte/icons/plus";

  let summary = $state<DashboardSummary | null>(null);
  let schemes = $state<GradingScheme[]>([]);
  let loading = $state(true);
  let error = $state<string | null>(null);

  /** Heutiges Datum als ISO-String (JJJJ-MM-TT) in lokaler Zeit — Arg für dashboard_summary. */
  const today = todayIso();

  // Lädt alle Dashboard-Daten beim Mount in EINEM read-only Aufruf plus die Notenschemata
  // (für die scheme-abhängige Anzeige der Schnitte/Noten).
  // State wird erst nach dem ersten await geschrieben, daher läuft der Effekt nur einmal.
  $effect(() => {
    void (async () => {
      try {
        const [loadedSummary, loadedSchemes] = await Promise.all([
          dashboardSummary(today),
          listGradingSchemes(),
          classesState.reload(),
        ]);
        summary = loadedSummary;
        schemes = loadedSchemes;
        error = null;
      } catch (e) {
        error = errorMessage(e);
      } finally {
        loading = false;
      }
    })();
  });

  /** Notenschema einer Klasse über ihre ID. */
  function schemeOfClass(classId: number): GradingScheme | null {
    return (
      schemes.find((s) => s.id === summary?.classes.find((c) => c.class_id === classId)?.grading_scheme_id) ??
      null
    );
  }

  // Frische Installation ohne Klassen: Einstiegshilfe statt leerer Widgets.
  const hasClasses = $derived((summary?.classes.length ?? 0) > 0);

  /** Heutiges Datum als ISO-String (JJJJ-MM-TT) in lokaler Zeit. */
  function todayIso(): string {
    const now = new Date();
    const month = String(now.getMonth() + 1).padStart(2, "0");
    const day = String(now.getDate()).padStart(2, "0");
    return `${now.getFullYear()}-${month}-${day}`;
  }

  /** Ganze Tage zwischen ISO-Datum und heute (positiv = Zukunft). */
  function dayDiff(iso: string): number {
    const [y, m, d] = iso.split("-").map(Number);
    const [ty, tm, td] = today.split("-").map(Number);
    return Math.round((Date.UTC(y, m - 1, d) - Date.UTC(ty, tm - 1, td)) / 86_400_000);
  }

  /** „Heute“/„Morgen“/„Übermorgen“, sonst TT.MM.JJJJ. */
  function whenLabel(iso: string): string {
    const diff = dayDiff(iso);
    if (diff === 0) return "Heute";
    if (diff === 1) return "Morgen";
    if (diff === 2) return "Übermorgen";
    return formatDate(iso);
  }

  /** Wert gemäß dem Notenschema der Klasse formatieren; „–“ wenn keine vorliegt. */
  function formatGrade(value: number | null, classId: number): string {
    return formatSchemeValue(schemeOfClass(classId)?.kind ?? "grade", value);
  }

  const gradeTypeLabels: Record<string, string> = {
    muendlich: "Mündlich",
    heft: "Heft",
    sonstige: "Sonstige",
  };

  /** Anzeige der Art: bei KA-Noten die Art der Leistung, sonst der Notentyp der Einzelnote. */
  function kindLabel(grade: DashboardRecentGrade): string {
    return grade.exam_id !== null ? grade.kind : (gradeTypeLabels[grade.kind] ?? grade.kind);
  }

  function examTitle(exam: DashboardUpcomingExam | DashboardIncompleteExam): string {
    return exam.title ? `${exam.kind} — ${exam.title}` : exam.kind;
  }

  // --- Gruppierung der Anstehend-Liste: heute / diese Woche / später -------------------

  const upcomingToday = $derived(summary?.upcoming_exams.filter((e) => dayDiff(e.date) === 0) ?? []);
  const upcomingWeek = $derived(
    summary?.upcoming_exams.filter((e) => {
      const d = dayDiff(e.date);
      return d >= 1 && d <= 7;
    }) ?? [],
  );
  const upcomingLater = $derived(summary?.upcoming_exams.filter((e) => dayDiff(e.date) > 7) ?? []);

  /** Unvollständige (vergangene) Leistungen gruppiert nach Klassen-ID für die Karten-Badges. */
  const incompleteByClass = $derived(
    summary
      ? summary.incomplete_exams.reduce((acc, e) => acc.set(e.class_id, (acc.get(e.class_id) ?? 0) + 1), new Map<number, number>())
      : new Map<number, number>(),
  );

  /** Hat die Klasse irgendeine Leistung (anstehend oder unvollständig sichtbar im Summary)? */
  function classHasExams(classId: number): boolean {
    return (
      (summary?.upcoming_exams.some((e) => e.class_id === classId) ?? false) ||
      (summary?.incomplete_exams.some((e) => e.class_id === classId) ?? false)
    );
  }
</script>

<svelte:head>
  <title>ClassMate — Dashboard</title>
</svelte:head>

<div class="flex flex-wrap items-center justify-between gap-2">
  <h1 class="text-lg font-semibold tracking-tight">Dashboard</h1>
  <p class="text-sm text-muted-foreground tabular-nums">{formatDate(today)}</p>
</div>

{#if error}
  <p role="alert" class="rounded-md border border-destructive/50 bg-destructive/10 px-3 py-2 text-sm text-destructive">
    {error}
  </p>
{/if}

{#if loading}
  <div class="grid items-start gap-4 lg:grid-cols-3">
    <Skeleton class="h-72 lg:col-span-1" />
    <div class="flex flex-col gap-4 lg:col-span-2">
      <Skeleton class="h-44" />
      <Skeleton class="h-56" />
    </div>
  </div>
{:else if summary}
  {#if !hasClasses}
    <Card.Root class="border-dashed">
      <Card.Header>
        <Card.Title>Willkommen bei ClassMate</Card.Title>
        <Card.Description>
          Lege deine erste Klasse an, um Schüler, Leistungen und Noten zu verwalten.
        </Card.Description>
      </Card.Header>
      <Card.Content>
        <Button href="/classes">
          <PlusIcon /> Klasse anlegen
        </Button>
      </Card.Content>
    </Card.Root>
  {:else}
    <!-- Asymmetrisches Layout: schmale Anstehend-Spalte (1/3) links, breiter Inhaltsbereich
         (2/3) rechts mit Klassen-Grid und Noten-Tabelle. Stapelt unter lg einspaltig. -->
    <div class="grid items-start gap-4 lg:grid-cols-3">
      <section class="rounded-md border bg-background lg:col-span-1" aria-label="Anstehende Leistungen">
        <div class="flex items-center justify-between border-b px-3 py-2">
          <h2 class="flex items-center gap-1.5 text-sm font-semibold">
            <CalendarClockIcon class="size-4 text-muted-foreground" />
            Anstehend
          </h2>
          <span class="text-xs text-muted-foreground tabular-nums">
            {summary.upcoming_exams.length}
          </span>
        </div>
        {#if summary.upcoming_exams.length > 0}
          <ul class="flex max-h-[34rem] flex-col gap-2 overflow-y-auto p-3">
            {#if upcomingToday.length > 0}
              <li class="pt-0.5 text-[10px] font-semibold uppercase tracking-wide text-indigo-600 dark:text-indigo-400">
                Heute
              </li>
              {#each upcomingToday as exam (exam.exam_id)}
                <li>
                  <a
                    href={`/assessments/${exam.exam_id}`}
                    class="block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                    title={`${examTitle(exam)} — Details öffnen`}
                  >
                    <!-- Heute-Termin: Indigo-Border + dezente Indigo-Tönung als einzige Akzentfläche -->
                    <Card.Root
                      size="sm"
                      class="border-indigo-500/60 bg-indigo-500/[0.07] transition-colors hover:bg-indigo-500/10 dark:border-indigo-400/50 dark:bg-indigo-400/10 dark:hover:bg-indigo-400/15"
                    >
                      <Card.Content class="gap-1">
                        <div class="flex items-baseline justify-between gap-2">
                          <p class="truncate text-sm font-medium">{examTitle(exam)}</p>
                          <span class="text-xs font-semibold whitespace-nowrap tabular-nums text-indigo-600 dark:text-indigo-400">
                            {whenLabel(exam.date)}
                          </span>
                        </div>
                        <p class="text-xs text-muted-foreground">
                          {exam.class_name} · {exam.subject_name}
                        </p>
                      </Card.Content>
                    </Card.Root>
                  </a>
                </li>
              {/each}
            {/if}
            {#if upcomingWeek.length > 0}
              <li class="pt-0.5 text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">
                Diese Woche
              </li>
              {#each upcomingWeek as exam (exam.exam_id)}
                <li>
                  <a
                    href={`/assessments/${exam.exam_id}`}
                    class="block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                    title={`${examTitle(exam)} — Details öffnen`}
                  >
                  <Card.Root size="sm" class="transition-colors hover:bg-muted/50">
                    <Card.Content class="gap-1">
                      <div class="flex items-baseline justify-between gap-2">
                        <p class="truncate text-sm font-medium">{examTitle(exam)}</p>
                        <span class="text-xs whitespace-nowrap tabular-nums text-muted-foreground">
                          {whenLabel(exam.date)}
                        </span>
                      </div>
                      <p class="text-xs text-muted-foreground">
                        {exam.class_name} · {exam.subject_name}
                      </p>
                    </Card.Content>
                  </Card.Root>
                  </a>
                </li>
              {/each}
            {/if}
            {#if upcomingLater.length > 0}
              <li class="pt-0.5 text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">
                Später
              </li>
              {#each upcomingLater as exam (exam.exam_id)}
                <li>
                  <a
                    href={`/assessments/${exam.exam_id}`}
                    class="block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                    title={`${examTitle(exam)} — Details öffnen`}
                  >
                  <Card.Root size="sm" class="transition-colors hover:bg-muted/50">
                    <Card.Content class="gap-1">
                      <div class="flex items-baseline justify-between gap-2">
                        <p class="truncate text-sm font-medium">{examTitle(exam)}</p>
                        <span class="text-xs whitespace-nowrap tabular-nums text-muted-foreground">
                          {whenLabel(exam.date)}
                        </span>
                      </div>
                      <p class="text-xs text-muted-foreground">
                        {exam.class_name} · {exam.subject_name}
                      </p>
                    </Card.Content>
                  </Card.Root>
                  </a>
                </li>
              {/each}
            {/if}
          </ul>
        {:else}
          <p class="p-3 text-sm text-muted-foreground">Keine anstehenden Leistungen.</p>
        {/if}
        {#if summary.incomplete_exams.length > 0}
          <!-- Hinweis-Zeile statt eigenem Widget: unvollständige Leistungen mit Link zum
               Erfassen (bestehendes Ziel /assessments/[id]) -->
          <div class="border-t px-3 py-2">
            <p class="flex items-center gap-1.5 text-xs text-muted-foreground">
              <ListChecksIcon class="size-3.5 shrink-0" />
              {summary.incomplete_exams.length}
              {summary.incomplete_exams.length === 1 ? "vergangene Leistung hat" : "vergangene Leistungen haben"} noch offene Noten:
            </p>
            <ul class="mt-1 flex flex-col gap-0.5">
              {#each summary.incomplete_exams as exam (exam.exam_id)}
                <li>
                  <a
                    href={`/assessments/${exam.exam_id}`}
                    class="block truncate rounded-sm text-xs text-primary hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                    title={`${examTitle(exam)} — Noten erfassen`}
                  >
                    {examTitle(exam)} · {exam.class_name} ({exam.entered}/{exam.total})
                  </a>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </section>

      <div class="flex flex-col gap-4 lg:col-span-2">
        <section class="rounded-md border bg-background" aria-label="Klassenübersicht">
          <div class="flex items-center justify-between border-b px-3 py-2">
            <h2 class="flex items-center gap-1.5 text-sm font-semibold">
              <UsersIcon class="size-4 text-muted-foreground" />
              Klassen
            </h2>
            <span class="text-xs text-muted-foreground tabular-nums">{summary.classes.length}</span>
          </div>
          <div class="grid grid-cols-2 gap-3 p-3 sm:grid-cols-3">
            {#each summary.classes as cls (cls.class_id)}
              {@const subject = classesState.subjectById(cls.subject_id)}
              <ClassCard
                name={cls.name}
                href={`/classes/${cls.class_id}`}
                studentCount={cls.student_count}
                averageText={formatGrade(cls.class_average, cls.class_id)}
                color={effectiveClassColor(cls.color, subject?.color ?? "#6b7280")}
                subjectName={subject?.name}
                incompleteCount={incompleteByClass.get(cls.class_id) ?? 0}
                hint={cls.student_count === 0
                  ? { label: "Schüler anlegen", href: `/classes/${cls.class_id}` }
                  : !classHasExams(cls.class_id)
                    ? { label: "Erste Leistung anlegen", href: "/assessments?create=1" }
                    : undefined}
              />
            {/each}
          </div>
        </section>

        <section class="overflow-hidden rounded-md border bg-background" aria-label="Zuletzt erfasste Noten">
          <div class="flex items-center justify-between border-b px-3 py-2">
            <h2 class="flex items-center gap-1.5 text-sm font-semibold">
              <ClockIcon class="size-4 text-muted-foreground" />
              Zuletzt erfasste Noten
            </h2>
            <span class="text-xs text-muted-foreground tabular-nums">
              {summary.recent_grades.length}
            </span>
          </div>
          {#if summary.recent_grades.length > 0}
            <Table>
              <TableHeader>
                <TableRow class="hover:bg-transparent">
                  <TableHead class="h-8 px-2 text-xs">Datum</TableHead>
                  <TableHead class="h-8 px-2 text-xs">Schüler</TableHead>
                  <TableHead class="h-8 px-2 text-xs">Klasse</TableHead>
                  <TableHead class="h-8 px-2 text-xs">Fach</TableHead>
                  <TableHead class="h-8 px-2 text-xs">Art</TableHead>
                  <TableHead class="h-8 px-2 text-right text-xs">Note</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {#each summary.recent_grades as grade (grade.grade_id)}
                  <TableRow>
                    <TableCell class="px-2 py-1 text-sm whitespace-nowrap tabular-nums">
                      {formatDate(grade.date)}
                    </TableCell>
                    <TableCell class="px-2 py-1 text-sm whitespace-nowrap">
                      {grade.last_name}, {grade.first_name}
                    </TableCell>
                    <TableCell class="px-2 py-1 text-sm">{grade.class_name}</TableCell>
                    <TableCell class="px-2 py-1 text-sm">{grade.subject_name}</TableCell>
                    <TableCell class="px-2 py-1 text-sm whitespace-nowrap">
                      {kindLabel(grade)}
                    </TableCell>
                    <TableCell class="px-2 py-1 text-right text-sm tabular-nums">
                      {formatGrade(grade.value, grade.class_id)}
                    </TableCell>
                  </TableRow>
                {/each}
              </TableBody>
            </Table>
          {:else}
            <p class="p-3 text-sm text-muted-foreground">Noch keine Noten erfasst.</p>
          {/if}
        </section>
      </div>
    </div>
  {/if}
{/if}
