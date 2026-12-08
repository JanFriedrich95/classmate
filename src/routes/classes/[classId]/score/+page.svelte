<script lang="ts">
  import { page } from "$app/state";
  import {
    classScoreOverview,
    errorMessage,
    getTermSettings,
    type ClassScoreOverview,
    type TermSettings,
  } from "$lib/ipc";
  import { type TermFilter } from "$lib/terms.js";
  import TermFilterChips from "$lib/components/term-filter-chips.svelte";
  import { effectiveClassColor } from "$lib/class-colors";
  import { formatNumDe, formatSchemeValue, schemeScaleLabel } from "$lib/grading-model.js";
  import { scoreColorClass } from "$lib/score-color.js";
  import { appSettings } from "$lib/app-settings.svelte.js";
  import { formatWeighting, formatWeightingWithPercent } from "$lib/weighting-model.js";
  import { formatDateDe as formatDate } from "$lib/date-format.js";
  import { cn } from "$lib/utils.js";
  import { sortStudentsByName } from "$lib/utils/sortStudents.js";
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
  import type { ScoreExportStatus } from "$lib/score-export.js";
  import ArrowLeftIcon from "@lucide/svelte/icons/arrow-left";
  import StickyNoteIcon from "@lucide/svelte/icons/sticky-note";

  const classId = $derived(Number(page.params.classId));

  let data = $state<ClassScoreOverview | null>(null);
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

  async function load(cId: number, term: TermFilter | null) {
    loading = true;
    try {
      data = await classScoreOverview(cId, term);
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

  // EIN read-only Aufruf bündelt alle Daten der Klassen-Score-Seite (Schüler mit Endnote,
  // die Notenmatrix Schüler x Leistung inkl. Einzelnoten — Migration 0010: fach-los, eine
  // Klasse = ein Fach; Endnoten im Backend berechnet, identisch zu Schüler-Score-Seite und
  // Klassenübersicht). Läuft bei Klassen- ODER Halbjahr-Wechsel neu (term-Parameter).
  $effect(() => {
    void load(classId, termFilter);
  });

  const scheme = $derived(data?.scheme ?? null);

  /** Effektive Klassenfarbe (Override ?? Fachfarbe) — einzige Auflösungsstelle via Utility. */
  const classColor = $derived(
    data ? effectiveClassColor(data.class_color, data.subject_color) : "#6b7280",
  );

  /** Mindestens eine Note irgendwo in der Klasse erfasst? (steuert den Leer-Hinweis). */
  const hasAnyGrades = $derived(
    (data?.students ?? []).some((s) => s.overall_average !== null),
  );

  /** Stichtag = Datum der Anzeige, lokal als TT.MM.JJJJ. */
  const stichtag = (() => {
    const now = new Date();
    const dd = String(now.getDate()).padStart(2, "0");
    const mm = String(now.getMonth() + 1).padStart(2, "0");
    return `${dd}.${mm}.${now.getFullYear()}`;
  })();

  /** Wert gemäß dem Notenschema der Klasse formatieren; „–“ wenn keine vorliegt. */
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

  const gradeTypeLabels: Record<string, string> = {
    muendlich: "Mündlich",
    heft: "Heft",
    sonstige: "Sonstige",
  };

  /** Klasse ohne Leistungen (keine Spalten) — dezent in der Detailsektion kennzeichnen. */
  const hasNoExams = $derived((data?.columns.length ?? 0) === 0);

  /**
   * Schülerzeilen inkl. zugehöriger Matrix-Zeile (`cells`), nach deutscher Collation
   * sortiert — matrix[i] gehört zu students[i], daher wird paarweise sortiert.
   * Backend-Reihenfolge ist nur ASCII-NOCASE (siehe sortStudentsByName).
   */
  const studentRows = $derived(
    sortStudentsByName(
      (data?.students ?? []).map((student, i) => ({ ...student, cells: data?.matrix[i] ?? [] })),
    ),
  );
</script>

<svelte:head>
  <title>
    ClassMate — Score{data ? ` · Klasse ${data.class_name}` : ""}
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
      <Skeleton class="h-40" />
      <Skeleton class="h-56" />
    </div>
  {:else if data}
    <article class="flex flex-col gap-6">
      <!-- Kopf: Klasse, Schema, Schülerzahl, Stichtag — fach-los vorangestellt. -->
      <header class="flex flex-wrap items-end justify-between gap-3">
        <div>
          <p class="text-sm font-medium text-muted-foreground">Klassen-Score</p>
          <h1 class="flex items-center gap-2 text-3xl font-semibold tracking-tight">
            <span class="size-4 shrink-0 rounded-full" style:background-color={classColor} aria-hidden="true"></span>
            Klasse {data.class_name}
            {#if data.subject_name}
              <span class="text-muted-foreground">—</span>
              <span
                class="rounded-md px-2 py-0.5 text-lg font-medium"
                style:background-color="color-mix(in srgb, {classColor} 12%, transparent)"
                title={`Fach: ${data.subject_name}`}
              >
                {data.subject_name}
              </span>
            {/if}
          </h1>
          <p class="mt-1 text-sm text-muted-foreground">
            {#if data.archived}
              <span
                class="mr-1 rounded-md border border-amber-500/50 bg-amber-500/10 px-1.5 py-0.5 text-xs font-medium text-amber-700 dark:text-amber-400"
                title="Diese Klasse ist archiviert (nur über den Archiv-Bereich erreichbar)."
              >
                Archiviert
              </span>
            {/if}
            {#if scheme}
              Schema „{scheme.name}“ ({schemeScaleLabel(scheme)})
            {/if}
            · {studentRows.length} Schüler
            · Stichtag: {stichtag}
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
            variant="class"
            id={classId}
            stem={data.class_name}
            showComments={showComments}
            term={termFilter}
            bind:status={exportStatus}
          />
        </div>
      </header>

      <!-- Hauptteil: Notenliste — Schüler als Zeilen, voraussichtliche Endnote der Klasse
           (eine Klasse = ein Fach, Migration 0010 — keine Fach-Spalten mehr). -->
      <section aria-labelledby="class-score-liste">
        <h2 id="class-score-liste" class="text-sm font-semibold">
          Notenliste
          <span class="font-normal text-muted-foreground">
            — voraussichtliche Endnote (gewichteter Schnitt aller Noten des Schülers in der Klasse)
          </span>
        </h2>
        {#if studentRows.length > 0}
          <div class="mt-2 rounded-md border bg-background">
            <Table class="table-fixed">
              <TableHeader>
                <TableRow class="hover:bg-transparent">
                  <TableHead class="h-8 w-44 px-2 text-xs whitespace-normal">Schüler</TableHead>
                  <TableHead class="h-8 w-28 px-2 text-center text-xs whitespace-normal">
                    <span class="block">Endnote</span>
                    <span class="block text-[10px] font-normal text-muted-foreground">vorauss. · {data.subject_name}</span>
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {#each studentRows as student, i (student.student_id)}
                  <TableRow
                    class={i > 0 && i % 5 === 0 ? "border-t-2 border-muted-foreground/50" : undefined}
                  >
                    <TableCell class="px-2 py-1">
                      <div class="flex items-center gap-1.5">
                        <span
                          class="w-6 shrink-0 select-none text-right text-xs tabular-nums text-muted-foreground"
                        >
                          {i + 1}
                        </span>
                        <div class="min-w-0 flex-1">
                      <p class="truncate text-sm font-medium" title={`${student.last_name}, ${student.first_name}`}>
                        {student.last_name}, {student.first_name}
                      </p>
                      {#if showComments && student.comment}
                        <p
                          class="mt-0.5 flex items-center gap-1 text-xs text-muted-foreground"
                          title={student.comment}
                        >
                          <StickyNoteIcon class="size-3 shrink-0 fill-current" />
                          <span class="truncate">{student.comment}</span>
                        </p>
                      {/if}
                        </div>
                      </div>
                    </TableCell>
                    <TableCell class="px-2 py-1 text-center">
                      <span
                        class={cn(
                          "inline-block min-w-10 rounded-md bg-muted px-2 py-0.5 text-lg font-semibold leading-tight tabular-nums",
                          student.overall_average === null && "text-base text-muted-foreground",
                          gradeColorClass(student.overall_average),
                        )}
                        title="Voraussichtliche Endnote (gewichteter Schnitt aller Noten der Klasse)"
                      >
                        {formatGrade(student.overall_average)}
                      </span>
                    </TableCell>
                  </TableRow>
                {/each}
              </TableBody>
            </Table>
          </div>
        {:else}
          <p class="mt-2 text-sm text-muted-foreground">
            In dieser Klasse sind keine Schüler angelegt.
          </p>
        {/if}
      </section>

      {#if !hasAnyGrades}
        <p class="rounded-md border border-dashed px-3 py-6 text-center text-sm text-muted-foreground">
          Für die Klasse {data.class_name} sind noch keine Noten erfasst.
        </p>
      {/if}

      <!-- Notenmatrix Schüler x Leistung (lesend, Print-Look), darunter die Einzelnoten
           der Klasse — eine Sektion, da eine Klasse genau ein Fach hat (Migration 0010). -->
      <section
        aria-labelledby="class-score-matrix"
        class="overflow-hidden rounded-md border bg-background"
      >
          <div class="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-2">
            <h2 id="class-score-matrix" class="text-sm font-semibold">
              Notenmatrix — {data.subject_name}
            </h2>
            <p class="text-xs text-muted-foreground">
              {data.columns.length}
              {data.columns.length === 1 ? "Leistung" : "Leistungen"}
              {#if data.individual_grades.length > 0}
                · {data.individual_grades.length}
                {data.individual_grades.length === 1 ? "Einzelnote" : "Einzelnoten"}
              {/if}
            </p>
          </div>

          <div class="flex flex-col gap-4 p-3">
            {#if !hasNoExams}
              <!-- Matrix: Spalten = Leistungen (Datum + Gewichtung in der Kopfzeile,
                   'direct' und 'points' gleichermaßen), Zeilen = Schüler. table-fixed +
                   truncate: kein horizontales Scrollen auch bei vielen Leistungen. -->
              <div class="rounded-md border">
                <Table class="table-fixed">
                  <TableHeader>
                    <TableRow class="hover:bg-transparent">
                      <TableHead class="h-8 w-40 px-2 text-xs whitespace-normal">Schüler</TableHead>
                      {#each data.columns as column (column.exam_id)}
                        <TableHead
                          class="h-8 px-1 text-center text-xs whitespace-normal"
                          title={`${formatDate(column.date)} · ${column.kind}${column.title ? ` — ${column.title}` : ""} · Gewichtung ${formatWeightingWithPercent(column.weighting, column.weight_percent)}${column.input_mode === "direct" ? " · Note direkt erfasst" : column.points_denominator ? ` · max. ${formatNumDe(column.points_denominator)} Punkte` : ""}`}
                        >
                          <span class="block text-[10px] tabular-nums">{formatDate(column.date)}</span>
                          <span class="block truncate">
                            {column.kind}{column.title ? ` — ${column.title}` : ""}
                            {#if column.input_mode === "direct"}
                              <span
                                class="ml-0.5 rounded-sm border px-0.5 text-[9px] text-muted-foreground"
                                title="Einfache Leistung: Note direkt im Notenraster der Klasse erfasst"
                              >
                                direkt
                              </span>
                            {/if}
                          </span>
                          <span class="block text-[10px] text-muted-foreground tabular-nums">
                            Gew. {formatWeighting(column.weighting)}
                          </span>
                        </TableHead>
                      {/each}
                      <TableHead class="h-8 w-20 px-1 text-center text-xs whitespace-normal">
                        <span class="block">Endnote</span>
                        <span class="block text-[10px] font-normal text-muted-foreground">vorauss.</span>
                      </TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {#each studentRows as student, i (student.student_id)}
                      {@const row = student.cells}
                      <TableRow
                        class={i > 0 && i % 5 === 0 ? "border-t-2 border-muted-foreground/50" : undefined}
                      >
                        <TableCell class="px-2 py-1">
                          <div class="flex items-center gap-1.5">
                            <span
                              class="w-6 shrink-0 select-none text-right text-xs tabular-nums text-muted-foreground"
                            >
                              {i + 1}
                            </span>
                            <div class="min-w-0 flex-1">
                          <p class="truncate text-sm" title={`${student.last_name}, ${student.first_name}`}>
                            {student.last_name}, {student.first_name}
                          </p>
                          {#if showComments && student.comment}
                            <p
                              class="mt-0.5 flex items-center gap-1 text-[10px] text-muted-foreground"
                              title={student.comment}
                            >
                              <StickyNoteIcon class="size-3 shrink-0 fill-current" />
                              <span class="truncate">{student.comment}</span>
                            </p>
                          {/if}
                            </div>
                          </div>
                        </TableCell>
                        {#each row as cell, k (data.columns[k].exam_id)}
                          {@const column = data.columns[k]}
                          <TableCell class="px-1 py-1 text-center">
                            {#if cell === null || cell.value === null}
                              <span class="text-sm text-muted-foreground">–</span>
                            {:else}
                              <span
                                class={cn(
                                  "text-sm font-medium tabular-nums",
                                  gradeColorClass(cell.value),
                                )}
                              >
                                {formatGrade(cell.value)}
                              </span>
                              {#if cell.sum_points !== null && column.points_denominator !== null}
                                <span class="block text-[10px] text-muted-foreground tabular-nums">
                                  {formatNumDe(cell.sum_points)} / {formatNumDe(column.points_denominator)}
                                </span>
                              {/if}
                              {#if showComments && cell.note}
                                <span
                                  class="mt-0.5 flex items-center justify-center gap-0.5 text-[10px] text-muted-foreground"
                                  title={cell.note}
                                >
                                  <StickyNoteIcon class="size-3 shrink-0 fill-current" />
                                  <span class="truncate">{cell.note}</span>
                                </span>
                              {/if}
                            {/if}
                          </TableCell>
                        {/each}
                        <TableCell class="px-1 py-1 text-center">
                          <span
                            class={cn(
                              "inline-block min-w-8 rounded-md px-1 py-0.5 text-sm font-semibold tabular-nums",
                              student.overall_average === null && "text-muted-foreground",
                              gradeColorClass(student.overall_average),
                            )}
                            title="Voraussichtliche Endnote der Klasse"
                          >
                            {formatGrade(student.overall_average)}
                          </span>
                        </TableCell>
                      </TableRow>
                    {/each}
                  </TableBody>
                </Table>
              </div>
            {:else}
              <p class="text-sm text-muted-foreground">Keine Leistungen in dieser Klasse angelegt.</p>
            {/if}

            {#if data.individual_grades.length > 0}
              <div class="flex flex-col gap-2">
                <h3 class="text-xs font-medium tracking-wide text-muted-foreground uppercase">
                  Einzelnoten
                </h3>
                <div class="rounded-md border">
                  <Table class="table-fixed">
                    <TableHeader>
                      <TableRow class="hover:bg-transparent">
                        <TableHead class="h-8 w-44 px-2 text-xs">Schüler</TableHead>
                        <TableHead class="h-8 px-2 text-xs">Datum</TableHead>
                        <TableHead class="h-8 px-2 text-xs">Typ</TableHead>
                        <TableHead class="h-8 px-2 text-right text-xs">Note</TableHead>
                        {#if showComments}
                          <TableHead class="h-8 px-2 text-xs">Kommentar</TableHead>
                        {/if}
                        <TableHead class="h-8 px-2 text-right text-xs">Gewichtung</TableHead>
                      </TableRow>
                    </TableHeader>
                    <TableBody>
                      {#each data.individual_grades as grade (grade.id)}
                        <TableRow>
                          <TableCell class="px-2 py-1 text-sm whitespace-nowrap">
                            {grade.last_name}, {grade.first_name}
                          </TableCell>
                          <TableCell class="px-2 py-1 text-sm whitespace-nowrap tabular-nums">
                            {formatDate(grade.date)}
                          </TableCell>
                          <TableCell class="px-2 py-1 text-sm whitespace-nowrap">
                            {gradeTypeLabels[grade.grade_type] ?? grade.grade_type}
                          </TableCell>
                          <TableCell
                            class={cn(
                              "px-2 py-1 text-right text-sm font-medium tabular-nums",
                              gradeColorClass(grade.value),
                            )}
                          >
                            {formatGrade(grade.value)}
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
                          <TableCell class="px-2 py-1 text-right text-sm whitespace-nowrap tabular-nums">
                            {formatWeightingWithPercent(grade.weighting, grade.weight_percent)}
                          </TableCell>
                        </TableRow>
                      {/each}
                    </TableBody>
                  </Table>
                </div>
              </div>
            {/if}
          </div>
      </section>
    </article>
  {/if}
</div>
