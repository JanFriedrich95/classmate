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
  import { cn } from "$lib/utils.js";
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

  /** ISO-Datum (JJJJ-MM-TT) als TT.MM.JJJJ. */
  function formatDate(iso: string): string {
    const [year, month, day] = iso.split("-");
    return `${day}.${month}.${year}`;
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
  <div class="grid items-start gap-4 lg:grid-cols-2">
    <Skeleton class="h-44" />
    <Skeleton class="h-44" />
  </div>
  <Skeleton class="h-36" />
  <Skeleton class="h-56" />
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
    <div class="grid items-start gap-4 lg:grid-cols-2">
      <section class="rounded-md border bg-background" aria-label="Anstehende Leistungen">
        <div class="flex items-center justify-between border-b px-3 py-2">
          <h2 class="flex items-center gap-1.5 text-sm font-semibold">
            <CalendarClockIcon class="size-4 text-muted-foreground" />
            Anstehende Leistungen
          </h2>
          <span class="text-xs text-muted-foreground tabular-nums">
            {summary.upcoming_exams.length}
          </span>
        </div>
        {#if summary.upcoming_exams.length > 0}
          <ul class="flex max-h-80 flex-col gap-2 overflow-y-auto p-3">
            {#each summary.upcoming_exams as exam (exam.exam_id)}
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
                        <span
                          class={cn(
                            "text-xs whitespace-nowrap tabular-nums",
                            dayDiff(exam.date) === 0
                              ? "font-semibold text-primary"
                              : "text-muted-foreground",
                          )}
                        >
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
          </ul>
        {:else}
          <p class="p-3 text-sm text-muted-foreground">Keine anstehenden Leistungen.</p>
        {/if}
      </section>

      <section class="rounded-md border bg-background" aria-label="Unvollständige Leistungen">
        <div class="flex items-center justify-between border-b px-3 py-2">
          <h2 class="flex items-center gap-1.5 text-sm font-semibold">
            <ListChecksIcon class="size-4 text-muted-foreground" />
            Unvollständige Leistungen
          </h2>
          <span class="text-xs text-muted-foreground tabular-nums">
            {summary.incomplete_exams.length}
          </span>
        </div>
        {#if summary.incomplete_exams.length > 0}
          <ul class="flex max-h-80 flex-col gap-2 overflow-y-auto p-3">
            {#each summary.incomplete_exams as exam (exam.exam_id)}
              <li>
                <a
                  href={`/assessments/${exam.exam_id}`}
                  class="block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
                  title={`${examTitle(exam)} — Noten erfassen`}
                >
                  <Card.Root size="sm" class="transition-colors hover:bg-muted/50">
                    <Card.Content class="gap-1">
                      <div class="flex items-baseline justify-between gap-2">
                        <p class="truncate text-sm font-medium">{examTitle(exam)}</p>
                        <span class="text-xs text-muted-foreground whitespace-nowrap tabular-nums">
                          {formatDate(exam.date)}
                        </span>
                      </div>
                      <p class="text-xs text-muted-foreground">
                        {exam.class_name} · {exam.subject_name}
                      </p>
                      <p class="text-xs tabular-nums">
                        <span class={cn(exam.entered < exam.total && "text-destructive")}>
                          {exam.entered} von {exam.total} erfasst
                        </span>
                      </p>
                    </Card.Content>
                  </Card.Root>
                </a>
              </li>
            {/each}
          </ul>
        {:else}
          <p class="p-3 text-sm text-muted-foreground">
            Alle Noten in vergangenen Leistungen erfasst.
          </p>
        {/if}
      </section>
    </div>

    <section class="rounded-md border bg-background" aria-label="Klassenübersicht">
      <div class="flex items-center justify-between border-b px-3 py-2">
        <h2 class="flex items-center gap-1.5 text-sm font-semibold">
          <UsersIcon class="size-4 text-muted-foreground" />
          Klassen
        </h2>
        <span class="text-xs text-muted-foreground tabular-nums">{summary.classes.length}</span>
      </div>
      <div class="grid grid-cols-2 gap-3 p-3 sm:grid-cols-3 xl:grid-cols-5">
        {#each summary.classes as cls (cls.class_id)}
          <a
            href={`/classes?class=${cls.class_id}`}
            class="block rounded-xl focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
            title={`Klasse ${cls.name} öffnen`}
          >
            <Card.Root size="sm" class="h-full transition-colors hover:bg-muted/50">
              <Card.Content class="gap-1">
                <p class="truncate text-sm font-semibold">{cls.name}</p>
                <p class="text-xs text-muted-foreground tabular-nums">
                  {cls.student_count} Schüler
                </p>
                <p class="text-lg font-semibold leading-tight tabular-nums">
                  {formatGrade(cls.class_average, cls.class_id)}
                </p>
                <p class="text-xs text-muted-foreground">Klassenschnitt</p>
              </Card.Content>
            </Card.Root>
          </a>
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
  {/if}
{/if}
