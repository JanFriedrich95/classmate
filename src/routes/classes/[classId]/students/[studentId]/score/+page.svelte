<script lang="ts">
  import { page } from "$app/state";
  import {
    errorMessage,
    getTermSettings,
    studentScoreOverview,
    type StudentScoreExam,
    type StudentScoreOverview,
    type TermSettings,
  } from "$lib/ipc";
  import { type TermFilter } from "$lib/terms.js";
  import TermFilterChips from "$lib/components/term-filter-chips.svelte";
  import { effectiveClassColor } from "$lib/class-colors";
  import { formatNumDe, formatSchemeValue, schemeScaleLabel } from "$lib/grading-model.js";
  import { scoreColorClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { formatWeightingWithPercent } from "$lib/weighting-model.js";
  import { formatDateDe as formatDate } from "$lib/date-format.js";
  import { cn } from "$lib/utils.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import { Skeleton } from "$lib/components/ui/skeleton/index.js";
  import { Switch } from "$lib/components/ui/switch/index.js";
  import { Label } from "$lib/components/ui/label/index.js";
  import {
    Table,
    TableBody,
    TableCell,
    TableHead,
    TableHeader,
    TableRow,
  } from "$lib/components/ui/table/index.js";
  import ScoreExportButton from "$lib/components/score-export-button.svelte";
  import { stichtagDe, type ScoreExportStatus } from "$lib/score-export.js";
  import ArrowLeftIcon from "@lucide/svelte/icons/arrow-left";
  import StickyNoteIcon from "@lucide/svelte/icons/sticky-note";

  const classId = $derived(Number(page.params.classId));
  const studentId = $derived(Number(page.params.studentId));

  let data = $state<StudentScoreOverview | null>(null);
  let loading = $state(true);
  let error = $state<string | null>(null);

  /** Inline-Status des PDF-Exports (Erfolg mit Pfad / Fehler), siehe ScoreExportButton. */
  let exportStatus = $state<ScoreExportStatus | null>(null);

  /** Toggle „Kommentare anzeigen“ (Default AUS, nur pro Seitenaufruf — keine Persistenz). */
  let showComments = $state(false);

  // ---------- Halbjahres-Filter (nur sichtbar, wenn die Funktion global aktiv ist) ----------
  // term_feature_enabled wird einmalig beim Laden der Seite über getTermSettings ermittelt;
  // der Filter selbst ist sitzungslokal, Default „Alle“ (null).
  let termSettings = $state<TermSettings | null>(null);
  let termFilter = $state<TermFilter | null>(null);
  const termFeatureEnabled = $derived(termSettings?.enabled ?? false);

  /** Stichtag = Datum der Anzeige, lokal als TT.MM.JJJJ (für den PDF-Export). */
  const stichtag = stichtagDe();

  async function load(cId: number, sId: number, term: TermFilter | null) {
    loading = true;
    try {
      data = await studentScoreOverview(cId, sId, term);
      error = null;
    } catch (e) {
      error = errorMessage(e);
    } finally {
      loading = false;
    }
  }

  // Start: Halbjahres-Einstellungen laden (einmalig — steuert nur die Sichtbarkeit der
  // HJ-Chips). State wird erst nach dem ersten await geschrieben, daher läuft der Effekt
  // nur einmal.
  $effect(() => {
    void (async () => {
      try {
        termSettings = await getTermSettings();
      } catch {
        // Sichtbarkeit der Chips fällt auf „aus“ zurück (termFeatureEnabled = false).
      }
    })();
  });

  // EIN read-only Aufruf bündelt alle Daten der Score-Seite (Leistungen mit Punkten UND
  // Einzelnoten der Klasse, Endnote im Backend berechnet — Migration 0010: fach-los, eine
  // Klasse = ein Fach). Läuft bei Klassen-/Schüler- ODER Halbjahr-Wechsel neu (term-Parameter).
  $effect(() => {
    void load(classId, studentId, termFilter);
  });

  const scheme = $derived(data?.scheme ?? null);

  /** Effektive Klassenfarbe (Override ?? Fachfarbe) — einzige Auflösungsstelle via Utility. */
  const classColor = $derived(
    data ? effectiveClassColor(data.class_color, data.subject_color) : "#6b7280",
  );

  /** Mindestens eine Note erfasst? (steuert den Leer-Hinweis für den ganzen Schüler) */
  const hasAnyGrades = $derived(data?.average !== null);

  /** Wert gemäß dem Notenschema der Klasse formatieren (Noten: 1 Nachkommastelle, Punkte: bis 2); „–“ wenn keine vorliegt. */
  function formatGrade(value: number | null): string {
    return formatSchemeValue(scheme?.kind ?? "grade", value);
  }

  /**
   * Farbklasse für einen Notenwert/Schnitt gemäß Schema (grün = gut bis rot = schlecht).
   * null = keine Färbung (fehlende Note oder Toggle in den Einstellungen aus).
   */
  function gradeColorClass(value: number | null): string | null {
    if (!appSettings.colorGrades) return null;
    return scoreColorClass(value, scheme);
  }

  /** Prozentwert mit einer Nachkommastelle und deutschem Komma („83,3 %“); „–“ wenn nicht berechenbar. */
  function formatPercent(value: number | null): string {
    if (value === null) return "–";
    return `${formatNumDe(value, 1)} %`;
  }

  /** Nenner für den Prozentwert einer Leistung: max_points, hilfsweise Summe der Aufgaben-Maxima. */
  function examDenominator(exam: StudentScoreExam): number | null {
    if (exam.max_points !== null && Number.isFinite(exam.max_points) && exam.max_points > 0) {
      return exam.max_points;
    }
    const sum = exam.tasks.reduce((acc, t) => acc + t.max_points, 0);
    return sum > 0 ? sum : null;
  }

  /**
   * Punkte-Anzeige einer Leistung: „40 / 40“, sobald alle Aufgaben Punkte haben;
   * „–“ ohne Punktesystem bzw. bei unvollständiger Erfassung.
   */
  function examPointsLabel(exam: StudentScoreExam): string {
    if (exam.tasks.length === 0 || exam.sum_points === null) return "–";
    const denom = examDenominator(exam);
    if (denom === null) return formatNumDe(exam.sum_points);
    return `${formatNumDe(exam.sum_points)} / ${formatNumDe(denom)}`;
  }

  /** Pro-Aufgaben-Aufschlüsselung als Tooltip-Text („Aufgabe 1: 25 / 25, …“); null ohne Aufgaben. */
  function examTaskBreakdown(exam: StudentScoreExam): string | null {
    if (exam.tasks.length === 0) return null;
    return exam.tasks
      .map((t, i) => {
        const p = exam.points[i];
        return `Aufgabe ${t.nr}: ${p === null ? "–" : formatNumDe(p)} / ${formatNumDe(t.max_points)}`;
      })
      .join(", ");
  }

  const gradeTypeLabels: Record<string, string> = {
    muendlich: "Mündlich",
    heft: "Heft",
    sonstige: "Sonstige",
  };

  /** Noch keine Noten in der Klasse des Schülers (average null ⟺ keine Noten). */
  const hasNoGrades = $derived(data?.average === null);
</script>

<svelte:head>
  <title>
    ClassMate — Score{data ? ` · ${data.last_name}, ${data.first_name}` : ""}
  </title>
</svelte:head>

<div class="flex flex-col gap-5">
  <a
    href={`/classes/${classId}`}
    class="inline-flex w-fit items-center gap-1 text-sm text-muted-foreground underline-offset-2 hover:text-foreground hover:underline"
  >
    <ArrowLeftIcon class="size-4" />
    Zurück zur Klasse {data?.class_name ?? ""}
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

  {#if loading && !data}
    <div class="flex flex-col gap-4">
      <Skeleton class="h-16 w-72" />
      <div class="grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-4">
        <Skeleton class="h-24" />
        <Skeleton class="h-24" />
        <Skeleton class="h-24" />
      </div>
      <Skeleton class="h-56" />
    </div>
  {:else if data}
    <article class="flex flex-col gap-6">
      <!-- Kopf: Schüler, Klasse, Notenschema — fach-los vorangestellt. -->
      <header class="flex flex-wrap items-end justify-between gap-3">
        <div>
          <p class="text-sm font-medium text-muted-foreground">Score</p>
          <h1 class="text-3xl font-semibold tracking-tight">
            {data.last_name}, {data.first_name}
          </h1>
          <p class="mt-1 flex items-center gap-1.5 text-sm text-muted-foreground">
            <span class="size-2.5 shrink-0 rounded-full" style:background-color={classColor} aria-hidden="true"></span>
            Klasse {data.class_name} — {data.subject_name}
            {#if data.archived}
              <span
                class="ml-1 rounded-md border border-amber-500/50 bg-amber-500/10 px-1.5 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-400"
                title="Diese Klasse ist archiviert (nur über den Archiv-Bereich erreichbar)."
              >
                Archiviert
              </span>
            {/if}
            {#if scheme}
              · Schema „{scheme.name}“ ({schemeScaleLabel(scheme)})
            {/if}
          </p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <!-- Halbjahr-Filter: nur sichtbar, wenn die Funktion in /config aktiviert ist. -->
          <TermFilterChips enabled={termFeatureEnabled} bind:term={termFilter} />
          <Switch id="show-comments" bind:checked={showComments} size="sm" />
          <Label for="show-comments" class="text-sm font-normal text-muted-foreground">
            Kommentare anzeigen
          </Label>
          <ScoreExportButton
            variant="student"
            id={studentId}
            stem={`${data.last_name}-${data.class_name}`}
            showComments={showComments}
            term={termFilter}
            bind:status={exportStatus}
          />
        </div>
      </header>

      <!-- Schüler-Kommentar (students.comment) als eigener Abschnitt — nur bei aktivem Toggle. -->
      {#if showComments && data.student_comment}
        <section aria-labelledby="score-schueler-kommentar" class="rounded-md border bg-background p-3">
          <h2 id="score-schueler-kommentar" class="text-sm font-semibold">Kommentar</h2>
          <p class="mt-1 text-sm whitespace-pre-wrap">{data.student_comment}</p>
        </section>
      {/if}

      <!-- Gesamtübersicht: voraussichtliche Endnote der Klasse als Kachel (eine Klasse = ein
           Fach, Migration 0010 — keine Fach-Kacheln mehr). -->
      <section aria-labelledby="score-gesamtuebersicht">
        <h2 id="score-gesamtuebersicht" class="text-sm font-semibold">
          Gesamtübersicht
          <span class="font-normal text-muted-foreground">— voraussichtliche Endnote</span>
        </h2>
        <div class="mt-2 grid grid-cols-2 gap-3 sm:grid-cols-3 xl:grid-cols-4">
          <Card.Root size="sm">
            <Card.Content class="gap-1">
              <p class="truncate text-sm font-medium">{data.subject_name}</p>
              <p
                class={cn(
                  "-mx-1 w-fit rounded-md px-1 text-4xl font-semibold leading-tight tabular-nums",
                  data.average === null && "text-muted-foreground",
                  gradeColorClass(data.average),
                )}
              >
                {formatGrade(data.average)}
              </p>
              <p class="text-xs text-muted-foreground">Voraussichtliche Endnote</p>
            </Card.Content>
          </Card.Root>
        </div>
      </section>

      {#if !hasAnyGrades}
        <p class="rounded-md border border-dashed px-3 py-6 text-center text-sm text-muted-foreground">
          Für {data.first_name} {data.last_name} sind noch keine Noten erfasst.
        </p>
      {/if}

      <!-- Abschnitt mit Leistungen, Einzelnoten und voraussichtlicher Endnote der Klasse
           (eine Klasse = ein Fach, Migration 0010 — keine Fach-Sektionen mehr). -->
      <section
        aria-labelledby="score-fach"
        class="overflow-hidden rounded-md border bg-background"
      >
          <div class="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-2">
            <h2 id="score-fach" class="text-sm font-semibold">
              {data.subject_name}
            </h2>
            <p class="flex items-baseline gap-2">
              <span class="text-xs text-muted-foreground">Voraussichtliche Endnote</span>
              <span
                class={cn(
                  "rounded-md px-2 py-0.5 text-2xl font-semibold tabular-nums",
                  data.average === null && "text-muted-foreground",
                  gradeColorClass(data.average),
                )}
              >
                {formatGrade(data.average)}
              </span>
            </p>
          </div>

          <div class="flex flex-col gap-4 p-3">
            <div class="flex flex-col gap-2">
              <h3 class="text-xs font-medium tracking-wide text-muted-foreground uppercase">
                Leistungen
              </h3>
              {#if data.exams.length > 0}
                <div class="overflow-x-auto rounded-md border">
                  <Table>
                    <TableHeader>
                      <TableRow class="hover:bg-transparent">
                        <TableHead class="h-8 px-2 text-xs">Datum</TableHead>
                        <TableHead class="h-8 px-2 text-xs">Leistung</TableHead>
                        <TableHead class="h-8 px-2 text-right text-xs">Punkte</TableHead>
                        <TableHead class="h-8 px-2 text-right text-xs">Prozent</TableHead>
                        <TableHead class="h-8 px-2 text-right text-xs">Note</TableHead>
                        {#if showComments}
                          <TableHead class="h-8 px-2 text-right text-xs">Kommentar</TableHead>
                        {/if}
                        <TableHead class="h-8 px-2 text-right text-xs">Gewichtung</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {#each data.exams as exam (exam.exam_id)}
                        <TableRow>
                          <TableCell class="px-2 py-1 text-sm whitespace-nowrap tabular-nums">
                            {formatDate(exam.date)}
                          </TableCell>
                          <TableCell class="px-2 py-1 text-sm whitespace-nowrap">
                            {exam.kind}{exam.title ? ` — ${exam.title}` : ""}
                            {#if exam.input_mode === "direct"}
                              <span
                                class="ml-1 rounded-sm border px-1 text-[10px] text-muted-foreground"
                                title="Einfache Leistung: Note direkt im Notenraster der Klasse erfasst"
                              >
                                direkt
                              </span>
                            {/if}
                          </TableCell>
                          <TableCell
                            class="px-2 py-1 text-right text-sm tabular-nums"
                            title={examTaskBreakdown(exam) ?? undefined}
                          >
                            {#if exam.tasks.length === 0 || exam.sum_points === null}
                              <span class="text-muted-foreground">–</span>
                            {:else}
                              {examPointsLabel(exam)}
                            {/if}
                          </TableCell>
                          <TableCell
                            class={cn(
                              "px-2 py-1 text-right text-sm tabular-nums",
                              exam.percent === null && "text-muted-foreground",
                            )}
                          >
                            {formatPercent(exam.percent)}
                          </TableCell>
                          <TableCell
                            class={cn(
                              "px-2 py-1 text-right text-sm font-medium tabular-nums",
                              exam.value === null && "text-muted-foreground",
                              gradeColorClass(exam.value),
                            )}
                          >
                            {formatGrade(exam.value)}
                          </TableCell>
                          {#if showComments}
                            <TableCell
                              class="max-w-48 truncate px-2 py-1 text-right text-xs text-muted-foreground"
                              title={exam.note ?? undefined}
                            >
                              {#if exam.note}
                                <span class="inline-flex items-center gap-1">
                                  <StickyNoteIcon class="size-3 shrink-0 fill-current" />
                                  {exam.note}
                                </span>
                              {/if}
                            </TableCell>
                          {/if}
                          <TableCell class="px-2 py-1 text-right text-sm whitespace-nowrap tabular-nums">
                            {formatWeightingWithPercent(exam.weighting, exam.weight_percent)}
                          </TableCell>
                        </TableRow>
                      {/each}
                    </TableBody>
                  </Table>
                </div>
              {:else}
                <p class="text-sm text-muted-foreground">Keine Leistungen in dieser Klasse angelegt.</p>
              {/if}
            </div>

            <div class="flex flex-col gap-2">
              <h3 class="text-xs font-medium tracking-wide text-muted-foreground uppercase">
                Einzelnoten
              </h3>
              {#if data.individual_grades.length > 0}
                <div class="overflow-x-auto rounded-md border">
                  <Table>
                    <TableHeader>
                      <TableRow class="hover:bg-transparent">
                        <TableHead class="h-8 px-2 text-xs">Datum</TableHead>
                        <TableHead class="h-8 px-2 text-xs">Typ</TableHead>
                        {#if showComments}
                          <TableHead class="h-8 px-2 text-xs">Kommentar</TableHead>
                        {/if}
                        <TableHead class="h-8 px-2 text-right text-xs">Note</TableHead>
                        <TableHead class="h-8 px-2 text-right text-xs">Gewichtung</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {#each data.individual_grades as grade (grade.id)}
                        <TableRow title={showComments ? grade.note ?? undefined : undefined}>
                          <TableCell class="px-2 py-1 text-sm whitespace-nowrap tabular-nums">
                            {formatDate(grade.date)}
                          </TableCell>
                          <TableCell class="px-2 py-1 text-sm whitespace-nowrap">
                            {gradeTypeLabels[grade.grade_type] ?? grade.grade_type}
                          </TableCell>
                          {#if showComments}
                            <TableCell
                              class="max-w-48 truncate px-2 py-1 text-sm text-muted-foreground"
                              title={grade.note ?? undefined}
                            >
                              {#if grade.note}
                                <span class="inline-flex items-center gap-1">
                                  <StickyNoteIcon class="size-3 shrink-0 fill-current" />
                                  {grade.note}
                                </span>
                              {/if}
                            </TableCell>
                          {/if}
                          <TableCell
                            class={cn(
                              "px-2 py-1 text-right text-sm font-medium tabular-nums",
                              gradeColorClass(grade.value),
                            )}
                          >
                            {formatGrade(grade.value)}
                          </TableCell>
                          <TableCell class="px-2 py-1 text-right text-sm whitespace-nowrap tabular-nums">
                            {formatWeightingWithPercent(grade.weighting, grade.weight_percent)}
                          </TableCell>
                        </TableRow>
                      {/each}
                    </TableBody>
                  </Table>
                </div>
              {:else}
                <p class="text-sm text-muted-foreground">Keine Einzelnoten in dieser Klasse.</p>
              {/if}
            </div>

            {#if hasNoGrades}
              <p class="text-xs text-muted-foreground">
                In der Klasse {data.class_name} sind für {data.first_name} noch keine Noten erfasst.
              </p>
            {/if}
          </div>
      </section>
    </article>
  {/if}
</div>
